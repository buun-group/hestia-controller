//! The words for compute agents: the settings section that lends machines to Claude agents, sets their limits and
//! takes their tokens, and the runs list.

use hestia_proto::RunStatus;

/// The settings section's name.
pub const SECTION_AGENTS: &str = "Compute agents";
/// The section's lead.
pub const FLEET_LEAD: &str = "Let your Claude start sub-agents on your other machines, so their builds and tests use that hardware instead of this computer. Each agent works in a fresh container on its own git branch, pushes it, and reports back.";
/// The keys block.
pub const FLEET_KEYS: &str = "Keys";
/// The Claude token's row.
pub const FLEET_CLAUDE: &str = "Claude token";
/// How to get it.
pub const FLEET_CLAUDE_HINT: &str = "Run claude setup-token on any computer and paste the token. Agents use your Claude plan.";
/// Its field.
pub const FLEET_CLAUDE_PLACEHOLDER: &str = "sk-ant-oat01-...";
/// The git token's row.
pub const FLEET_GIT: &str = "Git token";
/// What it needs.
pub const FLEET_GIT_HINT: &str = "A GitHub token that can read and push to the repositories agents work in. Fine-grained, contents read and write.";
/// Its field.
pub const FLEET_GIT_PLACEHOLDER: &str = "github_pat_...";
/// A key that is kept.
pub const FLEET_KEY_SET: &str = "Set";
/// A key that is missing.
pub const FLEET_KEY_MISSING: &str = "Not set";
/// Keep the typed key.
pub const FLEET_SAVE_KEY: &str = "Save";
/// Forget the kept key.
pub const FLEET_FORGET_KEY: &str = "Remove";
/// After a key is kept or forgotten.
pub const FLEET_KEY_SAVED: &str = "Key updated";
/// The GitHub row.
pub const FLEET_GITHUB: &str = "GitHub";
/// What signing in does.
pub const FLEET_GITHUB_HINT: &str =
    "Sign in once and agents clone and push as you, in every organisation where the Hestia (Buun Group) app is installed. No token to make.";
/// Start signing in.
pub const FLEET_GITHUB_SIGN_IN: &str = "Sign in with GitHub";
/// Forget the account.
pub const FLEET_GITHUB_SIGN_OUT: &str = "Sign out";
/// Stop a sign-in waiting.
pub const FLEET_GITHUB_CANCEL: &str = "Cancel";
/// Above the code.
pub const FLEET_GITHUB_CODE: &str = "Enter this code on GitHub. It is on your clipboard.";
/// Under the code.
pub const FLEET_GITHUB_WAITING: &str = "Waiting for GitHub. Paste the code on its page and press Authorize.";
/// Open GitHub's page again.
pub const FLEET_GITHUB_OPEN: &str = "Open GitHub";
/// Copy the code again.
pub const FLEET_GITHUB_COPY: &str = "Copy code";
/// The signed-in pill.
pub const FLEET_GITHUB_SIGNED_IN: &str = "Signed in";
/// After signing in.
pub const FLEET_GITHUB_DONE: &str = "Signed in to GitHub";
/// How to add an organisation, and what signing out does.
pub const FLEET_GITHUB_MORE: &str = "Missing an organisation? Install the Hestia (Buun Group) app there, then sign out and in again. Signing out forgets the token here; revoke it under GitHub Settings, Applications.";
/// The token row, when signing in is offered.
pub const FLEET_GIT_INSTEAD: &str = "Or paste a token";
/// The machines block.
pub const FLEET_MACHINES: &str = "Machines";
/// What lending a machine means.
pub const FLEET_MACHINES_HINT: &str =
    "Agents only run on machines you turn on here. They need Docker, and the SSH user in the docker group. A Windows machine runs them in WSL.";
/// When no connection can start sandboxes.
pub const FLEET_NO_MACHINES: &str = "No machine that can run agents is connected yet. Add a Linux or Windows machine over SSH in Connections, then turn it on here. A machine that only sends its readings cannot run them.";
/// The repositories block.
pub const FLEET_REPOS: &str = "Repositories";
/// What listing a repository means.
pub const FLEET_REPOS_HINT: &str = "Agents work in these without asking you, and in any repository you keep an environment for. For any other they wait for your approval, since an agent there runs that repository's code with your Claude token and network.";
/// When none is listed.
pub const FLEET_NO_REPOS: &str = "None listed yet, so an agent asks you before each start.";
/// Lists the typed repository.
pub const FLEET_REPO_ADD: &str = "Add";
/// Takes one off the list.
pub const FLEET_REPO_REMOVE: &str = "Remove";
/// Before a machine's cap.
pub const FLEET_AT_ONCE: &str = "at once";
/// The limits block.
pub const FLEET_LIMITS: &str = "Limits";
/// The total cap's row.
pub const FLEET_TOTAL: &str = "Agents at once";
/// What happens over it.
pub const FLEET_TOTAL_HINT: &str = "Across every machine. Asking for more waits for your approval.";
/// The per-agent cores row.
pub const FLEET_CPUS: &str = "Cores each";
/// The per-agent memory row.
pub const FLEET_MEMORY: &str = "Memory each";
/// The per-agent time row.
pub const FLEET_MINUTES: &str = "Longest run";
/// Under the per-agent rows.
pub const FLEET_EACH_HINT: &str = "An agent only goes to a machine with this much free.";
/// The runs block.
pub const FLEET_RUNS: &str = "Recent runs";
/// When none ran.
pub const FLEET_NO_RUNS: &str = "No agent has run yet. Connect Claude to Hestia's MCP endpoint in AI agents, then ask it to use spawn_agent.";
/// Stop a run.
pub const FLEET_STOP: &str = "Stop";
/// Fewer, on a stepper.
pub const STEP_DOWN: &str = "Less";
/// More, on a stepper.
pub const STEP_UP: &str = "More";

/// A run's status, for its pill.
#[must_use]
pub fn run_status(status: RunStatus) -> &'static str {
    match status {
        RunStatus::Preparing => "Preparing",
        RunStatus::Running => "Running",
        RunStatus::Finished => "Finished",
        RunStatus::Failed => "Failed",
        RunStatus::Cancelled => "Stopped",
    }
}

/// Memory in MiB as people read it.
#[must_use]
pub fn memory_mib(mib: u32) -> String {
    format!("{:.0} GB", f64::from(mib) / 1024.0)
}

/// Minutes as people read them.
#[must_use]
pub fn minutes(minutes: u32) -> String {
    if minutes.is_multiple_of(60) { format!("{} h", minutes / 60) } else { format!("{minutes} min") }
}

/// Who agents push as.
#[must_use]
pub fn github_as(login: &str) -> String {
    format!("Agents push as {login}")
}

/// The organisations the token reaches.
#[must_use]
pub fn github_orgs(orgs: &[String]) -> String {
    if orgs.is_empty() { "Your own repositories only: no organisation granted.".to_owned() } else { format!("Organisations: {}", orgs.join(", ")) }
}

/// Where a run works.
#[must_use]
pub fn run_place(machine: &str, branch: &str) -> String {
    format!("{machine} · {branch}")
}
