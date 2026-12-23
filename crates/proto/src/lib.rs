//! The controllerd API contract, shared by the daemon and every client, so neither side can drift from the other.
//!
//! JSON over HTTP, versioned under `/v1`. Every route but [`routes::HEALTH`] needs `Authorization: Bearer <token>`.
//! A change here is a change to both the daemon and the client: never rename a field a shipped client reads.

mod agents;
mod alerts;
mod connections;
mod credentials;
mod dashboards;
mod fleet;
pub mod gateway;
mod history;
mod link;
mod manifest;
mod notifications;
mod quick;
mod saved;
mod shells;

pub use agents::{AgentInfo, AgentsResponse, Approval, ApprovalStatus, ApprovalsResponse, DecideRequest, NewAgentRequest, NewAgentResponse};
pub use alerts::{AckRequest, Alert, AlertsResponse, Severity};
pub use connections::{
    AdapterSpec, AdaptersResponse, ConnectionInfo, ConnectionRequest, ConnectionSource, ConnectionsResponse, RenameRequest, ReportRequest, ReporterEndpoint,
    TestResponse, TrustRequest,
};
pub use credentials::{CredentialInfo, CredentialRequest, CredentialsResponse};
pub use dashboards::{
    AlertList, Chart, DEFAULT_COLUMNS, Dashboard, DashboardDoc, DashboardInfo, DashboardSource, DashboardsResponse, Gauge, HealthGrid, MAX_COLUMNS, MAX_NAME,
    MAX_SOURCE, MAX_WIDGETS, Note, Reduce, Select, Stat, Table, Widget, WidgetIcon,
};
pub use fleet::{
    AgentRun, DeviceCode, EnvironmentRequest, FleetEnvironment, FleetKey, FleetKeyRequest, FleetResponse, FleetSettings, GithubAccount, GithubLink, RunStatus,
    SessionRequest, Worker,
};
use hestia_core::{ActionId, ActionResult, ActionSpec, Health, Metric, ProviderInfo, Resource, ResourceId};
pub use history::{HISTORY_MAX_HOURS, HistoryRequest, HistoryResponse, Series};
pub use link::{LinkCode, LinkStatus};
pub use manifest::{ImportReport, ImportRequest, ImportStep, StepKind, StepOutcome};
pub use notifications::{ChannelInfo, ChannelKind, ChannelRequest, ChannelTestRequest, ChannelTestResponse, ChannelsResponse, Level};
pub use quick::{QUICK_COMMAND_MAX, QUICK_LABEL_MAX, QuickCommand, QuickRequest, QuickResponse, TERMINAL_CODE, TerminalLock, TerminalLockRequest};
pub use saved::{ICON_MAX, IconRequest, REVEAL_CODE_MIN, RevealCodeRequest, RevealRequest, RevealResponse, RevealStatus, Saved, valid_icon};
use serde::{Deserialize, Serialize};
pub use shells::{
    LINKED_SHELL, LoginKind, MonitorResponse, NewKeyResponse, ShellInfo, ShellLogin, ShellRequest, ShellTestResponse, ShellsResponse, WSL_DISTRO_MAX, frame,
    valid_distro,
};

/// The API's routes. Paths with `{id}` take a URL-encoded [`ResourceId`].
pub mod routes {
    /// `GET`: liveness and version, without a token.
    pub const HEALTH: &str = "/v1/health";
    /// `GET`: every provider with its resources and latest metrics, as [`super::Snapshot`].
    pub const SNAPSHOT: &str = "/v1/snapshot";
    /// `POST`: poll every provider now, and answer the fresh [`super::Snapshot`] once that poll is done.
    pub const REFRESH: &str = "/v1/refresh";
    /// `GET`: the actions one resource offers, as [`super::ActionsResponse`]. Query `resource=<id>`.
    pub const ACTIONS: &str = "/v1/actions";
    /// `POST`: run an action, with [`super::ExecuteRequest`]; answers [`super::ExecuteResponse`].
    pub const EXECUTE: &str = "/v1/actions/execute";
    /// `GET`: the newest audit entries, as [`super::AuditResponse`]. Query `limit=<n>`.
    pub const AUDIT: &str = "/v1/audit";
    /// `GET`: the agents allowed in, as [`super::AgentsResponse`]. `POST` [`super::NewAgentRequest`] makes one and
    /// answers [`super::NewAgentResponse`] with its token, once.
    pub const AGENTS: &str = "/v1/agents";
    /// `DELETE`: revokes an agent; its token stops working at once.
    pub const AGENT: &str = "/v1/agents/{id}";
    /// `GET`: approvals, as [`super::ApprovalsResponse`].
    pub const APPROVALS: &str = "/v1/approvals";
    /// `POST` [`super::DecideRequest`]: approve (and run) or deny one; answers the [`super::Approval`].
    pub const APPROVAL_DECIDE: &str = "/v1/approvals/{id}";
    /// `POST`: the Model Context Protocol endpoint (JSON-RPC 2.0, Streamable HTTP, JSON answers). Takes an agent's
    /// token, never the owner's.
    pub const MCP: &str = "/mcp";
    /// `GET`: the adapters the app can connect, as [`super::AdaptersResponse`].
    pub const ADAPTERS: &str = "/v1/adapters";
    /// `GET`: every connection, as [`super::ConnectionsResponse`]. `POST` [`super::ConnectionRequest`] adds one after
    /// testing it, and answers its [`super::ConnectionInfo`].
    pub const CONNECTIONS: &str = "/v1/connections";
    /// `POST` [`super::ConnectionRequest`]: tries a connection without keeping it; answers [`super::TestResponse`].
    pub const CONNECTION_TEST: &str = "/v1/connections/test";
    /// `DELETE`: removes a connection added in the app, with its key. `PATCH` [`super::RenameRequest`]: renames it.
    pub const CONNECTION: &str = "/v1/connections/{id}";
    /// `POST` [`super::TrustRequest`]: pins a renewed certificate; answers the [`super::ConnectionInfo`].
    pub const CONNECTION_TRUST: &str = "/v1/connections/{id}/trust";
    /// `POST`: plan or apply a manifest.
    pub const IMPORT: &str = "/v1/import";
    /// `GET`: every saved SSH login, as [`super::ShellsResponse`]. `POST` [`super::ShellRequest`] keeps one after
    /// testing it with the trusted host key, and answers its [`super::ShellInfo`].
    pub const SHELLS: &str = "/v1/shells";
    /// `POST`: a reporter's readings, on the reporter port only, for connection `{id}`.
    pub const REPORT: &str = "/v1/report/{id}";
    /// `POST` [`super::ShellRequest`]: logs in without keeping anything; answers [`super::ShellTestResponse`].
    pub const SHELL_TEST: &str = "/v1/shells/test";
    /// `POST`: makes an Ed25519 key pair, held by the daemon for a while; answers [`super::NewKeyResponse`].
    pub const SHELL_KEYS: &str = "/v1/shells/keys";
    /// `DELETE`: forgets a saved login and its secret.
    pub const SHELL: &str = "/v1/shells/{id}";
    /// `GET`: every saved credential, as [`super::CredentialsResponse`]. `POST` [`super::CredentialRequest`] keeps one
    /// and answers its [`super::CredentialInfo`].
    pub const CREDENTIALS: &str = "/v1/credentials";
    /// `DELETE`: forgets a saved credential and its key. Connections added with it keep their own copy.
    pub const CREDENTIAL: &str = "/v1/credentials/{id}";
    /// `GET` with `Upgrade: hestia-terminal`: opens a terminal on a saved login. Query `cols` and `rows`. Answers
    /// `101 Switching Protocols`, then carries [`super::frame`]s; or an error body when the login fails. On a Windows
    /// machine, query `wsl` names a WSL distribution to open in place of PowerShell ([`super::valid_distro`]).
    pub const TERMINAL: &str = "/v1/shells/{id}/terminal";
    /// `POST`: installs `hestia-reporter` on login `{id}`'s machine over that login, and adds its reporter connection
    /// with a new key the daemon keeps ([`super::MonitorResponse`]). Takes the reveal code while terminals are locked.
    pub const SHELL_MONITOR: &str = "/v1/shells/{id}/monitor";
    /// `GET`: the gateway's address, whether the daemon is connected to it, and the paired apps
    /// ([`super::gateway::GatewayStatus`]). `PUT` [`super::gateway::GatewaySetup`]: sets the gateway up from the app,
    /// once it answers the token. `DELETE`: turns a gateway set up in the app off.
    pub const GATEWAY: &str = "/v1/gateway";
    /// `POST`: a one-time code that pairs one more app to reach the daemon through the gateway
    /// ([`super::gateway::PairCode`]). Takes the reveal code.
    pub const GATEWAY_PAIR: &str = "/v1/gateway/pair";
    /// `POST`: a one-time code for Add a machine, and the install lines that use it
    /// ([`super::gateway::EnrollCode`]). Needs a gateway with its client token.
    pub const GATEWAY_ENROLL: &str = "/v1/gateway/enroll";
    /// `DELETE`: unpairs the app with Noise key `{key}`.
    pub const GATEWAY_DEVICE: &str = "/v1/gateway/devices/{key}";
    /// The link that carries SSH to a reporter's machine through the gateway. `GET`: whether it is linked and online
    /// ([`super::LinkStatus`]). `POST`: a one-time code to run with `hestia-reporter link` on the machine
    /// ([`super::LinkCode`]); takes the reveal code. `DELETE`: unlinks it and closes it at once.
    pub const CONNECTION_LINK: &str = "/v1/connections/{id}/link";
    /// `GET`: whether terminals ask for the reveal code, as [`super::TerminalLock`]; `PUT`: turns that on or off,
    /// from [`super::TerminalLockRequest`], with the code. While on, a terminal open carries the code in
    /// [`super::TERMINAL_CODE`], or is answered `423 Locked`.
    pub const TERMINAL_LOCK: &str = "/v1/terminal/lock";
    /// `GET`: every quick command, as [`super::QuickResponse`]; `POST`: keeps one, from [`super::QuickRequest`].
    pub const QUICK: &str = "/v1/quick";
    /// `DELETE`: forgets a quick command.
    pub const QUICK_ONE: &str = "/v1/quick/{id}";
    /// `PUT`: sets the icon a connection or SSH login shows, from [`super::IconRequest`].
    pub const ICONS: &str = "/v1/icons";
    /// `GET`: whether a reveal code is set, as [`super::RevealStatus`]; `PUT`: sets or changes it, from
    /// [`super::RevealCodeRequest`].
    pub const REVEAL: &str = "/v1/reveal";
    /// `POST`: a kept secret for the reveal code, from [`super::RevealRequest`]. Every answer is audited; wrong codes
    /// lock it for a while.
    pub const REVEAL_SECRET: &str = "/v1/reveal/secret";
    /// `POST`: looks for a newer Hestia now, on the stable or beta channel ([`crate::UpdateCheckRequest`]).
    pub const UPDATES_CHECK: &str = "/v1/updates/check";
    /// `POST`: downloads this machine's installer for a release and checks it against the release's `SHA256SUMS`.
    pub const UPDATES_DOWNLOAD: &str = "/v1/updates/download";
    /// POST: a resource's readings over time.
    pub const HISTORY: &str = "/v1/history";
    /// GET: every dashboard, as [`super::DashboardsResponse`]. POST [`super::DashboardSource`]: makes one; answers the
    /// [`super::DashboardDoc`].
    pub const DASHBOARDS: &str = "/v1/dashboards";
    /// POST [`super::DashboardSource`]: checks YAML without keeping it; answers the parsed [`super::Dashboard`], or
    /// 400 with what to fix and where.
    pub const DASHBOARD_CHECK: &str = "/v1/dashboards/check";
    /// GET: one dashboard. PUT [`super::DashboardSource`]: replaces its YAML. DELETE: removes it.
    pub const DASHBOARD: &str = "/v1/dashboards/{id}";
    /// `GET`: compute agents, as [`super::FleetResponse`]; `PUT` [`super::FleetSettings`] sets the limits.
    pub const FLEET: &str = "/v1/fleet";
    /// `PUT` [`super::FleetKeyRequest`]: keeps the Claude or git token for agents, or forgets it.
    pub const FLEET_KEYS: &str = "/v1/fleet/keys";
    /// `POST`: stops an agent run.
    pub const FLEET_CANCEL: &str = "/v1/fleet/runs/{id}/cancel";
    /// GitHub sign-in for agents: GET where it stands, POST to start it, DELETE to sign out.
    pub const FLEET_GITHUB: &str = "/v1/fleet/github";
    /// `POST`: the owner starts an interactive session on a lent machine.
    pub const FLEET_SESSIONS: &str = "/v1/fleet/sessions";
    /// `GET` with `Upgrade: hestia-terminal`: attaches to a running session. Query `cols` and `rows`.
    pub const FLEET_TERMINAL: &str = "/v1/fleet/runs/{id}/terminal";
    /// `PUT`: keeps or removes a repository's environment.
    pub const FLEET_ENVIRONMENTS: &str = "/v1/fleet/environments";
    /// GET: open alerts, then the latest resolved.
    pub const ALERTS: &str = "/v1/alerts";
    /// POST: marks one alert, or every open one, seen.
    pub const ALERTS_ACK: &str = "/v1/alerts/ack";
    /// GET: notification channels. POST: adds one.
    pub const CHANNELS: &str = "/v1/channels";
    /// POST: sends a test message through a kept or a new channel.
    pub const CHANNEL_TEST: &str = "/v1/channels/test";
    /// DELETE: removes a channel and its sealed URL.
    pub const CHANNEL: &str = "/v1/channels/{id}";
}

/// The header carrying the token.
pub const AUTHORIZATION: &str = "authorization";
/// The scheme before the token in [`AUTHORIZATION`].
pub const BEARER: &str = "Bearer ";

/// The answer to [`routes::HEALTH`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthResponse {
    /// The daemon's version.
    pub version: String,
    /// The answer to the [`CHALLENGE`] in the request: [`proof_message`] signed with the API token (HMAC-SHA256, in
    /// hex). It shows the daemon holds the token without the token crossing the wire. None without a challenge, and
    /// from a daemon older than this field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proof: Option<String>,
}

/// The header a client puts a fresh random challenge in, to have [`routes::HEALTH`] prove it holds the API token.
pub const CHALLENGE: &str = "x-hestia-challenge";
/// The fewest and most characters a challenge has; all are hex.
pub const CHALLENGE_LEN: std::ops::RangeInclusive<usize> = 32..=128;

/// What a proof signs: the challenge under a fixed prefix, so a proof is never a signature of anything else.
#[must_use]
pub fn proof_message(challenge: &str) -> String {
    format!("hestia-health-v1:{challenge}")
}

/// One provider as the daemon last polled it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderSnapshot {
    /// What it is.
    pub info: ProviderInfo,
    /// Whether the last poll reached it.
    pub health: Health,
    /// The last poll's error, when it failed.
    pub error: Option<String>,
    /// Its resources, parents before children.
    pub resources: Vec<Resource>,
    /// Its latest readings.
    pub metrics: Vec<Metric>,
}

/// The answer to [`routes::SNAPSHOT`]: the whole lab, as of `polled_at`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Snapshot {
    /// When the daemon last finished a poll, in Unix milliseconds; 0 before the first.
    pub polled_at: u64,
    /// Every configured provider, sorted by id.
    pub providers: Vec<ProviderSnapshot>,
    /// A newer Hestia release than the daemon runs, when the daemon found one.
    #[serde(default)]
    pub update: Option<Release>,
    /// The open alerts, most severe and newest first.
    #[serde(default)]
    pub alerts: Vec<Alert>,
}

/// A published Hestia release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    /// Its version, such as `0.2.0`.
    pub version: String,
    /// Its page, with the notes and downloads.
    pub url: String,
    /// True for a beta (a GitHub pre-release).
    #[serde(default)]
    pub beta: bool,
}

/// The body of [`routes::UPDATES_CHECK`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct UpdateCheckRequest {
    /// True to count betas as well as stable releases.
    #[serde(default)]
    pub beta: bool,
}

/// The answer to [`routes::UPDATES_CHECK`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateStatus {
    /// The version the daemon runs, which the installer gave the window too.
    pub current: String,
    /// The newest release on the channel, when there is one.
    pub latest: Option<Release>,
    /// True when `latest` is later than `current`.
    pub newer: bool,
}

/// The body of [`routes::UPDATES_DOWNLOAD`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateDownloadRequest {
    /// The release's version, such as `0.3.0` or `0.3.0-beta.1`.
    pub version: String,
}

/// The answer to [`routes::UPDATES_DOWNLOAD`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateDownload {
    /// Where the checked installer was saved, on the daemon's machine (the window's own).
    pub path: String,
    /// True when the file is an installer to open; false for an `AppImage`, which is shown in its folder instead.
    pub opens: bool,
}

/// Where Hestia's source, documentation and issues live: the app's help button opens it.
pub const REPOSITORY: &str = "https://github.com/buun-group/hestia-controller";
/// Where the repository's files are served raw, by branch: the reporter's install scripts (`install/`) come from here.
pub const RAW_FILES: &str = "https://raw.githubusercontent.com/buun-group/hestia-controller";

/// The answer to [`routes::ACTIONS`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionsResponse {
    /// The resource asked about.
    pub resource: ResourceId,
    /// What it offers now.
    pub actions: Vec<ActionSpec>,
}

/// The body of [`routes::EXECUTE`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecuteRequest {
    /// The resource to act on.
    pub resource: ResourceId,
    /// The action to run.
    pub action: ActionId,
    /// Must be true for a destructive action: the person said yes to the confirmation.
    pub confirmed: bool,
    /// The owner's reveal code, when the daemon asks for it with `423 Locked`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

/// The answer to [`routes::EXECUTE`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecuteResponse {
    /// What came of it.
    pub result: ActionResult,
    /// The audit entry written for it.
    pub audit_id: i64,
}

/// One line of the audit log: who did what, when, and what came of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditEntry {
    /// Its id, rising.
    pub id: i64,
    /// When, in Unix milliseconds.
    pub at: u64,
    /// Who: the client's name for itself, from the `x-hestia-actor` header.
    pub actor: String,
    /// The resource acted on.
    pub resource: ResourceId,
    /// The action run.
    pub action: ActionId,
    /// Whether it worked.
    pub ok: bool,
    /// What happened.
    pub message: String,
}

/// The answer to [`routes::AUDIT`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditResponse {
    /// Newest first.
    pub entries: Vec<AuditEntry>,
}

/// The header a client names itself in, for the audit log.
pub const ACTOR: &str = "x-hestia-actor";

/// The body of every error answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorBody {
    /// What went wrong and what to do.
    pub error: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn execute_request_round_trips() -> Result<(), serde_json::Error> {
        let request = ExecuteRequest { resource: ResourceId::new("lab", "vm/101"), action: ActionId("power_off".into()), confirmed: true, code: None };
        let text = serde_json::to_string(&request)?;
        assert_eq!(serde_json::from_str::<ExecuteRequest>(&text)?, request);
        Ok(())
    }
}
