//! Manifests: a YAML file that sets up many things at once (connections, deployments, actions), from the app or from
//! an AI agent. The daemon always plans a manifest before it applies it, and answers step by step what it did.

use hestia_core::Effect;
use serde::{Deserialize, Serialize};

/// The body of `POST /v1/import`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportRequest {
    /// The manifest, as YAML.
    pub yaml: String,
    /// False to plan only: check every step and answer what would happen, changing nothing.
    #[serde(default)]
    pub apply: bool,
    /// True once the owner has confirmed the steps that change things or are destructive. The client sends it only
    /// after its confirmation dialog.
    #[serde(default)]
    pub confirmed: bool,
    /// The owner's reveal code, when the daemon asks for it with `423 Locked`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

/// What one step does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    /// Adds a connection.
    Connection,
    /// Creates or updates an object on a connection, such as a Kubernetes deployment.
    Deploy,
    /// Runs an action on a resource.
    Action,
}

/// What came of one step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepOutcome {
    /// Planned: it will run when the manifest is applied.
    Planned,
    /// It ran.
    Done,
    /// Nothing to do, such as a connection that is already there.
    Skipped,
    /// It could not run; the message says why.
    Failed,
    /// It waits for the owner to confirm it.
    NeedsConfirmation,
    /// An agent asked for it; it waits for the owner to approve it in the app.
    AwaitingApproval,
}

/// One step of a manifest and what came of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportStep {
    /// What it does.
    pub kind: StepKind,
    /// What it is about, for people: `Proxmox VE`, `Deployment shop/web`, `pve:qemu/101 start`.
    pub target: String,
    /// True when it changes or removes something running, so the owner confirms it first.
    pub destructive: bool,
    /// What came of it.
    pub outcome: StepOutcome,
    /// What happened, or why not.
    pub message: String,
    /// What a deploy would really do, read by the daemon from the object itself. Empty for other steps, and from a
    /// daemon older than this field.
    #[serde(default)]
    pub effects: Vec<Effect>,
}

/// The answer to `POST /v1/import`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportReport {
    /// True when the manifest was applied, false for a plan.
    pub applied: bool,
    /// Every step, in the order the manifest gives them.
    pub steps: Vec<ImportStep>,
}

impl ImportReport {
    /// True when any step failed.
    #[must_use]
    pub fn failed(&self) -> bool {
        self.steps.iter().any(|step| step.outcome == StepOutcome::Failed)
    }

    /// True when any step waits for the owner to confirm it.
    #[must_use]
    pub fn needs_confirmation(&self) -> bool {
        self.steps.iter().any(|step| step.destructive && matches!(step.outcome, StepOutcome::Planned | StepOutcome::NeedsConfirmation))
    }
}
