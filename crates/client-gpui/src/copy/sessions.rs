//! The words for sessions: the page that starts interactive Claude sessions on lent machines, lists them, and keeps
//! each repository's environment.

/// The page's name, in the sidebar and as its title.
pub const SESSIONS: &str = "Sessions";
/// Under the title.
pub const SESSIONS_LEAD: &str = "Claude Code in a fresh sandbox on one of your machines. Watch it work, talk to it, leave and come back. It works on its own branch and pushes it when you type /exit.";
/// The new session card.
pub const SESSION_NEW: &str = "New session";
/// The repository field.
pub const SESSION_REPO: &str = "Repository";
/// Its placeholder.
pub const SESSION_REPO_PLACEHOLDER: &str = "https://github.com/you/app";
/// The branch field.
pub const SESSION_BASE: &str = "Start from branch";
/// Its placeholder.
pub const SESSION_BASE_PLACEHOLDER: &str = "main (optional)";
/// The first message field.
pub const SESSION_TASK: &str = "First message";
/// Its placeholder.
pub const SESSION_TASK_PLACEHOLDER: &str = "What should Claude do? (optional)";
/// The machine picker.
pub const SESSION_MACHINE: &str = "Machine";
/// The machine picker's first choice.
pub const SESSION_IDLEST: &str = "Idlest";
/// Start one.
pub const SESSION_START: &str = "Start session";
/// While it starts.
pub const SESSION_STARTING: &str = "Starting";
/// When the repository is empty.
pub const SESSION_REPO_NEEDED: &str = "Give the repository's https address.";
/// When agents are not set up.
pub const SESSION_SET_UP: &str = "Add your Claude token and GitHub, and lend a machine, in Settings, Compute agents.";
/// Open settings from there.
pub const SESSION_OPEN_SETTINGS: &str = "Open settings";
/// The sessions card.
pub const SESSION_LIST: &str = "Your sessions";
/// When none.
pub const SESSION_NONE: &str = "No session yet. The first one on a machine builds its sandbox image, which takes a few minutes.";
/// The agents card.
pub const SESSION_AGENTS: &str = "Agents working alone";
/// Under it.
pub const SESSION_AGENTS_HINT: &str = "Started by your Claude over MCP. They report back to it when done.";
/// Open a running session.
pub const SESSION_OPEN: &str = "Open";
/// Stop one.
pub const SESSION_STOP: &str = "Stop";
/// The environments block in settings.
pub const ENVIRONMENTS: &str = "Environments";
/// What they are.
pub const ENVIRONMENTS_HINT: &str =
    "What a sandbox gets for one repository: a setup command run after the clone, and variables. A repository's own .hestia/setup.sh runs too.";
/// The repository field's placeholder.
pub const ENVIRONMENT_REPO_PLACEHOLDER: &str = "https://github.com/you/app";
/// The setup field's placeholder.
pub const ENVIRONMENT_SETUP_PLACEHOLDER: &str = "Setup command, like pnpm install";
/// The variables field's placeholder.
pub const ENVIRONMENT_VARS_PLACEHOLDER: &str = "Variables: KEY=VALUE KEY2=VALUE2 (blank keeps the saved ones)";
/// The graphics switch.
pub const ENVIRONMENT_GRAPHICS: &str = "Graphics tools";
/// What it adds.
pub const ENVIRONMENT_GRAPHICS_HINT: &str = "Chromium and Blender in the sandbox, with the machine's graphics card when it has one. For headless browser work and rendering. The first start on a machine takes longer.";
/// Keep one.
pub const ENVIRONMENT_SAVE: &str = "Save environment";
/// Remove one.
pub const ENVIRONMENT_REMOVE: &str = "Remove";
/// When none.
pub const ENVIRONMENTS_NONE: &str = "None yet. Sandboxes clone and go.";

/// A session's name: its first message's first line, else the repository's name.
#[must_use]
pub fn session_label(task: &str, repo: &str) -> String {
    let first = task.lines().next().unwrap_or_default().trim();
    if first.is_empty() {
        let name = repo.trim_end_matches('/').trim_end_matches(".git").rsplit('/').next().unwrap_or(repo);
        format!("Session on {name}")
    } else {
        first.to_owned()
    }
}

/// An environment's line: its setup, its variables' names, and its graphics tools when it has them.
#[must_use]
pub fn environment_line(setup: &str, keys: &[String], graphics: bool) -> String {
    let mut parts = vec![if setup.is_empty() { "No setup command".to_owned() } else { setup.to_owned() }];
    if !keys.is_empty() {
        parts.push(keys.join(", "));
    }
    if graphics {
        parts.push(ENVIRONMENT_GRAPHICS.to_owned());
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_environment_line_names_its_graphics_tools_only_when_it_has_them() {
        let keys = ["API_URL".to_owned()];
        assert_eq!(environment_line("pnpm install", &keys, true), "pnpm install · API_URL · Graphics tools");
        assert_eq!(environment_line("pnpm install", &keys, false), "pnpm install · API_URL");
        assert_eq!(environment_line("", &[], true), "No setup command · Graphics tools");
        assert_eq!(environment_line("", &[], false), "No setup command");
    }
}
