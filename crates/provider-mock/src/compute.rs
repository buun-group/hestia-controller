//! The simulated Proxmox host: a high-memory server running the lab's VMs, with an Ubuntu golden template. VMs can be
//! started, shut down and rebooted.

use hestia_core::{ActionSpec, Health, Metric, Resource, ResourceKind, Unit};

use crate::sim::{GIB, Node, action, metric, wave};
use crate::state::LabState;

const HOST: &str = "host/pve-01";
const VM_PREFIX: &str = "vm/";
const HOST_MEMORY: f64 = 256.0 * GIB;

/// VMs: own id, name, vCPUs, memory in GiB, static IP on the Servers VLAN.
const VMS: [(&str, &str, &str, f64, &str); 4] = [
    ("vm/101", "k3s-01", "4", 16.0, "192.168.30.21"),
    ("vm/102", "k3s-02", "4", 16.0, "192.168.30.22"),
    ("vm/103", "docker-01", "8", 32.0, "192.168.30.30"),
    ("vm/104", "win11-lab", "4", 8.0, "192.168.30.40"),
];

/// Every compute resource, parents first.
pub fn resources(provider: &str, state: &LabState) -> Vec<Resource> {
    let mut out = vec![Node::new(provider, HOST, None, ResourceKind::Host, "pve-01", Health::Healthy).with(&[
        ("Hypervisor", "Proxmox VE 9.1"),
        ("CPU", "AMD EPYC 7302P, 16 cores"),
        ("Memory", "256 GB"),
        ("IP address", "192.168.1.20"),
    ])];
    for (local, name, cpus, memory, ip) in VMS {
        let health = if state.stopped_vms.contains(local) { Health::Stopped } else { Health::Healthy };
        let memory = format!("{memory} GB");
        out.push(Node::new(provider, local, Some(HOST), ResourceKind::Vm, name, health).with(&[
            ("vCPUs", cpus),
            ("Memory", &memory),
            ("IP address", ip),
            ("VLAN", "30"),
        ]));
    }
    out.push(
        Node::new(provider, "template/9000", Some(HOST), ResourceKind::Template, "ubuntu-24.04-golden", Health::Healthy)
            .with(&[("Built by", "Packer"), ("OS", "Ubuntu 24.04 LTS")]),
    );
    out
}

/// The current readings.
pub fn metrics(provider: &str, state: &LabState, now: f64) -> Vec<Metric> {
    let mut used_memory = 6.0 * GIB;
    let mut out = Vec::new();
    for (index, (local, _, _, memory, _)) in VMS.iter().enumerate() {
        let running = !state.stopped_vms.contains(*local);
        let seed = f64::from(u8::try_from(index).unwrap_or_default());
        let cpu = if running { wave(now, 22.0, 15.0, seed) } else { 0.0 };
        let memory_used = if running { memory * GIB * wave(now, 0.62, 0.08, seed + 0.5) } else { 0.0 };
        used_memory += memory_used;
        out.push(metric(provider, local, "cpu", "CPU", cpu, Unit::Percent, Some(100.0)));
        out.push(metric(provider, local, "memory", "Memory", memory_used, Unit::Bytes, Some(memory * GIB)));
    }
    out.insert(0, metric(provider, HOST, "memory", "Memory", used_memory, Unit::Bytes, Some(HOST_MEMORY)));
    out.insert(0, metric(provider, HOST, "cpu", "CPU", wave(now, 14.0, 6.0, 0.2), Unit::Percent, Some(100.0)));
    out
}

/// What a compute resource offers now.
pub fn actions(local: &str, state: &LabState) -> Vec<ActionSpec> {
    if !local.starts_with(VM_PREFIX) {
        return Vec::new();
    }
    if state.stopped_vms.contains(local) {
        return vec![action("start", "Start", "Powers the VM on.", false)];
    }
    vec![
        action("reboot", "Reboot", "Restarts the VM's guest. Its services are down until it is back.", true),
        action("shutdown", "Shut down", "Shuts the VM's guest down cleanly and powers it off.", true),
    ]
}

/// Runs a compute action, answering what happened.
pub fn execute(local: &str, action: &str, state: &mut LabState) -> String {
    let name = VMS.iter().find(|(id, ..)| *id == local).map_or(local, |(_, name, ..)| name);
    match action {
        "start" => {
            state.stopped_vms.remove(local);
            format!("{name} is starting.")
        }
        "shutdown" => {
            state.stopped_vms.insert(local.to_owned());
            format!("{name} shut down.")
        }
        _ => format!("{name} is rebooting."),
    }
}
