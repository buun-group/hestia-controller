//! The Hestia Gateway: the relay the owner deploys on Cloudflare (`infra/gateway`), which the daemon dials out to so
//! apps and reporters elsewhere reach it with no port open here. This file holds the link's shared state and the
//! status route. Setting it up (from `config.toml` or the app) is in `gateway/setup.rs`, paired computers in
//! `gateway/pairing.rs`, the socket in `gateway/hub.rs`, and the streams an app opens are served by the same router as
//! the loopback API (`gateway/serve.rs`).

use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::State;
use hestia_proto::gateway::GatewayStatus;
use tokio::io::DuplexStream;
use tokio::sync::Notify;
use tokio::sync::mpsc::UnboundedSender;
use tokio::task::AbortHandle;

use crate::api::{ApiError, AppState, blocking};

mod enroll;
mod hub;
mod pairing;
mod serve;
mod setup;

pub use enroll::code as enroll_code;
pub use pairing::{pair, unpair};
pub use setup::{boot, set_up, turn_off};

/// How long a pairing code works.
const CODE_LIFE: Duration = Duration::from_secs(600);
/// Wrong handshakes a code survives before it is spent.
const CODE_TRIES: u8 = 5;

/// The gateway link's shared state: where it points, whether it is up and why not, the running link, and the pairing
/// code waiting to be used.
#[derive(Clone, Default)]
pub struct Gateway {
    inner: Arc<Mutex<Inner>>,
    /// Where tunnelled streams go to be served; started with the first link and kept across restarts.
    streams: Arc<OnceLock<UnboundedSender<DuplexStream>>>,
    /// Woken when an app is unpaired, so the hub closes its sessions at once.
    pub unpaired: Arc<Notify>,
}

#[derive(Default)]
struct Inner {
    url: Option<String>,
    client_token: Option<String>,
    from_config: bool,
    connected: bool,
    error: Option<String>,
    task: Option<AbortHandle>,
    code: Option<Pending>,
    enroll: Vec<Pending>,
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

    /// Records where the gateway is, the client token installs hand to reporters, and whether `config.toml` set it.
    fn configure(&self, url: &str, client_token: Option<String>, from_config: bool) {
        self.with(|inner| {
            inner.url = Some(url.to_owned());
            inner.client_token = client_token.filter(|token| !token.trim().is_empty());
            inner.from_config = from_config;
        });
    }

    /// True when `config.toml` set the gateway up, so the app cannot change it.
    fn set_in_config(&self) -> bool {
        self.with(|inner| inner.from_config)
    }

    /// Keeps the running link's handle, stopping the one before it.
    fn running(&self, task: AbortHandle) {
        if let Some(old) = self.with(|inner| inner.task.replace(task)) {
            old.abort();
        }
    }

    /// Stops the link and forgets where it pointed.
    fn stop(&self) {
        let task = self.with(|inner| std::mem::take(inner).task);
        if let Some(task) = task {
            task.abort();
        }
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

/// `GET /v1/gateway`.
///
/// # Errors
/// When the paired apps cannot be read.
pub async fn status(State(state): State<AppState>) -> Result<Json<GatewayStatus>, ApiError> {
    let store = state.store.clone();
    let devices = blocking(move || pairing::devices(&store)).await?;
    let (url, from_config, reporters, connected, error) =
        state.gateway.with(|inner| (inner.url.clone(), inner.from_config, inner.client_token.is_some(), inner.connected, inner.error.clone()));
    Ok(Json(GatewayStatus { url, from_config, reporters, connected, error, devices }))
}
