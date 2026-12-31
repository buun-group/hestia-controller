//! Compute agents: the machines the owner lends to Claude agents, the limits on them, and the agents that ran. The
//! owner sets these in the app; an agent spawns runs over MCP. The keys (a Claude token and a git token) go in once
//! and never come back out.

use serde::{Deserialize, Serialize};

/// One machine lent to agents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Worker {
    /// The connection's provider id.
    pub provider: String,
    /// The most agents it runs at once.
    pub max: u32,
}

/// The owner's limits for compute agents.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FleetSettings {
    /// The machines lent to agents. A machine not listed never gets one.
    pub workers: Vec<Worker>,
    /// The most agents running at once across every machine. Asking for more files an approval.
    pub max_total: u32,
    /// The cores each agent may use.
    pub cpus: f32,
    /// The memory each agent may use, in MiB.
    pub memory_mib: u32,
    /// The longest an agent may run, in minutes.
    pub max_minutes: u32,
    /// The repositories agents may work in on their own ask, as https addresses. Any other asks the owner first. A
    /// request without it, from a window older than this field, leaves the kept list as it is; the daemon always
    /// answers it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repos: Option<Vec<String>>,
}

/// The default limits: no machines yet, four agents, two cores and 4 GiB each, an hour each.
impl Default for FleetSettings {
    fn default() -> Self {
        Self { workers: Vec::new(), max_total: 4, cpus: 2.0, memory_mib: 4096, max_minutes: 60, repos: None }
    }
}

/// Where an agent run stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    /// Its machine is building the sandbox image, the first time only.
    Preparing,
    /// Working.
    Running,
    /// Finished; see the exit code, the push and the report.
    Finished,
    /// Could not start, or its sandbox vanished.
    Failed,
    /// The owner or the agent that asked stopped it.
    Cancelled,
}

/// One agent run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentRun {
    /// Its id.
    pub id: i64,
    /// The machine it runs on.
    pub provider: String,
    /// The repository it works in.
    pub repo: String,
    /// The branch it works on and pushes.
    pub branch: String,
    /// The task, as asked.
    pub task: String,
    /// Who asked: the agent's name.
    pub requested_by: String,
    /// Where it stands.
    pub status: RunStatus,
    /// When it started, in Unix milliseconds.
    pub started_at: i64,
    /// When it finished, in Unix milliseconds.
    pub finished_at: Option<i64>,
    /// Claude's exit code.
    pub exit_code: Option<i32>,
    /// True when it pushed its branch.
    pub pushed: bool,
    /// Commits it made.
    pub commits: u32,
    /// Its final report, or why it failed.
    pub report: Option<String>,
    /// True for an interactive session the owner attaches to, rather than an agent working alone.
    #[serde(default)]
    pub interactive: bool,
}

/// `POST /v1/fleet/sessions`: an interactive session for the owner.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionRequest {
    /// The repository to clone, as an https address.
    pub repo: String,
    /// The branch to start from; the default branch when none.
    #[serde(default)]
    pub base: Option<String>,
    /// The machine, by provider id; the idlest one when none.
    #[serde(default)]
    pub machine: Option<String>,
    /// The first message to Claude; none to start at an empty prompt.
    #[serde(default)]
    pub task: String,
}

/// What a sandbox gets for one repository: a setup command run after the clone, and environment variables.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FleetEnvironment {
    /// The repository, as an https address.
    pub repo: String,
    /// The setup command, such as `pnpm install`; empty for none.
    pub setup: String,
    /// The variables' names. Their values stay sealed on the daemon.
    pub env_keys: Vec<String>,
    /// True when its sandboxes get the graphics tools (Chromium and Blender), more shared memory, and the machine's
    /// graphics card when it has one. Absent from a daemon older than this field.
    #[serde(default)]
    pub graphics: bool,
}

/// `PUT /v1/fleet/environments`: keeps a repository's environment, or removes it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvironmentRequest {
    /// The repository, as an https address.
    pub repo: String,
    /// The setup command; empty for none.
    #[serde(default)]
    pub setup: String,
    /// Variables as `KEY=VALUE`, separated by spaces or lines. None keeps the ones kept; empty clears them.
    #[serde(default)]
    pub env: Option<String>,
    /// True to remove the environment.
    #[serde(default)]
    pub remove: bool,
    /// Whether its sandboxes get the graphics tools. None, from a window older than this field, keeps what is kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graphics: Option<bool>,
}

/// `GET /v1/fleet`: the limits, whether the keys are set, and the latest runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FleetResponse {
    /// The limits.
    pub settings: FleetSettings,
    /// True when a Claude token is kept.
    pub claude_key: bool,
    /// True when a git token is kept.
    pub git_key: bool,
    /// The latest runs, newest first.
    pub runs: Vec<AgentRun>,
    /// GitHub sign-in, from a daemon that offers it.
    #[serde(default)]
    pub github: Option<GithubLink>,
    /// Each repository's environment.
    #[serde(default)]
    pub environments: Vec<FleetEnvironment>,
    /// The connections that can start sandboxes, by provider id, so the window offers exactly those to lend. None
    /// from a daemon older than this field.
    #[serde(default)]
    pub lendable: Option<Vec<String>>,
}

/// GitHub sign-in for agents: one OAuth token, from the device flow, that clones and pushes for every organisation the
/// owner granted on GitHub's consent page. It is kept as the git token.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GithubLink {
    /// False when the daemon has no OAuth client id, so only a pasted token works.
    pub available: bool,
    /// The account signed in, when the git token came from signing in.
    pub account: Option<GithubAccount>,
    /// The code to enter on GitHub, while a sign-in waits for it.
    pub waiting: Option<DeviceCode>,
    /// Why the last sign-in did not finish.
    pub problem: Option<String>,
}

/// The GitHub account agents push as.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GithubAccount {
    /// Its login.
    pub login: String,
    /// The organisations it can reach with this token, as GitHub lists them.
    pub orgs: Vec<String>,
    /// When it was signed in, in Unix milliseconds.
    pub linked_at: i64,
}

/// What the owner types on GitHub to finish signing in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceCode {
    /// The code, such as `WDJB-MJHT`.
    pub user_code: String,
    /// Where to type it: `https://github.com/login/device`.
    pub verification_uri: String,
    /// When the code stops working, in Unix milliseconds.
    pub expires_at: i64,
}

/// Which key [`FleetKeyRequest`] sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FleetKey {
    /// From `claude setup-token`.
    Claude,
    /// A token that may clone and push the repositories agents work in.
    Git,
}

/// `PUT /v1/fleet/keys`: keeps a key, or with an empty value forgets it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FleetKeyRequest {
    /// Which key.
    pub key: FleetKey,
    /// The key; empty to forget it.
    pub value: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_daemon_or_window_reads_as_no_graphics_and_no_list() -> Result<(), serde_json::Error> {
        // A daemon from before graphics tools answers neither field.
        let kept: FleetEnvironment = serde_json::from_str(r#"{"repo":"https://github.com/me/app","setup":"","env_keys":[]}"#)?;
        assert!(!kept.graphics);
        let fleet: FleetResponse = serde_json::from_str(r#"{"settings":{},"claude_key":true,"git_key":false,"runs":[]}"#)?;
        assert_eq!(fleet.lendable, None, "the window then falls back to Linux machines");
        // A window from before the switch sends none, which keeps the choice; this one says it either way.
        let old: EnvironmentRequest = serde_json::from_str(r#"{"repo":"https://github.com/me/app"}"#)?;
        assert_eq!(old.graphics, None);
        assert!(!serde_json::to_string(&old)?.contains("graphics"));
        let off = EnvironmentRequest { graphics: Some(false), ..old };
        assert!(serde_json::to_string(&off)?.contains(r#""graphics":false"#));
        Ok(())
    }
}
