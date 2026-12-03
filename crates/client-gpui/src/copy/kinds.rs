//! The words for each kind of thing the client names: providers, resources, health, agents, approvals, themes. Part
//! of `copy.rs`, split out to keep each file short.

use hestia_core::{Health, ProviderKind, ResourceKind};
use hestia_proto::{StepKind, StepOutcome};

use crate::theme::ThemePreference;

/// The name and button for a kind of agent.
#[must_use]
pub fn agent_kind(kind: crate::agents::Kind) -> &'static str {
    match kind {
        crate::agents::Kind::ClaudeCode => "Claude Code",
        crate::agents::Kind::ClaudeDesktop => "Claude Desktop",
        crate::agents::Kind::Other => "Other MCP client",
    }
}

/// Where a kind of agent's setup goes.
#[must_use]
pub fn agent_kind_hint(kind: crate::agents::Kind) -> &'static str {
    match kind {
        crate::agents::Kind::ClaudeCode => "Paste the command into a terminal.",
        crate::agents::Kind::ClaudeDesktop => "Paste into claude_desktop_config.json, then restart Claude Desktop. Needs Node.js.",
        crate::agents::Kind::Other => "Add this server to your client's MCP settings.",
    }
}

/// The words for where an approval stands.
#[must_use]
pub fn approval_status(status: hestia_proto::ApprovalStatus, ok: Option<bool>) -> &'static str {
    match (status, ok) {
        (hestia_proto::ApprovalStatus::Pending, _) => "Waiting",
        (hestia_proto::ApprovalStatus::Approved, Some(false)) => "Approved, failed",
        (hestia_proto::ApprovalStatus::Approved, _) => "Approved",
        (hestia_proto::ApprovalStatus::Denied, _) => "Denied",
        (hestia_proto::ApprovalStatus::Expired, _) => "Lapsed",
    }
}

/// The words for a provider family, as a sidebar group.
#[must_use]
pub fn provider_kind(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::Network => "Network",
        ProviderKind::Storage => "Storage",
        ProviderKind::Compute => "Compute",
        ProviderKind::Provisioning => "Provisioning",
        ProviderKind::Services => "Services",
    }
}

/// The words for a health state.
#[must_use]
pub fn health(health: Health) -> &'static str {
    match health {
        Health::Healthy => "Healthy",
        Health::Degraded => "Degraded",
        Health::Down => "Down",
        Health::Stopped => "Stopped",
        Health::Unknown => "Unknown",
    }
}

/// The words for a resource kind.
#[must_use]
pub fn resource_kind(kind: ResourceKind) -> &'static str {
    match kind {
        ResourceKind::Gateway => "Gateway",
        ResourceKind::Switch => "Switch",
        ResourceKind::AccessPoint => "Access point",
        ResourceKind::Port => "Port",
        ResourceKind::Network => "Network",
        ResourceKind::Client => "Client",
        ResourceKind::Nas => "NAS",
        ResourceKind::Volume => "Volume",
        ResourceKind::Disk => "Disk",
        ResourceKind::Share => "Share",
        ResourceKind::Container => "Container",
        ResourceKind::Host => "Host",
        ResourceKind::Vm => "Virtual machine",
        ResourceKind::Template => "Template",
        ResourceKind::Cluster => "Cluster",
        ResourceKind::Namespace => "Namespace",
        ResourceKind::Workload => "Workload",
        ResourceKind::Pod => "Pod",
        ResourceKind::Pool => "Runner pool",
        ResourceKind::Runner => "Runner",
    }
}

/// The words for a theme preference.
#[must_use]
pub fn theme_preference(preference: ThemePreference) -> &'static str {
    match preference {
        ThemePreference::System => "System",
        ThemePreference::Light => "Light",
        ThemePreference::Dark => "Dark",
    }
}

/// What a manifest step does.
#[must_use]
pub fn step_kind(kind: StepKind) -> &'static str {
    match kind {
        StepKind::Connection => "Connect",
        StepKind::Deploy => "Deploy",
        StepKind::Action => "Run",
    }
}

/// What came of a manifest step.
#[must_use]
pub fn step_outcome(outcome: StepOutcome) -> &'static str {
    match outcome {
        StepOutcome::Planned => "Planned",
        StepOutcome::Done => "Done",
        StepOutcome::Skipped => "Skipped",
        StepOutcome::Failed => "Failed",
        StepOutcome::NeedsConfirmation => "Needs confirming",
        StepOutcome::AwaitingApproval => "Awaiting approval",
    }
}
