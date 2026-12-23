//! The one module that talks to controllerd, with its parts in `api/`. Calls block, so the UI runs them on GPUI's background executor, never on
//! the window's thread. Every failure becomes a [`ClientError`] with a sentence the UI can show.

mod agents;
mod alerts;
mod channels;
mod connections;
mod credentials;
mod dashboards;
mod fleet;
mod gateway;
mod history;
mod links;
mod monitor;
mod own;
mod quick;
mod saved;
mod shells;
mod stream;
mod updates;

use std::path::PathBuf;
use std::time::Duration;

use hestia_core::{ActionId, ActionSpec, ResourceId};
use hestia_proto::{ACTOR, AUTHORIZATION, ActionsResponse, AuditEntry, AuditResponse, BEARER, ErrorBody, ExecuteRequest, ExecuteResponse, Snapshot, routes};
use serde::de::DeserializeOwned;
use thiserror::Error;
use ureq::Agent;
use ureq::http::Response;

/// The daemon's address when `HESTIA_URL` is unset: controllerd's default on the same machine.
pub const DEFAULT_URL: &str = "http://127.0.0.1:7420";
/// Where controllerd writes a generated token, relative to the working directory, when `HESTIA_TOKEN_FILE` is unset.
const DEFAULT_TOKEN_FILE: &str = ".hestia/api-token";
/// How long one request may take.
const TIMEOUT: Duration = Duration::from_secs(5);
/// How long a stream to a device may stay quiet before it is dropped.
const DEVICE_TIMEOUT: Duration = Duration::from_secs(20);
/// How long a test or add may take: longer than the daemon's own limit for the slowest device, a Windows machine (50
/// seconds), so the daemon's answer, not this window, says what went wrong.
const TEST_TIMEOUT: Duration = Duration::from_secs(60);
/// How long an import may take: it may test and add several devices in turn.
const IMPORT_TIMEOUT: Duration = Duration::from_secs(180);
/// What stands for the API token through a gateway: the daemon replaces it with its own.
const THROUGH_GATEWAY: &str = "gateway";
/// The name this client records in the audit log.
const ACTOR_NAME: &str = "hestia-desktop";
/// Audit entries fetched for the activity list.
const AUDIT_LIMIT: u32 = 20;

/// What can go wrong reaching the daemon.
#[derive(Debug, Clone, Error)]
pub enum ClientError {
    /// No token was found.
    #[error("no API token. Set HESTIA_API_TOKEN, or start controllerd on this machine so it writes one.")]
    NoToken,
    /// The daemon did not answer.
    #[error("cannot reach controllerd at {url}. Start it with pnpm dev, or set HESTIA_URL.")]
    Unreachable {
        /// The address tried.
        url: String,
    },
    /// The daemon refused the token, or holds another one, in which case it was not sent.
    #[error(
        "controllerd does not take this app's API token. Another controllerd may hold this port, such as pnpm dev or one inside WSL: stop it, or check HESTIA_API_TOKEN matches the daemon's."
    )]
    Unauthorized,
    /// What answers cannot prove it is this person's daemon, so nothing was sent to it.
    #[error(
        "what answers at {url} did not prove it is your controllerd, so nothing was sent to it. If your controllerd is older than this app, update it. If you did not expect this, another program holds the port: stop it."
    )]
    Unproven {
        /// The address tried.
        url: String,
    },
    /// The daemon answered with an error of its own.
    #[error("{0}")]
    Refused(String),
    /// The reveal code is needed, and was missing or wrong.
    #[error("{0}")]
    Locked(String),
    /// Through a gateway, the daemon cannot be reached now, and why.
    #[error("{0}")]
    Gateway(String),
    /// The daemon's answer could not be read.
    #[error("controllerd sent an answer this client cannot read ({0}). Are the daemon and client the same version?")]
    Unreadable(String),
}

pub use stream::{Incoming, TerminalWriter};

/// The daemon's address: `HESTIA_URL`, or the default port on this machine.
#[must_use]
pub fn configured_url() -> String {
    let url = std::env::var("HESTIA_URL").ok().filter(|url| !url.is_empty()).unwrap_or_else(|| DEFAULT_URL.to_owned());
    url.trim_end_matches('/').to_owned()
}

/// A connection to one daemon.
pub struct ApiClient {
    agent: Agent,
    base: String,
    token: String,
    /// Checks the daemon before each call; none through a gateway, where the session proves it and no token is sent.
    own: Option<own::Own>,
}

impl ApiClient {
    /// Reads the address from `HESTIA_URL` and the token from `HESTIA_API_TOKEN`, or the file controllerd writes: in
    /// `.hestia/` for `pnpm dev`, else in an installed daemon's data folder.
    ///
    /// # Errors
    /// When no token can be found.
    pub fn from_env() -> Result<Self, ClientError> {
        // Paired through a gateway, and not pointed elsewhere: calls go to the loopback proxy, which carries them to
        // the daemon. The daemon puts its own token on them, so this window needs none.
        if std::env::var("HESTIA_URL").map_or(true, |url| url.is_empty())
            && let Some(base) = crate::gateway::base()
        {
            let agent = Agent::config_builder().timeout_global(Some(TIMEOUT)).http_status_as_error(false).build().into();
            return Ok(Self { agent, base, token: THROUGH_GATEWAY.to_owned(), own: None });
        }
        let base = configured_url();
        let token = std::env::var("HESTIA_API_TOKEN").ok().filter(|token| !token.trim().is_empty()).or_else(|| {
            let read = |path: PathBuf| std::fs::read_to_string(path).ok().filter(|token| !token.trim().is_empty());
            match std::env::var("HESTIA_TOKEN_FILE") {
                Ok(path) => read(PathBuf::from(path)),
                // The folder the window was started in is a developer's checkout only in a debug build, as `pnpm dev`
                // makes; an installed window reads no token from wherever it happens to run.
                Err(_) => cfg!(debug_assertions)
                    .then(|| PathBuf::from(DEFAULT_TOKEN_FILE))
                    .and_then(read)
                    .or_else(|| crate::launch::installed_token_file().and_then(read)),
            }
        });
        let token = token.ok_or(ClientError::NoToken)?.trim().to_owned();
        Ok(Self::new(base, token))
    }

    /// A client for the daemon at `base` that sends it `token` once it has proved it holds it.
    fn new(base: String, token: String) -> Self {
        let own = own::Own::new(&base, &token);
        let agent = Agent::config_builder().timeout_global(Some(TIMEOUT)).http_status_as_error(false).middleware(own.clone()).build().into();
        Self { agent, base, token, own: Some(own) }
    }

    /// The daemon's address, for the UI.
    #[must_use]
    pub fn base(&self) -> &str {
        &self.base
    }

    fn url(&self, route: &str) -> String {
        format!("{}{route}", self.base)
    }

    fn bearer(&self) -> String {
        format!("{BEARER}{}", self.token)
    }

    /// The whole lab, as the daemon last polled it.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn snapshot(&self) -> Result<Snapshot, ClientError> {
        let response = self.agent.get(self.url(routes::SNAPSHOT)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?;
        read(response)
    }

    /// Has the daemon poll every device now, and answers that fresh snapshot (a slow device can take most of a minute).
    ///
    /// # Errors
    /// When the daemon cannot be reached, refuses the token, or answers something unreadable.
    pub fn refresh(&self) -> Result<Snapshot, ClientError> {
        read(self.device_call(routes::REFRESH).send_empty().map_err(|_| self.unreachable())?)
    }

    /// The newest audit entries.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn audit(&self) -> Result<Vec<AuditEntry>, ClientError> {
        let response = self
            .agent
            .get(self.url(routes::AUDIT))
            .query("limit", AUDIT_LIMIT.to_string())
            .header(AUTHORIZATION, self.bearer())
            .call()
            .map_err(|_| self.unreachable())?;
        read::<AuditResponse>(response).map(|answer| answer.entries)
    }

    /// What one resource offers now.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn actions(&self, resource: &ResourceId) -> Result<Vec<ActionSpec>, ClientError> {
        let response = self
            .agent
            .get(self.url(routes::ACTIONS))
            .query("resource", resource.as_str())
            .header(AUTHORIZATION, self.bearer())
            .call()
            .map_err(|_| self.unreachable())?;
        read::<ActionsResponse>(response).map(|answer| answer.actions)
    }

    /// Runs an action. `confirmed` must be true for a destructive one: the person said yes. `code` is the reveal code,
    /// needed then while the lock is on ([`ClientError::Locked`] says so).
    ///
    /// # Errors
    /// When the daemon cannot be reached, refuses, or the provider fails.
    pub fn execute(&self, resource: &ResourceId, action: &ActionId, confirmed: bool, code: Option<String>) -> Result<ExecuteResponse, ClientError> {
        let body = ExecuteRequest { resource: resource.clone(), action: action.clone(), confirmed, code };
        let response = self
            .agent
            .post(self.url(routes::EXECUTE))
            .header(AUTHORIZATION, self.bearer())
            .header(ACTOR, ACTOR_NAME)
            .send_json(&body)
            .map_err(|_| self.unreachable())?;
        read(response)
    }

    /// A POST that reaches a device through the daemon, so it may take as long as the daemon's own test.
    fn device_call(&self, route: &str) -> ureq::RequestBuilder<ureq::typestate::WithBody> {
        self.agent.post(self.url(route)).config().timeout_global(Some(TEST_TIMEOUT)).build().header(AUTHORIZATION, self.bearer())
    }

    fn unreachable(&self) -> ClientError {
        // Through a gateway, the proxy knows why better than a refused connection says.
        if let Some(why) = crate::gateway::trouble() {
            return ClientError::Gateway(why);
        }
        self.own.as_ref().and_then(own::Own::trouble).unwrap_or_else(|| ClientError::Unreachable { url: self.base.clone() })
    }
}

/// Reads a success with no body, or the daemon's error sentence.
fn read_empty(mut response: Response<ureq::Body>) -> Result<(), ClientError> {
    check(&mut response)
}

/// Turns an error status into its [`ClientError`].
fn check(response: &mut Response<ureq::Body>) -> Result<(), ClientError> {
    let status = response.status();
    if status == ureq::http::StatusCode::UNAUTHORIZED {
        return Err(ClientError::Unauthorized);
    }
    if !status.is_success() {
        let message = response.body_mut().read_json::<ErrorBody>().map_or_else(|_| format!("controllerd answered {status}"), |body| body.error);
        return Err(if status == ureq::http::StatusCode::LOCKED { ClientError::Locked(message) } else { ClientError::Refused(message) });
    }
    Ok(())
}

/// Reads a success body, or the daemon's error sentence.
fn read<T: DeserializeOwned>(mut response: Response<ureq::Body>) -> Result<T, ClientError> {
    check(&mut response)?;
    response.body_mut().read_json::<T>().map_err(|error| ClientError::Unreadable(error.to_string()))
}
