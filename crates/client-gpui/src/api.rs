//! The one module that talks to controllerd, with its parts in `api/`. Calls block, so the UI runs them on GPUI's background executor, never on
//! the window's thread. Every failure becomes a [`ClientError`] with a sentence the UI can show.

mod alerts;
mod channels;
mod credentials;
mod fleet;
mod gateway;
mod history;
mod monitor;
mod quick;
mod saved;
mod shells;
mod stream;
mod updates;

use std::path::PathBuf;
use std::time::Duration;

use hestia_core::{ActionId, ActionSpec, ResourceId};
use hestia_proto::{
    ACTOR, AUTHORIZATION, ActionsResponse, AdapterSpec, AdaptersResponse, AgentsResponse, Approval, ApprovalsResponse, AuditEntry, AuditResponse, BEARER,
    ConnectionInfo, ConnectionRequest, ConnectionsResponse, DecideRequest, ErrorBody, ExecuteRequest, ExecuteResponse, ImportReport, ImportRequest,
    NewAgentRequest, NewAgentResponse, Snapshot, TestResponse, TrustRequest, routes,
};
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
    #[error("no API token. Set HESTIA_API_TOKEN, or start controllerd on this machine so it writes {DEFAULT_TOKEN_FILE}.")]
    NoToken,
    /// The daemon did not answer.
    #[error("cannot reach controllerd at {url}. Start it with pnpm dev, or set HESTIA_URL.")]
    Unreachable {
        /// The address tried.
        url: String,
    },
    /// The daemon refused the token.
    #[error(
        "controllerd refused the API token. Another controllerd may hold this port, such as pnpm dev or one inside WSL: stop it, or check HESTIA_API_TOKEN matches the daemon's."
    )]
    Unauthorized,
    /// The daemon answered with an error of its own.
    #[error("{0}")]
    Refused(String),
    /// Terminals are locked, and the reveal code was not given.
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
            return Ok(Self { agent, base, token: THROUGH_GATEWAY.to_owned() });
        }
        let base = configured_url();
        let token = std::env::var("HESTIA_API_TOKEN").ok().filter(|token| !token.trim().is_empty()).or_else(|| {
            let read = |path: PathBuf| std::fs::read_to_string(path).ok().filter(|token| !token.trim().is_empty());
            match std::env::var("HESTIA_TOKEN_FILE") {
                Ok(path) => read(PathBuf::from(path)),
                Err(_) => read(PathBuf::from(DEFAULT_TOKEN_FILE)).or_else(|| crate::launch::installed_token_file().and_then(read)),
            }
        });
        let token = token.ok_or(ClientError::NoToken)?.trim().to_owned();
        let agent = Agent::config_builder().timeout_global(Some(TIMEOUT)).http_status_as_error(false).build().into();
        Ok(Self { agent, base, token })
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

    /// Runs an action. `confirmed` must be true for a destructive one: the person said yes.
    ///
    /// # Errors
    /// When the daemon cannot be reached, refuses, or the provider fails.
    pub fn execute(&self, resource: &ResourceId, action: &ActionId, confirmed: bool) -> Result<ExecuteResponse, ClientError> {
        let body = ExecuteRequest { resource: resource.clone(), action: action.clone(), confirmed };
        let response = self
            .agent
            .post(self.url(routes::EXECUTE))
            .header(AUTHORIZATION, self.bearer())
            .header(ACTOR, ACTOR_NAME)
            .send_json(&body)
            .map_err(|_| self.unreachable())?;
        read(response)
    }

    /// The agents allowed in, and the MCP endpoint they connect to.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn agents(&self) -> Result<AgentsResponse, ClientError> {
        read(self.agent.get(self.url(routes::AGENTS)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?)
    }

    /// Allows a new agent in. The answer holds its token, which the daemon never shows again.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses the name.
    pub fn new_agent(&self, name: &str) -> Result<NewAgentResponse, ClientError> {
        let body = NewAgentRequest { name: name.to_owned() };
        read(self.agent.post(self.url(routes::AGENTS)).header(AUTHORIZATION, self.bearer()).send_json(&body).map_err(|_| self.unreachable())?)
    }

    /// Revokes an agent; its token stops working at once.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn revoke_agent(&self, id: i64) -> Result<(), ClientError> {
        let route = routes::AGENT.replace("{id}", &id.to_string());
        let response = self.agent.delete(self.url(&route)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?;
        read_empty(response)
    }

    /// Approvals: pending first, then the latest decided.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn approvals(&self) -> Result<Vec<Approval>, ClientError> {
        let response = self.agent.get(self.url(routes::APPROVALS)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?;
        read::<ApprovalsResponse>(response).map(|answer| answer.approvals)
    }

    /// Approves (and so runs) or denies an agent's request. Approving is the person's confirmation.
    ///
    /// # Errors
    /// When the daemon cannot be reached, or the approval was already decided or has lapsed.
    pub fn decide(&self, id: i64, approve: bool) -> Result<Approval, ClientError> {
        let route = routes::APPROVAL_DECIDE.replace("{id}", &id.to_string());
        read(
            self.agent
                .post(self.url(&route))
                .header(AUTHORIZATION, self.bearer())
                .header(ACTOR, ACTOR_NAME)
                .send_json(DecideRequest { approve })
                .map_err(|_| self.unreachable())?,
        )
    }

    /// The adapters the app can connect, with the words for the add form.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn adapters(&self) -> Result<Vec<AdapterSpec>, ClientError> {
        let response = self.agent.get(self.url(routes::ADAPTERS)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?;
        read::<AdaptersResponse>(response).map(|answer| answer.adapters)
    }

    /// Every connection, without keys.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn connections(&self) -> Result<ConnectionsResponse, ClientError> {
        let response = self.agent.get(self.url(routes::CONNECTIONS)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?;
        read::<ConnectionsResponse>(response)
    }

    /// Tries a connection without keeping it, and answers the certificate the device showed.
    ///
    /// # Errors
    /// When the daemon cannot be reached, or the device cannot be reached or refuses the key.
    pub fn test_connection(&self, request: &ConnectionRequest) -> Result<TestResponse, ClientError> {
        read(self.device_call(routes::CONNECTION_TEST).send_json(request).map_err(|_| self.unreachable())?)
    }

    /// Adds a connection after the daemon tests it with the trusted certificate. The key is not kept here.
    ///
    /// # Errors
    /// When the daemon cannot be reached, or the test fails.
    pub fn add_connection(&self, request: &ConnectionRequest) -> Result<ConnectionInfo, ClientError> {
        read(self.device_call(routes::CONNECTIONS).send_json(request).map_err(|_| self.unreachable())?)
    }

    /// Pins a renewed certificate on a connection added in the app.
    ///
    /// # Errors
    /// When the daemon cannot be reached, or the device does not answer with that certificate.
    pub fn trust_connection(&self, id: &str, fingerprint: &str) -> Result<ConnectionInfo, ClientError> {
        let route = routes::CONNECTION_TRUST.replace("{id}", id);
        read(self.device_call(&route).send_json(TrustRequest { fingerprint: fingerprint.to_owned() }).map_err(|_| self.unreachable())?)
    }

    /// Removes a connection added in the app; the daemon forgets its key.
    ///
    /// # Errors
    /// When the daemon cannot be reached or refuses.
    pub fn remove_connection(&self, id: &str) -> Result<(), ClientError> {
        let route = routes::CONNECTION.replace("{id}", id);
        read_empty(self.agent.delete(self.url(&route)).header(AUTHORIZATION, self.bearer()).call().map_err(|_| self.unreachable())?)
    }

    /// A POST that reaches a device through the daemon, so it may take as long as the daemon's own test.
    /// Plans a manifest, or applies it when `request.apply` is true.
    ///
    /// # Errors
    /// See [`ClientError`].
    pub fn import(&self, request: &ImportRequest) -> Result<ImportReport, ClientError> {
        let call = self.agent.post(self.url(routes::IMPORT)).config().timeout_global(Some(IMPORT_TIMEOUT)).build();
        read(call.header(AUTHORIZATION, self.bearer()).header(ACTOR, ACTOR_NAME).send_json(request).map_err(|_| self.unreachable())?)
    }

    fn device_call(&self, route: &str) -> ureq::RequestBuilder<ureq::typestate::WithBody> {
        self.agent.post(self.url(route)).config().timeout_global(Some(TEST_TIMEOUT)).build().header(AUTHORIZATION, self.bearer())
    }

    fn unreachable(&self) -> ClientError {
        // Through a gateway, the proxy knows why better than a refused connection says.
        if let Some(why) = crate::gateway::trouble() {
            return ClientError::Gateway(why);
        }
        ClientError::Unreachable { url: self.base.clone() }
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
        return Err(ClientError::Refused(message));
    }
    Ok(())
}

/// Reads a success body, or the daemon's error sentence.
fn read<T: DeserializeOwned>(mut response: Response<ureq::Body>) -> Result<T, ClientError> {
    check(&mut response)?;
    response.body_mut().read_json::<T>().map_err(|error| ClientError::Unreadable(error.to_string()))
}
