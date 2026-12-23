//! The owner's routes for connections: test one, add it, re-pin it after its certificate was renewed, and remove
//! it; `rename.rs` renames one.
//! A connection is always tested before it is kept, with the certificate the owner chose to trust, so a wrong key or
//! a swapped device never reaches the poller. Its key goes to `secrets.rs`; no answer ever carries it.

use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use hestia_core::{Provider, plain};
use hestia_net::{Pin, Trust};
use hestia_proto::{AdaptersResponse, ConnectionInfo, ConnectionRequest, ConnectionSource, ConnectionsResponse, TestResponse, TrustRequest};
use hestia_ssh::Target;

use crate::api::{ApiError, AppState, blocking};
use crate::error::DaemonError;
use crate::registry::{self, Device};
use crate::secrets::Secrets;
use crate::store::Store;
use crate::{audit, credentials, hosts, icons, poller, saved, shells};

/// How long a test may take before it is reported as unreachable.
const TEST_TIMEOUT: Duration = Duration::from_secs(15);
/// The longest label, so the sidebar stays readable.
const MAX_LABEL: usize = 60;
/// Top-level names a test answers with.
const SAMPLE: usize = 5;

/// What the audit rows here are about.
const CONNECTION: &str = "connection";

mod rename;

pub use rename::rename;

/// `GET /v1/adapters`.
pub async fn adapters() -> Json<AdaptersResponse> {
    Json(AdaptersResponse { adapters: registry::specs() })
}

/// `GET /v1/connections`.
pub async fn list(State(state): State<AppState>) -> Result<Json<ConnectionsResponse>, ApiError> {
    let store = state.store.clone();
    let mut connections = state.configured.to_vec();
    let (saved, icons) = blocking(move || Ok((saved::list(&store)?, icons::all(&store)?))).await?;
    connections.extend(saved);
    icons::fill_connections(&mut connections, &icons);
    Ok(Json(ConnectionsResponse { connections, reporter: state.reporter.as_deref().cloned() }))
}

/// `POST /v1/connections/test`: without a fingerprint, reads the one the device shows and sends it nothing; with the one
/// the owner trusts, connects and tries the key.
pub async fn test(State(state): State<AppState>, headers: HeaderMap, Json(request): Json<ConnectionRequest>) -> Result<Json<TestResponse>, ApiError> {
    let request = credentials::fill(&state, &headers, request).await?;
    check(&request)?;
    let pin = match request.fingerprint.as_deref() {
        Some(text) => Pin::Exactly(fingerprint(text)?),
        None if registry::needs_pin(&request.adapter, &request.url) => {
            let shown = shown(&state, &request).await?;
            return Ok(Json(TestResponse { fingerprint: Some(shown), resources: 0, sample: Vec::new() }));
        }
        None => Pin::Learn,
    };
    // A test runs under its label, so its errors name the device the owner typed; it is never kept.
    let through = resolve(&state, &request).await?;
    let (_, answer) = probe(&request, request.label.trim(), pin, through).await?;
    Ok(Json(answer))
}

/// `POST /v1/connections`: tests with the trusted certificate, then keeps the connection and starts polling it.
pub async fn add(State(state): State<AppState>, headers: HeaderMap, Json(request): Json<ConnectionRequest>) -> Result<Json<ConnectionInfo>, ApiError> {
    let request = credentials::fill(&state, &headers, request).await?;
    create(&state, &request, &audit::actor(&headers)).await.map(Json)
}

/// Tests a connection with the certificate it trusts, then keeps it for `actor` and starts polling it: for the add route,
/// a manifest's connections and machines that enrol.
///
/// # Errors
/// When the request is incomplete, the test fails, or the key or row cannot be kept.
pub async fn create(state: &AppState, request: &ConnectionRequest, actor: &str) -> Result<ConnectionInfo, ApiError> {
    check(request)?;
    let pinned = match request.fingerprint.as_deref() {
        Some(text) => Some(fingerprint(text)?),
        None if registry::needs_pin(&request.adapter, &request.url) => {
            return Err(ApiError(StatusCode::BAD_REQUEST, "test the connection first, then trust the certificate or host key it shows.".to_owned()));
        }
        None => None,
    };
    let store = state.store.clone();
    let taken: Vec<String> = state.providers.current().iter().map(|provider| provider.info().id).collect();
    let saved_ids = blocking(move || saved::list(&store)).await?.into_iter().map(|info| info.id);
    let id = unique_id(&request.label, &request.adapter, &taken.into_iter().chain(saved_ids).collect::<Vec<_>>());
    let through = resolve(state, request).await?;
    let (provider, _) = probe(request, &id, pinned.clone().map_or(Pin::Learn, Pin::Exactly), through).await?;

    let info = ConnectionInfo {
        id: id.clone(),
        adapter: request.adapter.clone(),
        label: request.label.trim().to_owned(),
        url: Some(request.url.trim().trim_end_matches('/').to_owned()),
        account: request.account.as_deref().map(str::trim).filter(|account| !account.is_empty()).map(str::to_owned),
        fingerprint: pinned,
        source: ConnectionSource::App,
        created_at: poller::now_ms(),
        icon: None,
        via: via(request),
    };
    let (store, secrets, row, key) = (state.store.clone(), state.secrets.clone(), info.clone(), request.secret.trim().to_owned());
    blocking(move || {
        secrets.put(&row.id, &key)?;
        saved::insert(&store, &row).inspect_err(|_| {
            let _ = secrets.remove(&row.id);
        })
    })
    .await?;
    state.providers.put(provider);
    state.nudge.notify_one();
    let message = format!("Added {} ({}) at {}.", plain(&info.label), info.adapter, plain(info.url.as_deref().unwrap_or_default()));
    audit::record(state, actor, (CONNECTION, &info.id), "add", true, message).await;
    Ok(info)
}

/// `POST /v1/connections/{id}/trust`: pins a renewed certificate, after checking the device answers with it.
pub async fn trust(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<TrustRequest>,
) -> Result<Json<ConnectionInfo>, ApiError> {
    let pinned = fingerprint(&request.fingerprint)?;
    let mut info = find_saved(&state, &id).await?;
    let secret = state.secrets.get(&id).ok_or_else(|| ApiError(StatusCode::CONFLICT, format!("{id} has no key kept. Remove it and add it again.")))?;
    let replay = ConnectionRequest {
        adapter: info.adapter.clone(),
        label: info.label.clone(),
        url: info.url.clone().unwrap_or_default(),
        account: info.account.clone(),
        secret,
        fingerprint: Some(pinned.clone()),
        via: info.via.clone(),
        credential: None,
        code: None,
    };
    let through = resolve(&state, &replay).await?;
    let (provider, _) = probe(&replay, &id, Pin::Exactly(pinned.clone()), through).await?;
    let (store, row_id, row_fingerprint) = (state.store.clone(), id.clone(), pinned.clone());
    blocking(move || saved::set_fingerprint(&store, &row_id, &row_fingerprint)).await?;
    state.providers.put(provider);
    state.nudge.notify_one();
    let message = format!("Trusted a new fingerprint for {id}: {pinned}.");
    audit::record(&state, &audit::actor(&headers), (CONNECTION, &id), "trust", true, message).await;
    info.fingerprint = Some(pinned);
    Ok(Json(info))
}

/// `DELETE /v1/connections/{id}`: stops polling it and forgets its key.
pub async fn remove(State(state): State<AppState>, Path(id): Path<String>, headers: HeaderMap) -> Result<StatusCode, ApiError> {
    forget(&state, &id, &audit::actor(&headers)).await
}

/// Stops polling connection `id` and forgets its key, for `actor`.
///
/// # Errors
/// When there is no such connection, or a write fails.
pub async fn forget(state: &AppState, id: &str, actor: &str) -> Result<StatusCode, ApiError> {
    find_saved(state, id).await?;
    let (store, secrets, row_id) = (state.store.clone(), state.secrets.clone(), id.to_owned());
    blocking(move || {
        saved::delete(&store, &row_id)?;
        crate::gateway::remove_link(&store, &row_id)?;
        icons::set(&store, &hestia_proto::Saved::Connection(row_id.clone()), None)?;
        secrets.remove(&row_id)
    })
    .await?;
    state.gateway.unpaired.notify_one();
    state.providers.remove(id);
    hestia_provider_host::inbox::forget(id);
    state.nudge.notify_one();
    audit::record(state, actor, (CONNECTION, id), "remove", true, format!("Removed {id}.")).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Rebuilds every connection added in the app, for startup. One that cannot be rebuilt is logged and skipped, so a
/// lost key never stops the daemon.
///
/// # Errors
/// When the table cannot be read.
pub fn restore(store: &Store, secrets: &Secrets, taken: &[String]) -> Result<Vec<Arc<dyn Provider>>, DaemonError> {
    let mut providers = Vec::new();
    for info in saved::list(store)? {
        if taken.contains(&info.id) {
            tracing::warn!(id = %info.id, "connection skipped: config.toml has a provider with the same id");
            continue;
        }
        match rebuild(store, secrets, &info) {
            Ok(provider) => providers.push(provider),
            Err(error) => tracing::warn!(id = %info.id, %error, "connection skipped"),
        }
    }
    Ok(providers)
}

/// Builds the provider for a saved connection, with its kept key and pinned certificate.
fn rebuild(store: &Store, secrets: &Secrets, info: &ConnectionInfo) -> Result<Arc<dyn Provider>, DaemonError> {
    let secret = secrets
        .get(&info.id)
        .ok_or_else(|| DaemonError::Invalid(format!("the key for {} is missing from secrets.json; remove it and add it again.", info.id)))?;
    let url = info.url.clone().unwrap_or_default();
    let pin = match &info.fingerprint {
        Some(pinned) => Pin::Exactly(pinned.clone()),
        // Kept by an older daemon that did not see an address like `HTTPS://` for what it is.
        None if registry::needs_pin(&info.adapter, &url) => {
            return Err(DaemonError::Invalid("it has no trusted fingerprint, so its key is not sent. Remove it and add it again.".to_owned()));
        }
        None => Pin::Learn,
    };
    let device = Device {
        id: &info.id,
        adapter: &info.adapter,
        label: &info.label,
        url: &url,
        account: info.account.as_deref(),
        secret: &secret,
        trust: Trust::new(pin),
    };
    route(store, secrets, info.via.as_deref()).and_then(|through| registry::connect_through(device, through))
}

async fn find_saved(state: &AppState, id: &str) -> Result<ConnectionInfo, ApiError> {
    let (store, row_id) = (state.store.clone(), id.to_owned());
    blocking(move || saved::get(&store, &row_id))
        .await?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, format!("there is no connection {id} added in the app. One from config.toml is changed there.")))
}

/// The SSH login a request goes through, if it names one.
fn via(request: &ConnectionRequest) -> Option<String> {
    request.via.as_deref().map(str::trim).filter(|via| !via.is_empty()).map(str::to_owned)
}

/// The machine to tunnel through for saved login `via`, with its kept secret.
///
/// # Errors
/// When there is no such login or its secret is gone.
fn route(store: &Store, secrets: &Secrets, via: Option<&str>) -> Result<Option<Target>, DaemonError> {
    let Some(via) = via else { return Ok(None) };
    let info =
        hosts::get(store, via)?.ok_or_else(|| DaemonError::Invalid(format!("there is no SSH login {via} to go through. Add it in Connections, SSH.")))?;
    let secret = secrets
        .get(&hosts::secret_id(via))
        .ok_or_else(|| DaemonError::Invalid(format!("the SSH login {via} has no secret kept. Remove it and add it again.")))?;
    if info.through.is_some() {
        return Err(DaemonError::Invalid(format!(
            "the SSH login {via} reaches its machine through a link, which opens terminals only. Pick a login with an address."
        )));
    }
    Ok(Some(shells::saved_target(&info, secret)))
}

/// [`route`] for a request, off the async threads.
async fn resolve(state: &AppState, request: &ConnectionRequest) -> Result<Option<Target>, ApiError> {
    let (store, secrets, via) = (state.store.clone(), state.secrets.clone(), via(request));
    blocking(move || route(&store, &secrets, via.as_deref())).await
}

/// The certificate or host key the machine at a request's address shows, in hex. Nothing is sent to it.
async fn shown(state: &AppState, request: &ConnectionRequest) -> Result<String, ApiError> {
    let failed = |reason: String| ApiError(StatusCode::BAD_GATEWAY, reason);
    let url = request.url.trim();
    if hestia_provider_host::is_host(&request.adapter) {
        let target = hestia_provider_host::ssh_target(url, request.account.as_deref(), "", None).map_err(|reason| ApiError(StatusCode::BAD_REQUEST, reason))?;
        let shown = hestia_ssh::host_key(&target).await.map_err(|error| shells::refused(&error))?;
        return hestia_provider_host::host_key_hex(&shown).ok_or_else(|| failed("the machine showed no host key Hestia can read.".to_owned()));
    }
    let through = resolve(state, request).await?.map(|via| registry::tunnel(url, via)).transpose();
    let through = through.map_err(|error| ApiError(StatusCode::BAD_REQUEST, error.to_string()))?;
    let address = through.as_ref().map_or_else(|| url.to_owned(), |(_, local)| local.clone());
    tokio::task::spawn_blocking(move || hestia_net::shown(&address))
        .await
        .map_err(|error| failed(error.to_string()))?
        .map_err(|error| failed(format!("could not read the certificate: {error}")))
}

/// Connects and reads the whole inventory once, answering the provider and what was found.
async fn probe(request: &ConnectionRequest, id: &str, pin: Pin, through: Option<Target>) -> Result<(Arc<dyn Provider>, TestResponse), ApiError> {
    let trust = Trust::new(pin);
    let device = Device {
        id,
        adapter: &request.adapter,
        label: request.label.trim(),
        url: request.url.trim(),
        account: request.account.as_deref(),
        secret: &request.secret,
        trust: Arc::clone(&trust),
    };
    let provider = registry::connect_through(device, through).map_err(|error| ApiError(StatusCode::BAD_REQUEST, error.to_string()))?;
    let patience = provider.patience().map_or(TEST_TIMEOUT, |longer| longer.max(TEST_TIMEOUT));
    let found = tokio::time::timeout(patience, provider.inventory())
        .await
        .map_err(|_| ApiError(StatusCode::BAD_GATEWAY, format!("the device did not answer within {} seconds.", patience.as_secs())))?
        .map_err(|error| ApiError(StatusCode::BAD_GATEWAY, error.to_string()))?;
    let sample = found.resources.iter().filter(|resource| resource.parent.is_none()).take(SAMPLE).map(|resource| resource.name.clone()).collect();
    Ok((provider, TestResponse { fingerprint: trust.seen(), resources: found.resources.len(), sample }))
}

fn check(request: &ConnectionRequest) -> Result<(), ApiError> {
    let bad = |reason: String| Err(ApiError(StatusCode::BAD_REQUEST, reason));
    let label = request.label.trim();
    if label.is_empty() || label.chars().count() > MAX_LABEL {
        return bad(format!("a connection's name must be 1 to {MAX_LABEL} characters."));
    }
    if !registry::specs().iter().any(|spec| spec.id == request.adapter) {
        return bad(format!("Hestia cannot connect a {:?} device from the app yet.", request.adapter));
    }
    if request.url.trim().is_empty() {
        return bad("the device's address is missing.".to_owned());
    }
    if request.secret.trim().is_empty() && registry::needs_secret(&request.adapter, &request.url) {
        return bad("the key is missing.".to_owned());
    }
    Ok(())
}

fn fingerprint(text: &str) -> Result<String, ApiError> {
    hestia_net::normalise(text).ok_or_else(|| ApiError(StatusCode::BAD_REQUEST, format!("{text:?} is not a SHA-256 fingerprint.")))
}

/// A provider id from the label, such as `proxmox-ve`, numbered when taken. Never contains the resource id separator.
/// A label as an id: lower case, words joined by hyphens. `Proxmox VE` becomes `proxmox-ve`.
pub fn slug(label: &str) -> String {
    let dashed = label.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect::<String>();
    dashed.split('-').filter(|part| !part.is_empty()).collect::<Vec<_>>().join("-")
}

pub(crate) fn unique_id(label: &str, adapter: &str, taken: &[String]) -> String {
    let slug = slug(label);
    let base = if slug.is_empty() { adapter.to_owned() } else { slug };
    (1..=taken.len() + 1).map(|nth| if nth == 1 { base.clone() } else { format!("{base}-{nth}") }).find(|id| !taken.contains(id)).unwrap_or(base)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_comes_from_the_label_and_is_numbered_when_taken() {
        assert_eq!(unique_id("Proxmox VE: rack 1", "proxmox", &[]), "proxmox-ve-rack-1");
        assert_eq!(unique_id("!!!", "proxmox", &[]), "proxmox");
        assert_eq!(unique_id("Lab", "proxmox", &["lab".to_owned()]), "lab-2");
    }
}
