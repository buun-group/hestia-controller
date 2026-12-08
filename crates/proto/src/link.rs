//! Links: a machine's SSH server reached through the gateway by way of its reporter, for a machine Hestia cannot reach
//! directly. The owner makes a one-time link code in the app (with the reveal code) and runs `hestia-reporter link`
//! with it on the machine itself; the reporter and the daemon then pin each other's Noise key. Only the daemon opens
//! a stream on a link, only to the machine's own SSH server, and SSH runs end to end inside it.

use serde::{Deserialize, Serialize};

/// The answer to `POST /v1/connections/{id}/link`: the code to run on the machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkCode {
    /// The code, such as `K7QF-3MZD-9WXR`.
    pub code: String,
    /// When it stops working, in Unix milliseconds.
    pub expires_at: u64,
}

/// The answer to `GET /v1/connections/{id}/link`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LinkStatus {
    /// True when the machine is linked.
    pub linked: bool,
    /// True when its reporter holds the link open now, so a terminal can open.
    pub online: bool,
    /// When it was linked, in Unix milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked_at: Option<u64>,
}
