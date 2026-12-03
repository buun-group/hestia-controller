//! The simulated Synology NAS: one SHR volume over four disks, a few shares, and Container Manager running the lab's
//! containers. Containers can be started, stopped and restarted.

use hestia_core::{ActionSpec, Health, Metric, Resource, ResourceKind, Unit};

use crate::sim::{GIB, MBIT, Node, TIB, action, metric, wave};
use crate::state::LabState;

const NAS: &str = "nas/nas-01";
const VOLUME: &str = "volume/1";
const CONTAINER_PREFIX: &str = "container/";
const VOLUME_SIZE: f64 = 21.8 * TIB;

/// Disks: own id, bay name, model.
const DISKS: [(&str, &str, &str); 4] = [
    ("disk/1", "Drive 1", "WD Red Plus 8 TB"),
    ("disk/2", "Drive 2", "WD Red Plus 8 TB"),
    ("disk/3", "Drive 3", "WD Red Plus 8 TB"),
    ("disk/4", "Drive 4", "WD Red Plus 8 TB"),
];

/// Shares: own id, name, protocol.
const SHARES: [(&str, &str, &str); 3] =
    [("share/media", "media", "SMB"), ("share/backups", "backups", "SMB"), ("share/vm-store", "vm-store", "NFS on VLAN 60")];

/// Containers: name, image.
const CONTAINERS: [(&str, &str); 3] = [("controllerd", "ghcr.io/buun-group/hestia-controllerd"), ("jellyfin", "jellyfin/jellyfin"), ("caddy", "caddy:2")];

/// Every storage resource, parents first.
pub fn resources(provider: &str, state: &LabState) -> Vec<Resource> {
    let mut out = vec![
        Node::new(provider, NAS, None, ResourceKind::Nas, "nas-01", Health::Healthy).with(&[
            ("Model", "DS920+"),
            ("DSM", "7.2.2-72806"),
            ("IP address", "192.168.30.10"),
            ("Storage IP", "192.168.60.10"),
            ("Memory", "20 GB"),
        ]),
        Node::new(provider, VOLUME, Some(NAS), ResourceKind::Volume, "Volume 1", Health::Healthy).with(&[
            ("RAID", "SHR-1"),
            ("File system", "Btrfs"),
            ("Drives", "4"),
        ]),
    ];
    for (local, name, model) in DISKS {
        out.push(Node::new(provider, local, Some(VOLUME), ResourceKind::Disk, name, Health::Healthy).with(&[("Model", model), ("SMART", "Normal")]));
    }
    for (local, name, protocol) in SHARES {
        out.push(Node::new(provider, local, Some(VOLUME), ResourceKind::Share, name, Health::Healthy).with(&[("Protocol", protocol)]));
    }
    for (name, image) in CONTAINERS {
        let local = format!("{CONTAINER_PREFIX}{name}");
        let health = if state.stopped_containers.contains(&local) { Health::Stopped } else { Health::Healthy };
        out.push(Node::new(provider, &local, Some(NAS), ResourceKind::Container, name, health).with(&[("Image", image)]));
    }
    out
}

/// The current readings.
pub fn metrics(provider: &str, state: &LabState, now: f64) -> Vec<Metric> {
    let mut out = vec![
        metric(provider, NAS, "cpu", "CPU", wave(now, 12.0, 8.0, 0.6), Unit::Percent, Some(100.0)),
        metric(provider, NAS, "memory", "Memory", wave(now, 9.5 * GIB, 0.8 * GIB, 1.4), Unit::Bytes, Some(20.0 * GIB)),
        metric(provider, NAS, "network", "Network", wave(now, 60.0 * MBIT, 50.0 * MBIT, 2.2), Unit::BytesPerSecond, None),
        metric(provider, VOLUME, "used", "Used", 14.2 * TIB + wave(now, 0.0, 0.01 * TIB, 0.1), Unit::Bytes, Some(VOLUME_SIZE)),
    ];
    for (index, (local, _, _)) in DISKS.iter().enumerate() {
        let seed = f64::from(u8::try_from(index).unwrap_or_default());
        out.push(metric(provider, local, "temperature", "Temperature", wave(now, 36.0 + seed, 1.5, seed), Unit::Celsius, None));
    }
    for (index, (name, _)) in CONTAINERS.iter().enumerate() {
        let local = format!("{CONTAINER_PREFIX}{name}");
        let seed = 3.0 + f64::from(u8::try_from(index).unwrap_or_default());
        let running = !state.stopped_containers.contains(&local);
        let cpu = if running { wave(now, 4.0, 3.0, seed) } else { 0.0 };
        out.push(metric(provider, &local, "cpu", "CPU", cpu, Unit::Percent, Some(100.0)));
    }
    out
}

/// What a storage resource offers now.
pub fn actions(local: &str, state: &LabState) -> Vec<ActionSpec> {
    if !local.starts_with(CONTAINER_PREFIX) {
        return Vec::new();
    }
    if state.stopped_containers.contains(local) {
        return vec![action("start", "Start", "Starts the container.", false)];
    }
    vec![
        action("restart", "Restart", "Stops and starts the container. Its service is down for a few seconds.", true),
        action("stop", "Stop", "Stops the container until it is started again.", true),
    ]
}

/// Runs a storage action, answering what happened.
pub fn execute(local: &str, action: &str, state: &mut LabState) -> String {
    let name = local.trim_start_matches(CONTAINER_PREFIX);
    match action {
        "start" => {
            state.stopped_containers.remove(local);
            format!("{name} started.")
        }
        "stop" => {
            state.stopped_containers.insert(local.to_owned());
            format!("{name} stopped.")
        }
        _ => format!("{name} restarted."),
    }
}
