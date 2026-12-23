//! The one trait every adapter implements. The daemon holds a list of them and never knows which hardware is behind
//! one.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::{Action, ActionResult, ActionSpec, Effect, Inventory, Metric, ProviderError, Resource, ResourceId, Result};

/// A configured provider's id, from its table name in `config.toml` (`[providers.unifi]` is `unifi`).
pub type ProviderId = String;

/// The family a provider belongs to. The UI groups the sidebar by it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    /// Gateways, switches, access points, networks.
    Network,
    /// NAS appliances, volumes, disks, shares.
    Storage,
    /// Hypervisors and their VMs.
    Compute,
    /// Image builds and VM deploys.
    Provisioning,
    /// The business services that run on the lab: Kubernetes clusters, CI runners.
    Services,
}

/// What a provider says about itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderInfo {
    /// Its id, the prefix of every resource id it owns.
    pub id: ProviderId,
    /// Its family.
    pub kind: ProviderKind,
    /// The words to show for it, such as `UniFi Dream Machine`.
    pub label: String,
    /// The adapter behind it, such as `unifi` or `mock`.
    pub adapter: String,
    /// The product it talks to, for its logo: `proxmox`, `kubernetes`, `github`. None for a generic adapter. A daemon
    /// older than this field sends none.
    #[serde(default)]
    pub brand: Option<String>,
}

/// An adapter for one device or service.
#[async_trait]
pub trait Provider: Send + Sync {
    /// What this provider is.
    fn info(&self) -> ProviderInfo;

    /// How long one inventory, or one round of readings, may take before the daemon gives up, when this device needs
    /// longer than the daemon's usual limit: a Windows machine, whose PowerShell starts slowly and whose Docker answers
    /// late. `None`, the default, keeps the daemon's limit.
    fn patience(&self) -> Option<std::time::Duration> {
        None
    }

    /// The top-level resources, found cheaply: enough to show the device before a full inventory.
    async fn discover(&self) -> Result<Vec<Resource>>;

    /// Every resource, parents before children.
    async fn inventory(&self) -> Result<Inventory>;

    /// The current readings for every resource.
    async fn metrics(&self) -> Result<Vec<Metric>>;

    /// The actions one resource offers now (a running VM offers power off, a stopped one power on).
    async fn actions(&self, resource: &ResourceId) -> Result<Vec<ActionSpec>>;

    /// Runs an action. The daemon has already checked confirmation and written the audit entry.
    async fn execute(&self, action: Action) -> Result<ActionResult>;

    /// Creates or updates one object from a manifest, such as a Kubernetes deployment, so it matches `object`. Running
    /// it twice changes nothing the second time. An adapter that cannot create things keeps this default, which refuses.
    async fn apply(&self, object: &serde_json::Value) -> Result<ActionResult> {
        let _ = object;
        Err(ProviderError::Unsupported { provider: self.info().id, what: "creating things from a manifest".to_owned() })
    }

    /// What [`Provider::apply`] would do with exactly this `object`, for the owner to read before approving it. Pure: it
    /// asks the device nothing. An adapter that cannot read the object says so and never leaves it out, as this
    /// default does.
    fn review(&self, object: &serde_json::Value) -> Vec<Effect> {
        let _ = object;
        vec![Effect::risk("Unknown", "Hestia cannot read what this does. Read its full content before approving it.")]
    }

    /// The sandboxes this provider can start, such as containers on a Linux machine with Docker; none for a provider
    /// that cannot start any, which is the default.
    fn sandboxes(&self) -> Option<&dyn crate::Sandboxes> {
        None
    }
}
