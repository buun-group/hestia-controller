//! Proxmox's `/cluster/resources` answer turned into Hestia's model. Pure: no I/O, so every rule here is tested
//! against a recorded answer.

use std::collections::BTreeMap;

use hestia_core::{ActionId, ActionSpec, Health, Metric, MetricKey, Resource, ResourceId, ResourceKind, Unit};
use serde::Deserialize;

/// Proxmox's type for a hypervisor node.
const NODE: &str = "node";
/// Proxmox's type for a QEMU virtual machine.
const QEMU: &str = "qemu";
/// Proxmox's type for an LXC container.
const LXC: &str = "lxc";
/// Proxmox's type for a storage on a node.
const STORAGE: &str = "storage";
/// CPU load arrives as a fraction of the guest's or node's cores.
const PERCENT: f64 = 100.0;

/// One entry of `GET /api2/json/cluster/resources`. Proxmox leaves out whatever does not apply to the type.
#[derive(Debug, Clone, Deserialize)]
pub struct Entry {
    /// Proxmox's own id: `node/pve1`, `qemu/100`, `lxc/101`, `storage/pve1/local`.
    pub id: String,
    /// `node`, `qemu`, `lxc`, `storage`, and others Hestia skips.
    #[serde(rename = "type")]
    pub kind: String,
    /// The node it runs on, or the node's own name.
    pub node: Option<String>,
    /// A guest's name.
    pub name: Option<String>,
    /// A guest's number.
    pub vmid: Option<u64>,
    /// `online`, `offline`, `running`, `stopped`, `paused`, `available`.
    pub status: Option<String>,
    /// CPU load, as a fraction of `maxcpu`.
    pub cpu: Option<f64>,
    /// Cores.
    pub maxcpu: Option<f64>,
    /// Memory used, in bytes.
    pub mem: Option<f64>,
    /// Memory available, in bytes.
    pub maxmem: Option<f64>,
    /// Disk used, in bytes.
    pub disk: Option<f64>,
    /// Disk size, in bytes.
    pub maxdisk: Option<f64>,
    /// Seconds since start.
    pub uptime: Option<f64>,
    /// 1 for a template.
    pub template: Option<u8>,
    /// A storage's name.
    pub storage: Option<String>,
    /// A storage's kind: `dir`, `lvmthin`, `zfspool`, `nfs`, `cifs`.
    pub plugintype: Option<String>,
}

impl Entry {
    fn is_template(&self) -> bool {
        self.template == Some(1)
    }

    fn is_guest(&self) -> bool {
        self.kind == QEMU || self.kind == LXC
    }

    fn status(&self) -> &str {
        self.status.as_deref().unwrap_or_default()
    }

    fn display_name(&self) -> String {
        match (self.kind.as_str(), &self.name, &self.storage, &self.node) {
            (QEMU | LXC, Some(name), _, _) => name.clone(),
            (QEMU | LXC, None, _, _) => self.vmid.map_or_else(|| self.id.clone(), |vmid| vmid.to_string()),
            (STORAGE, _, Some(storage), _) => storage.clone(),
            (_, _, _, Some(node)) => node.clone(),
            _ => self.id.clone(),
        }
    }

    /// The node path for an action on this guest: `nodes/pve1/qemu/100`.
    #[must_use]
    pub fn guest_path(&self) -> Option<String> {
        let (Some(node), Some(vmid)) = (&self.node, self.vmid) else { return None };
        self.is_guest().then(|| format!("nodes/{node}/{}/{vmid}", self.kind))
    }
}

/// Every resource Hestia shows, nodes first so parents come before children.
#[must_use]
pub fn resources(provider: &str, entries: &[Entry]) -> Vec<Resource> {
    let mut known: Vec<&Entry> = entries.iter().filter(|entry| kind(entry).is_some()).collect();
    known.sort_by(|a, b| (a.kind != NODE, &a.id).cmp(&(b.kind != NODE, &b.id)));
    known.into_iter().filter_map(|entry| resource(provider, entry)).collect()
}

fn kind(entry: &Entry) -> Option<ResourceKind> {
    match entry.kind.as_str() {
        NODE => Some(ResourceKind::Host),
        QEMU | LXC if entry.is_template() => Some(ResourceKind::Template),
        QEMU => Some(ResourceKind::Vm),
        LXC => Some(ResourceKind::Container),
        STORAGE => Some(ResourceKind::Volume),
        _ => None,
    }
}

fn health(entry: &Entry) -> Health {
    match (entry.kind.as_str(), entry.status()) {
        (QEMU | LXC, _) if entry.is_template() => Health::Healthy,
        (_, "online" | "running" | "available") => Health::Healthy,
        (_, "offline") => Health::Down,
        (_, "stopped") => Health::Stopped,
        (_, "paused" | "suspended" | "unknown") => Health::Degraded,
        _ => Health::Unknown,
    }
}

fn resource(provider: &str, entry: &Entry) -> Option<Resource> {
    let kind = kind(entry)?;
    let parent = (entry.kind != NODE).then(|| entry.node.as_ref().map(|node| ResourceId::new(provider, &format!("{NODE}/{node}")))).flatten();
    let mut properties = BTreeMap::new();
    let mut fact = |label: &str, value: Option<String>| {
        if let Some(value) = value {
            properties.insert(label.to_owned(), value);
        }
    };
    match entry.kind.as_str() {
        NODE => fact("Cores", entry.maxcpu.map(|cores| format!("{cores}"))),
        QEMU | LXC => {
            fact("VMID", entry.vmid.map(|vmid| vmid.to_string()));
            fact("Node", entry.node.clone());
            fact("Type", Some(if entry.kind == QEMU { "QEMU virtual machine" } else { "LXC container" }.to_owned()));
            fact("vCPUs", entry.maxcpu.map(|cores| format!("{cores}")));
        }
        _ => {
            fact("Node", entry.node.clone());
            fact("Storage type", entry.plugintype.clone());
        }
    }
    Some(Resource {
        id: ResourceId::new(provider, &entry.id),
        parent,
        kind,
        name: entry.display_name(),
        health: health(entry),
        properties,
        brand: None,
        job: None,
    })
}

/// The current readings: CPU, memory and uptime for nodes and running guests, space used for storage.
#[must_use]
pub fn metrics(provider: &str, entries: &[Entry]) -> Vec<Metric> {
    let mut out = Vec::new();
    for entry in entries.iter().filter(|entry| kind(entry).is_some() && !entry.is_template()) {
        let reading = |key: &str, label: &str, value: Option<f64>, unit: Unit, max: Option<f64>| {
            value.map(|value| Metric {
                resource: ResourceId::new(provider, &entry.id),
                key: MetricKey(key.to_owned()),
                label: label.to_owned(),
                value,
                unit,
                max,
            })
        };
        if entry.kind == STORAGE {
            out.extend(reading("used", "Used", entry.disk, Unit::Bytes, entry.maxdisk));
            continue;
        }
        if health(entry) != Health::Healthy {
            continue;
        }
        out.extend(reading("cpu", "CPU", entry.cpu.map(|load| load * PERCENT), Unit::Percent, Some(PERCENT)));
        out.extend(reading("memory", "Memory", entry.mem, Unit::Bytes, entry.maxmem));
        out.extend(reading("uptime", "Uptime", entry.uptime, Unit::Seconds, None));
    }
    out
}

/// The actions a guest offers in its current state. Nodes and storage offer none yet.
#[must_use]
pub fn actions(entry: &Entry) -> Vec<ActionSpec> {
    if !entry.is_guest() || entry.is_template() {
        return Vec::new();
    }
    let noun = if entry.kind == QEMU { "VM" } else { "container" };
    let spec = |id: &str, label: &str, description: String, destructive: bool| ActionSpec {
        id: ActionId(id.to_owned()),
        label: label.to_owned(),
        description,
        destructive,
    };
    match entry.status() {
        "running" => vec![
            spec("shutdown", "Shut down", format!("Asks the {noun}'s operating system to shut down cleanly."), true),
            spec("reboot", "Reboot", format!("Shuts the {noun} down cleanly and starts it again."), true),
            spec("stop", "Force stop", format!("Cuts the {noun}'s power at once. Unsaved work in it is lost."), true),
        ],
        "stopped" => vec![spec("start", "Start", format!("Starts the {noun}."), false)],
        "paused" | "suspended" if entry.kind == QEMU => vec![spec("resume", "Resume", format!("Resumes the paused {noun}."), false)],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECORDED: &str = r#"{"data":[
        {"id":"qemu/100","type":"qemu","node":"pve1","name":"web-01","vmid":100,"status":"running","cpu":0.12,"maxcpu":4,"mem":2147483648,"maxmem":4294967296,"uptime":3600,"template":0},
        {"id":"lxc/101","type":"lxc","node":"pve1","name":"dns","vmid":101,"status":"stopped","maxcpu":1,"mem":0,"maxmem":536870912,"template":0},
        {"id":"qemu/9000","type":"qemu","node":"pve1","name":"ubuntu-golden","vmid":9000,"status":"stopped","template":1},
        {"id":"storage/pve1/local","type":"storage","node":"pve1","storage":"local","status":"available","disk":10,"maxdisk":100,"plugintype":"dir"},
        {"id":"node/pve1","type":"node","node":"pve1","status":"online","cpu":0.05,"maxcpu":16,"mem":1,"maxmem":2,"uptime":99},
        {"id":"sdn/pve1/localnetwork","type":"sdn","node":"pve1","status":"ok"}
    ]}"#;

    #[derive(Deserialize)]
    struct Answer {
        data: Vec<Entry>,
    }

    fn entries() -> Result<Vec<Entry>, serde_json::Error> {
        Ok(serde_json::from_str::<Answer>(RECORDED)?.data)
    }

    #[test]
    fn nodes_come_first_and_unknown_types_are_skipped() -> Result<(), serde_json::Error> {
        let resources = resources("pve", &entries()?);
        assert_eq!(resources.len(), 5);
        assert_eq!(resources.first().map(|resource| resource.kind), Some(ResourceKind::Host));
        assert!(resources.iter().skip(1).all(|resource| resource.parent == Some(ResourceId::new("pve", "node/pve1"))));
        Ok(())
    }

    #[test]
    fn kinds_and_health_follow_the_status() -> Result<(), serde_json::Error> {
        let resources = resources("pve", &entries()?);
        let find = |id: &str| resources.iter().find(|resource| resource.id == ResourceId::new("pve", id)).map(|resource| (resource.kind, resource.health));
        assert_eq!(find("qemu/100"), Some((ResourceKind::Vm, Health::Healthy)));
        assert_eq!(find("lxc/101"), Some((ResourceKind::Container, Health::Stopped)));
        assert_eq!(find("qemu/9000"), Some((ResourceKind::Template, Health::Healthy)));
        assert_eq!(find("storage/pve1/local"), Some((ResourceKind::Volume, Health::Healthy)));
        Ok(())
    }

    #[test]
    fn a_running_guest_reports_cpu_as_a_percentage_and_a_stopped_one_reports_nothing() -> Result<(), serde_json::Error> {
        let metrics = metrics("pve", &entries()?);
        let cpu = metrics.iter().find(|metric| metric.resource == ResourceId::new("pve", "qemu/100") && metric.key.0 == "cpu").map(|metric| metric.value);
        assert!(cpu.is_some_and(|value| (value - 12.0).abs() < 1e-9));
        assert!(!metrics.iter().any(|metric| metric.resource == ResourceId::new("pve", "lxc/101")));
        Ok(())
    }

    #[test]
    fn a_running_guest_offers_destructive_actions_and_a_stopped_one_offers_start() -> Result<(), serde_json::Error> {
        let entries = entries()?;
        let running = entries.iter().find(|entry| entry.id == "qemu/100").map(actions).unwrap_or_default();
        assert!(!running.is_empty() && running.iter().all(|action| action.destructive));
        let stopped = entries.iter().find(|entry| entry.id == "lxc/101").map(actions).unwrap_or_default();
        assert_eq!(stopped.iter().map(|action| action.id.0.as_str()).collect::<Vec<_>>(), ["start"]);
        assert_eq!(entries.iter().find(|entry| entry.id == "lxc/101").and_then(Entry::guest_path).as_deref(), Some("nodes/pve1/lxc/101"));
        Ok(())
    }
}
