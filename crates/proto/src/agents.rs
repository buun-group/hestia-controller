//! AI agents and approvals. An agent (Claude, or any MCP client) connects to [`super::routes::MCP`] with its own
//! token. It reads the lab and runs safe actions by itself; a destructive action becomes an [`Approval`] that waits
//! for the owner in the desktop client.

use hestia_core::{ActionId, Effect, ResourceId};
use serde::{Deserialize, Serialize};

/// An agent the owner allowed in, without its token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentInfo {
    /// Its id.
    pub id: i64,
    /// The owner's name for it, such as `Claude on my laptop`. Shown in approvals and the audit log.
    pub name: String,
    /// When it was made, in Unix milliseconds.
    pub created_at: u64,
    /// When it last called, in Unix milliseconds; 0 when it never has.
    pub last_used_at: u64,
}

/// The answer to `GET` [`super::routes::AGENTS`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentsResponse {
    /// Oldest first.
    pub agents: Vec<AgentInfo>,
    /// The MCP endpoint agents connect to, such as `http://127.0.0.1:7420/mcp`.
    pub endpoint: String,
}

/// The body of `POST` [`super::routes::AGENTS`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewAgentRequest {
    /// A name for it.
    pub name: String,
}

/// The answer to `POST` [`super::routes::AGENTS`]. The token is shown this once and never again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewAgentResponse {
    /// The agent.
    pub agent: AgentInfo,
    /// Its token, for `Authorization: Bearer <token>` on the MCP endpoint.
    pub token: String,
    /// The MCP endpoint.
    pub endpoint: String,
}

/// Where an approval stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalStatus {
    /// Waiting for the owner.
    Pending,
    /// The owner said yes and the action ran; see the outcome.
    Approved,
    /// The owner said no.
    Denied,
    /// Nobody answered in time.
    Expired,
}

/// A destructive action an agent asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Approval {
    /// Its id.
    pub id: i64,
    /// The agent that asked.
    pub agent: String,
    /// The resource.
    pub resource: ResourceId,
    /// The resource's name when asked, for people.
    pub resource_name: String,
    /// The action.
    pub action: ActionId,
    /// The action's label, such as `Reboot`.
    pub label: String,
    /// What the action does.
    pub description: String,
    /// Why the agent asked, in its own words.
    pub reason: String,
    /// When it asked, in Unix milliseconds.
    pub requested_at: u64,
    /// When it lapses unanswered, in Unix milliseconds.
    pub expires_at: u64,
    /// Where it stands.
    pub status: ApprovalStatus,
    /// Once decided and run: whether the action worked.
    pub ok: Option<bool>,
    /// Once decided: what happened.
    pub outcome: Option<String>,
    /// What it would really do, read by the daemon from the exact content it runs. Empty for a plain action, whose
    /// description says it, and from a daemon older than this field.
    #[serde(default)]
    pub effects: Vec<Effect>,
    /// The exact content it runs, such as a manifest object, for reading in full. None for a plain action.
    #[serde(default)]
    pub content: Option<String>,
    /// The SHA-256 of what it runs, in hex. A yes must carry it, so what runs is what was shown.
    #[serde(default)]
    pub digest: String,
}

/// The answer to `GET` [`super::routes::APPROVALS`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalsResponse {
    /// Pending first, then the latest decided, newest first.
    pub approvals: Vec<Approval>,
}

/// The body of `POST` [`super::routes::APPROVAL_DECIDE`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecideRequest {
    /// True to run it, false to refuse it.
    pub approve: bool,
    /// The [`Approval::digest`] the owner read. Needed to approve.
    #[serde(default)]
    pub digest: String,
    /// The owner's reveal code. Needed to approve, so the API token alone is not enough; a missing one is answered
    /// `423 Locked`.
    #[serde(default)]
    pub code: Option<String>,
}
