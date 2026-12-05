//! The Hestia Gateway: the relay the owner deploys on Cloudflare (`infra/gateway`), which the daemon dials out to so
//! apps and reporters elsewhere reach it with no port open here. This file holds what the API sees: the link's state,
//! the paired apps, and the routes that pair and unpair one. The socket itself is in `gateway/hub.rs`, and the streams
//! an app opens are served by the same router as the loopback API (`gateway/serve.rs`).

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use hestia_core::{ActionId, ResourceId};
use hestia_proto::gateway::{GatewayDevice, GatewayStatus, PairCode};
use hestia_proto::{ACTOR, TERMINAL_CODE};
use rusqlite::params;
use tokio::sync::Notify;

use crate::api::{ApiError, AppState, blocking};
use crate::error::DaemonError;
use crate::store::{NewAudit, Store, from_sql_ms, to_sql_ms};
use crate::{poller, reveal};

mod hub;
mod serve;

pub use hub::start;

/// How long a pairing code works.
const CODE_LIFE: Duration = Duration::from_secs(600);
/// Wrong handshakes a code survives before it is spent.
const CODE_TRIES: u8 = 5;
/// Where the daemon keeps its gateway key pair in `secrets.json`.
pub const IDENTITY_ID: &str = "gateway:identity";
/// The audit log's resource for pairing.
const AUDIT_PROVIDER: &str = "gateway";
const AUDIT_ID: &str = "pairing";
/// The audit log's action for pairing, codes and unpairing.
const AUDIT_ACTION: &str = "gateway.pair";
/// Who a request that names no one acted as.
const OWNER: &str = "owner";

/// The gateway link's shared state: whether it is up, why not, and the pairing code waiting to be used.
#[derive(Clone, Default)]
pub struct Gateway {
    inner: Arc<Mutex<Inner>>,
    /// Woken when an app is unpaired, so the hub closes its sessions at once.
    pub unpaired: Arc<Notify>,
}

#[derive(Default)]
struct Inner {
    url: Option<String>,
    client_token: Option<String>,
    connected: bool,
    error: Option<String>,
    code: Option<Pending>,
}

/// A pairing code waiting to be typed into an app.
struct Pending {
    code: String,
    until: Instant,
    tries: u8,
}

impl Gateway {
    fn with<T>(&self, change: impl FnOnce(&mut Inner) -> T) -> T {
        change(&mut self.inner.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Records the gateway's address, from `config.toml`, and the client token installs hand to reporters.
    pub fn configure(&self, url: &str, client_token: Option<String>) {
        self.with(|inner| {
            inner.url = Some(url.to_owned());
            inner.client_token = client_token;
        });
    }

    /// Where reporters reach the gateway, and the token they need, when both are set.
    pub fn for_reporters(&self) -> Option<(String, String)> {
        self.with(|inner| inner.url.clone().zip(inner.client_token.clone()))
    }

    /// Records that the socket opened, or closed and why.
    pub fn connected(&self, up: bool, error: Option<String>) {
        self.with(|inner| {
            inner.connected = up;
            inner.error = error;
        });
    }

    /// The pairing code in force, normalised, if one is.
    pub fn code(&self) -> Option<String> {
        self.with(|inner| {
            inner.code.take_if(|pending| pending.until <= Instant::now() || pending.tries >= CODE_TRIES);
            inner.code.as_ref().map(|pending| pending.code.clone())
        })
    }

    /// Spends the code: an app paired with it.
    pub fn code_used(&self) {
        self.with(|inner| inner.code = None);
    }

    /// Counts a handshake that failed with the code.
    pub fn code_failed(&self) {
        self.with(|inner| {
            if let Some(pending) = inner.code.as_mut() {
                pending.tries += 1;
            }
        });
    }
}

/// Every paired app, oldest first.
///
/// # Errors
/// When the read fails.
pub fn devices(store: &Store) -> Result<Vec<GatewayDevice>, DaemonError> {
    let connection = store.lock();
    let mut statement = connection.prepare("SELECT key, name, created_at FROM gateway_device ORDER BY created_at")?;
    let rows = statement.query_map([], |row| Ok(GatewayDevice { key: row.get(0)?, name: row.get(1)?, created_at: from_sql_ms(row.get(2)?) }))?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

/// True when the app with Noise key `key` is paired.
///
/// # Errors
/// When the read fails.
pub fn paired(store: &Store, key: &str) -> Result<bool, DaemonError> {
    let connection = store.lock();
    Ok(connection.query_row("SELECT COUNT(*) FROM gateway_device WHERE key = ?1", params![key], |row| row.get::<_, i64>(0))? > 0)
}

/// Pairs the app with Noise key `key`, named `name`.
///
/// # Errors
/// When the write fails.
pub fn add_device(store: &Store, key: &str, name: &str) -> Result<(), DaemonError> {
    let name: String = name.chars().filter(|c| !c.is_control()).take(hestia_proto::gateway::DEVICE_NAME_MAX).collect();
    let name = if name.trim().is_empty() { key.chars().take(8).collect() } else { name.trim().to_owned() };
    store.lock().execute(
        "INSERT INTO gateway_device (key, name, created_at) VALUES (?1, ?2, ?3) ON CONFLICT(key) DO UPDATE SET name = excluded.name",
        params![key, name, to_sql_ms(poller::now_ms())],
    )?;
    Ok(())
}

/// `GET /v1/gateway`.
///
/// # Errors
/// When the paired apps cannot be read.
pub async fn status(State(state): State<AppState>) -> Result<Json<GatewayStatus>, ApiError> {
    let store = state.store.clone();
    let devices = blocking(move || devices(&store)).await?;
    let (url, connected, error) = state.gateway.with(|inner| (inner.url.clone(), inner.connected, inner.error.clone()));
    Ok(Json(GatewayStatus { url, connected, error, devices }))
}

/// `POST /v1/gateway/pair`: a one-time code for one more app, for the reveal code.
///
/// # Errors
/// When no gateway is set up, or the reveal code is missing or wrong.
pub async fn pair(State(state): State<AppState>, headers: HeaderMap) -> Result<Json<PairCode>, ApiError> {
    if state.gateway.with(|inner| inner.url.is_none()) {
        return Err(ApiError(StatusCode::CONFLICT, "no gateway is set up: add [gateway] to config.toml and restart the daemon (docs/gateway.md).".to_owned()));
    }
    let code = headers.get(TERMINAL_CODE).and_then(|value| value.to_str().ok()).unwrap_or_default();
    if let Err(refused) = reveal::check(&state, code) {
        audit(&state, &headers, false, format!("Refused to make a pairing code: {}", refused.1)).await;
        return Err(refused);
    }
    let shown = hestia_link::new_code().map_err(|error| ApiError(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
    let normal = hestia_link::normalise_code(&shown).unwrap_or_default();
    let expires_at = poller::now_ms() + u64::try_from(CODE_LIFE.as_millis()).unwrap_or(u64::MAX);
    state.gateway.with(|inner| inner.code = Some(Pending { code: normal, until: Instant::now() + CODE_LIFE, tries: 0 }));
    audit(&state, &headers, true, "Made a pairing code for the gateway.".to_owned()).await;
    Ok(Json(PairCode { code: shown, expires_at }))
}

/// `DELETE /v1/gateway/devices/{key}`: unpairs an app and closes its sessions.
///
/// # Errors
/// When the write fails.
pub async fn unpair(State(state): State<AppState>, Path(key): Path<String>, headers: HeaderMap) -> Result<StatusCode, ApiError> {
    let (store, row) = (state.store.clone(), key.clone());
    let removed = blocking(move || Ok(store.lock().execute("DELETE FROM gateway_device WHERE key = ?1", params![row])?)).await?;
    if removed == 0 {
        return Err(ApiError(StatusCode::NOT_FOUND, "no app is paired with that key.".to_owned()));
    }
    state.gateway.unpaired.notify_one();
    audit(&state, &headers, true, format!("Unpaired the app with key {}.", key.chars().take(16).collect::<String>())).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Writes a pairing row to the audit log, as whoever the request names.
async fn audit(state: &AppState, headers: &HeaderMap, ok: bool, message: String) {
    let actor = headers.get(ACTOR).and_then(|value| value.to_str().ok()).filter(|value| !value.is_empty()).unwrap_or(OWNER).to_owned();
    audit_as(state, actor, ok, message).await;
}

/// Writes a pairing row to the audit log as `actor`: the owner for codes and unpairing, the computer for its pairing.
pub(crate) async fn audit_as(state: &AppState, actor: String, ok: bool, message: String) {
    let store = state.store.clone();
    let written = blocking(move || {
        let (resource, action) = (ResourceId::new(AUDIT_PROVIDER, AUDIT_ID), ActionId(AUDIT_ACTION.to_owned()));
        store.record_audit(&NewAudit { at: poller::now_ms(), actor: &actor, resource: &resource, action: &action, ok, message: &message })
    })
    .await;
    if written.is_err() {
        tracing::warn!("gateway audit row not written");
    }
}
