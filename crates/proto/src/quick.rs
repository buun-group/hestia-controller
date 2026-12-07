//! What the terminal adds around the shell: the terminal lock, which asks for the owner's reveal code before any
//! terminal opens, and quick commands, saved lines the terminal's menu types into the shell in one click.

use serde::{Deserialize, Serialize};

/// The header a terminal open carries the reveal code in, while the terminal lock is on.
pub const TERMINAL_CODE: &str = "x-hestia-code";
/// The longest quick command's name.
pub const QUICK_LABEL_MAX: usize = 40;
/// The longest quick command.
pub const QUICK_COMMAND_MAX: usize = 4096;

/// The answer to `GET /v1/terminal/lock`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalLock {
    /// True while every terminal asks for the reveal code before it opens.
    pub locked: bool,
}

/// `PUT /v1/terminal/lock`: turns the lock on or off, with the reveal code either way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalLockRequest {
    /// On or off.
    pub locked: bool,
    /// The reveal code.
    pub code: String,
}

/// A saved quick command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickCommand {
    /// Its id.
    pub id: String,
    /// The words the menu shows, such as `Pods`.
    pub label: String,
    /// The line it types, such as `kubectl get pods -A`.
    pub command: String,
    /// The icon the owner chose (`icon:<glyph>` or `logo:<brand>`); none for the terminal glyph.
    pub icon: Option<String>,
    /// When it was saved, in Unix milliseconds.
    pub created_at: u64,
}

/// `POST /v1/quick`: a quick command to keep. It holds no secret: it is shown as typed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickRequest {
    /// The words the menu shows.
    pub label: String,
    /// The line it types.
    pub command: String,
    /// The icon, as [`QuickCommand::icon`].
    pub icon: Option<String>,
}

/// The answer to `GET /v1/quick`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickResponse {
    /// Every quick command, oldest first.
    pub commands: Vec<QuickCommand>,
}
