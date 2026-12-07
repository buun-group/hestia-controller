//! A reporter machine's link through the gateway, on its page, and the SSH login that goes through it.

/// The link card's title.
pub const LINK_TITLE: &str = "Terminal through the gateway";
/// What a link is, under the title.
pub const LINK_LEAD: &str = "Open terminals on this machine with no port open. The link only reaches this machine's own SSH server, only for this daemon, and the login still needs its SSH key.";
/// The link's state: on and open.
pub const LINK_ONLINE: &str = "Linked, online";
/// The link's state: on, but the machine's reporter is not holding it open now.
pub const LINK_OFFLINE: &str = "Linked, offline";
/// The link's state: off.
pub const LINK_OFF: &str = "Not linked";
/// Makes a link code.
pub const MAKE_LINK_CODE: &str = "Make link code";
/// While the daemon makes a link code.
pub const LINKING: &str = "Making code";
/// Above the command that links the machine.
pub const LINK_CODE_READY: &str = "Run this on the machine within 10 minutes, as the user the reporter runs as:";
/// Where the command runs.
pub const LINK_SHELL: &str = "On the machine";
/// Turns the link off.
pub const UNLINK: &str = "Unlink";
/// Asks for the second press of Unlink.
pub const UNLINK_CONFIRM: &str = "Press again to unlink";
/// Sets up an SSH login that goes through the link.
pub const SET_UP_LINKED_SSH: &str = "Set up terminal login";
/// In the SSH form, in place of the address and port, when the login goes through the link.
pub const THROUGH_LINK: &str = "Through this machine's link, to its own SSH server.";
/// Advice under a link that is on.
pub const LINK_KEY_ONLY: &str = "Set this machine's SSH server to accept keys only, so the link never takes a password guess.";

/// The command that links a machine with `code`.
#[must_use]
pub fn link_command(code: &str) -> String {
    format!("hestia-reporter link --code {code}")
}
