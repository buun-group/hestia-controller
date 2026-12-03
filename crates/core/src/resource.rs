//! Resources: the things a provider manages, in one tree. A gateway holds its networks, a NAS its volumes and
//! containers, a hypervisor host its VMs.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::job::Job;

/// A resource's id, unique across every provider: the provider id, then the adapter's own id
/// (`unifi:device/aa:bb:cc`). Built with [`ResourceId::new`] so the provider prefix is never forgotten.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ResourceId(String);

impl ResourceId {
    /// The separator between the provider id and the adapter's own id.
    pub const SEPARATOR: char = ':';

    /// Joins a provider id and the adapter's own id for one of its resources.
    #[must_use]
    pub fn new(provider: &str, local: &str) -> Self {
        Self(format!("{provider}{}{local}", Self::SEPARATOR))
    }

    /// The id of the provider that owns this resource: everything before the first separator.
    #[must_use]
    pub fn provider(&self) -> &str {
        self.0.split(Self::SEPARATOR).next().unwrap_or_default()
    }

    /// The id as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ResourceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// What a resource is. The UI picks an icon and a group by it, never by the provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceKind {
    /// A router or firewall, such as a UniFi Dream Machine.
    Gateway,
    /// A network switch.
    Switch,
    /// A Wi-Fi access point.
    AccessPoint,
    /// A switch or gateway port.
    Port,
    /// A network or VLAN.
    Network,
    /// A device seen on the network.
    Client,
    /// A storage appliance, such as a Synology NAS.
    Nas,
    /// A storage volume or pool.
    Volume,
    /// A physical disk.
    Disk,
    /// A network share.
    Share,
    /// A container.
    Container,
    /// A hypervisor host.
    Host,
    /// A virtual machine.
    Vm,
    /// A VM template or golden image.
    Template,
    /// A Kubernetes cluster.
    Cluster,
    /// A Kubernetes namespace.
    Namespace,
    /// A Kubernetes workload: a deployment, stateful set or daemon set.
    Workload,
    /// A Kubernetes pod.
    Pod,
    /// A group of CI runners, such as a GitHub organisation's.
    Pool,
    /// A CI runner, such as a GitHub Actions self-hosted runner.
    Runner,
}

/// How a resource is doing, as its provider last saw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Health {
    /// Working as expected.
    Healthy,
    /// Working, with a problem worth a look.
    Degraded,
    /// Not working or not reachable.
    Down,
    /// Stopped on purpose, such as a powered-off VM.
    Stopped,
    /// Not known yet.
    #[default]
    Unknown,
}

/// One resource: what it is, where it sits in the tree, and its facts as label and value pairs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Resource {
    /// Its id, unique across providers.
    pub id: ResourceId,
    /// The resource it belongs to, or none at the top of the tree.
    pub parent: Option<ResourceId>,
    /// What it is.
    pub kind: ResourceKind,
    /// The name people know it by.
    pub name: String,
    /// How it is doing.
    pub health: Health,
    /// Facts to show, such as model, firmware, IP address. Ordered, so the UI is stable between polls.
    pub properties: BTreeMap<String, String>,
    /// The product it is, as a Simple Icons slug (`docker`, `ubuntu`), so the UI can draw its logo; none for the
    /// plain glyph of its kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brand: Option<String>,
    /// The work it is doing now, such as a CI job; none when idle or when it does no jobs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<Job>,
}

/// Everything one provider manages, at one moment.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Inventory {
    /// Every resource, parents before children.
    pub resources: Vec<Resource>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_id_keeps_its_provider() {
        let id = ResourceId::new("unifi", "device/aa:bb");
        assert_eq!(id.provider(), "unifi");
        assert_eq!(id.as_str(), "unifi:device/aa:bb");
    }

    #[test]
    fn kinds_serialise_in_snake_case() -> Result<(), serde_json::Error> {
        assert_eq!(serde_json::to_string(&ResourceKind::AccessPoint)?, "\"access_point\"");
        Ok(())
    }
}
