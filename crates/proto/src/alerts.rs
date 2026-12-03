//! Alerts: what the daemon noticed after a poll, such as a device that stopped answering, a resource that went down
//! or a disk nearly full. One opens when the problem starts and resolves itself when it ends; the owner can mark one
//! seen, which quiets the window's count until it gets worse.

use hestia_core::ResourceId;
use serde::{Deserialize, Serialize};

/// How bad an alert is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Worth a look.
    Warning,
    /// Needs the owner now.
    Critical,
}

/// One alert, open or resolved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Alert {
    /// Its id, rising.
    pub id: i64,
    /// What it is about, stable while it stays open, such as `health:proxmox:vm/101` or `provider:unifi`.
    pub subject: String,
    /// The resource it is about, when it is one.
    pub resource: Option<ResourceId>,
    /// How bad it is now.
    pub severity: Severity,
    /// One line, such as `k3s-01 is down`.
    pub title: String,
    /// More, such as the provider's error or the reading.
    pub detail: String,
    /// When it opened, in Unix milliseconds.
    pub opened_at: u64,
    /// When it resolved, in Unix milliseconds; None while open.
    pub resolved_at: Option<u64>,
    /// True once the owner marked it seen.
    pub acknowledged: bool,
}

/// The answer to [`crate::routes::ALERTS`]: open alerts first, then the latest resolved.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AlertsResponse {
    /// The alerts.
    pub alerts: Vec<Alert>,
}

/// The body of [`crate::routes::ALERTS_ACK`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AckRequest {
    /// The alert to mark seen; None marks every open alert seen.
    pub id: Option<i64>,
}
