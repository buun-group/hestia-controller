//! The Hestia Gateway: the relay the owner deploys on Cloudflare (`infra/gateway`), which the daemon dials out to so
//! apps and reporters elsewhere reach it with no port open here. This file holds the link's shared state and the
//! status route. Setting it up (from `config.toml` or the app) is in `gateway/setup.rs`, paired computers in
//! `gateway/pairing.rs`, the socket in `gateway/hub.rs`, and the streams an app opens are served by the same router as
//! the loopback API (`gateway/serve.rs`).

use std::collections::HashMap;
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

mod admit;
mod enroll;
mod hub;
mod links;
mod pairing;
mod serve;
mod setup;

#[cfg(test)]
pub use enroll::answer as enroll_answer;
pub use enroll::code as enroll_code;
pub use links::{link_code, link_status, remove as remove_link, through, unlink};
pub use pairing::{pair, unpair};
pub use setup::{boot, set_up, turn_off};

#[cfg(test)]
mod tests;

/// How long a pairing code works.
const CODE_LIFE: Duration = Duration::from_secs(600);
/// How often wrong enrol codes may write an audit row.
const REFUSED_EVERY: Duration = Duration::from_mins(1);
/// Wrong handshakes a code survives before it is spent.
const CODE_TRIES: u8 = 5;
/// Room in each link stream's pipe between an SSH session and the hub.
const LINK_PIPE: usize = 256 * 1024;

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
    link_code: Option<(Pending, String)>,
    links: HashMap<String, Opener>,
    refused: Refused,
}

/// Wrong enrol codes since the last audit row about them.
#[derive(Default)]
struct Refused {
    count: u64,
    told: Option<Instant>,
}

/// An open link: the gateway channel it is on, and where to hand the hub a pipe to carry as a new stream on it.
#[derive(Clone)]
struct Opener {
    ch: u32,
    hub: UnboundedSender<(u32, DuplexStream)>,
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

    /// Sets a gateway up without dialling it.
    #[cfg(test)]
    pub fn for_tests(&self, url: &str, client_token: &str) {
        self.configure(url, Some(client_token.to_owned()), false);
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

    /// Counts a wrong enrol code. Answers how many came since the last audit row when it is time for another, so a
    /// stranger can add at most one row a minute however fast they try.
    fn enroll_refused(&self) -> Option<u64> {
        self.with(|inner| {
            inner.refused.count += 1;
            if inner.refused.told.is_some_and(|told| told.elapsed() < REFUSED_EVERY) {
                return None;
            }
            inner.refused.told = Some(Instant::now());
            Some(std::mem::take(&mut inner.refused.count))
        })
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

    /// The link code in force, normalised, and the connection it links, if one is.
    pub fn link_code(&self) -> Option<(String, String)> {
        self.with(|inner| {
            inner.link_code.take_if(|(pending, _)| pending.until <= Instant::now() || pending.tries >= CODE_TRIES);
            inner.link_code.as_ref().map(|(pending, connection)| (pending.code.clone(), connection.clone()))
        })
    }

    /// Spends the link code: a machine linked with it.
    pub fn link_code_used(&self) {
        self.with(|inner| inner.link_code = None);
    }

    /// Counts a handshake that failed with the link code.
    pub fn link_code_failed(&self) {
        self.with(|inner| {
            if let Some((pending, _)) = inner.link_code.as_mut() {
                pending.tries += 1;
            }
        });
    }

    /// Records that `connection`'s link is open on channel `ch`, replacing any older one.
    fn link_up(&self, connection: String, ch: u32, hub: UnboundedSender<(u32, DuplexStream)>) {
        self.with(|inner| inner.links.insert(connection, Opener { ch, hub }));
    }

    /// Forgets the link on channel `ch`, if one was there.
    fn link_down(&self, ch: u32) {
        self.with(|inner| inner.links.retain(|_, opener| opener.ch != ch));
    }

    /// Forgets every open link, once the socket that carried them is gone.
    fn links_down(&self) {
        self.with(|inner| inner.links.clear());
    }

    /// True when `connection`'s link is open now.
    pub fn link_online(&self, connection: &str) -> bool {
        self.with(|inner| inner.links.contains_key(connection))
    }

    /// A new stream to `connection`'s SSH server through its link, or none when the link is not open.
    pub fn open_link(&self, connection: &str) -> Option<DuplexStream> {
        let opener = self.with(|inner| inner.links.get(connection).cloned())?;
        let (ours, theirs) = tokio::io::duplex(LINK_PIPE);
        opener.hub.send((opener.ch, ours)).ok()?;
        Some(theirs)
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
