//! Actions: what can be done to a resource. A provider lists them per resource; the UI shows them as buttons and asks
//! for confirmation before any that is destructive.

use serde::{Deserialize, Serialize};

use crate::ResourceId;

/// An action's id within its provider, such as `power_on` or `restart_port`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ActionId(pub String);

/// An action a resource offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionSpec {
    /// Its id, passed back in [`Action`].
    pub id: ActionId,
    /// The words on its button, such as `Reboot`.
    pub label: String,
    /// What it does, in a sentence, for the confirmation.
    pub description: String,
    /// True when it interrupts service or loses data (reboot, power off, delete, disable a port). The UI asks first
    /// and the daemon refuses it without the confirmation.
    pub destructive: bool,
}

/// A request to run an action on a resource.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Action {
    /// The resource to act on.
    pub resource: ResourceId,
    /// The action to run.
    pub action: ActionId,
}

/// What came of an action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionResult {
    /// True when the provider accepted and did it.
    pub ok: bool,
    /// What happened, in a sentence, for the audit log and the UI.
    pub message: String,
}
