//! The simulated UniFi network: a Dream Machine, its VLANs, a 24-port switch with a few ports in use, and two access
//! points. Ports can be restarted or switched off; access points rebooted.

use hestia_core::{ActionSpec, Health, Metric, Resource, ResourceKind, Unit};

use crate::sim::{GIB, MBIT, Node, action, metric, wave};
use crate::state::LabState;

const GATEWAY: &str = "device/udm";
const SWITCH: &str = "device/usw-24";
const PORT_PREFIX: &str = "port/";

/// The networks of the reference setup: name, VLAN, subnet, purpose.
const NETWORKS: [(&str, &str, &str, &str); 6] = [
    ("Default (Mgmt)", "1", "192.168.1.0/24", "UniFi gear, hypervisor management, NAS admin, controllerd"),
    ("IoT", "-", "192.168.2.0/24", "Smart devices"),
    ("Trusted", "20", "192.168.20.0/24", "Laptops, phones"),
    ("Servers", "30", "192.168.30.0/24", "NAS shares, VMs (.2-.99 static, DHCP .100-.254)"),
    ("Guest", "50", "192.168.50.0/24", "Guest Wi-Fi"),
    ("Storage", "60", "192.168.60.0/24", "Hypervisor to NAS NFS and iSCSI, not routed"),
];

/// The switch ports in use: number, what is plugged in, native VLAN.
const PORTS: [(u8, &str, &str); 6] = [
    (1, "Uplink to UDM", "1"),
    (2, "pve-01 management", "1"),
    (3, "pve-01 VM trunk", "30"),
    (4, "nas-01 LAN 1", "30"),
    (5, "nas-01 LAN 2 (storage)", "60"),
    (8, "U6 Pro Lounge (PoE)", "1"),
];

/// Access points: own id, name, model.
const ACCESS_POINTS: [(&str, &str, &str); 2] = [("device/ap-lounge", "U6 Pro Lounge", "U6-Pro"), ("device/ap-office", "U6 Lite Office", "U6-Lite")];

fn port_id(number: u8) -> String {
    format!("{PORT_PREFIX}{number}")
}

/// Every network resource, parents first.
pub fn resources(provider: &str, state: &LabState, now: f64) -> Vec<Resource> {
    let mut out = vec![
        Node::new(provider, GATEWAY, None, ResourceKind::Gateway, "Dream Machine Pro", Health::Healthy).with(&[
            ("Model", "UDM-Pro"),
            ("Firmware", "4.1.13"),
            ("Network app", "9.0.114"),
            ("IP address", "192.168.1.1"),
            ("WAN", "Fibre, 1000/50 Mbps"),
        ]),
        Node::new(provider, SWITCH, Some(GATEWAY), ResourceKind::Switch, "Switch Pro 24", Health::Healthy).with(&[
            ("Model", "USW-Pro-24-PoE"),
            ("Firmware", "7.1.26"),
            ("IP address", "192.168.1.2"),
        ]),
    ];
    for (index, (name, vlan, subnet, purpose)) in NETWORKS.iter().enumerate() {
        let local = format!("network/{index}");
        out.push(Node::new(provider, &local, Some(GATEWAY), ResourceKind::Network, name, Health::Healthy).with(&[
            ("VLAN", vlan),
            ("Subnet", subnet),
            ("Purpose", purpose),
        ]));
    }
    for (number, label, vlan) in PORTS {
        let local = port_id(number);
        let health = if state.disabled_ports.contains(&number) {
            Health::Stopped
        } else if state.is_busy(&local, now) {
            Health::Degraded
        } else {
            Health::Healthy
        };
        let name = format!("Port {number}");
        out.push(Node::new(provider, &local, Some(SWITCH), ResourceKind::Port, &name, health).with(&[
            ("Connected", label),
            ("Native VLAN", vlan),
            ("Speed", "1 GbE"),
        ]));
    }
    for (local, name, model) in ACCESS_POINTS {
        let health = if state.is_busy(local, now) { Health::Down } else { Health::Healthy };
        out.push(Node::new(provider, local, Some(GATEWAY), ResourceKind::AccessPoint, name, health).with(&[
            ("Model", model),
            ("Firmware", "6.6.77"),
            ("Channels", "6 / 44"),
        ]));
    }
    out
}

/// The current readings.
pub fn metrics(provider: &str, state: &LabState, now: f64) -> Vec<Metric> {
    let mut out = vec![
        metric(provider, GATEWAY, "cpu", "CPU", wave(now, 18.0, 9.0, 0.3), Unit::Percent, Some(100.0)),
        metric(provider, GATEWAY, "memory", "Memory", wave(now, 2.4 * GIB, 0.2 * GIB, 1.1), Unit::Bytes, Some(4.0 * GIB)),
        metric(provider, GATEWAY, "wan_rx", "WAN down", wave(now, 85.0 * MBIT, 70.0 * MBIT, 2.0), Unit::BytesPerSecond, None),
        metric(provider, GATEWAY, "wan_tx", "WAN up", wave(now, 6.0 * MBIT, 4.0 * MBIT, 2.7), Unit::BytesPerSecond, None),
        metric(provider, GATEWAY, "clients", "Clients", wave(now, 34.0, 4.0, 0.9).round(), Unit::Count, None),
        metric(provider, SWITCH, "temperature", "Temperature", wave(now, 47.0, 3.0, 1.7), Unit::Celsius, None),
    ];
    for (number, _, _) in PORTS {
        let local = port_id(number);
        let up = !state.disabled_ports.contains(&number) && !state.is_busy(&local, now);
        let seed = f64::from(number);
        let rate = if up { wave(now, 40.0 * MBIT, 35.0 * MBIT, seed) } else { 0.0 };
        out.push(metric(provider, &local, "throughput", "Throughput", rate, Unit::BytesPerSecond, Some(1000.0 * MBIT)));
    }
    for (index, (local, _, _)) in ACCESS_POINTS.iter().enumerate() {
        let up = !state.is_busy(local, now);
        let seed = 4.0 + f64::from(u8::try_from(index).unwrap_or_default());
        let clients = if up { wave(now, 9.0, 4.0, seed).round() } else { 0.0 };
        out.push(metric(provider, local, "clients", "Clients", clients, Unit::Count, None));
    }
    out
}

/// What a network resource offers now.
pub fn actions(local: &str, state: &LabState, now: f64) -> Vec<ActionSpec> {
    if let Some(number) = local.strip_prefix(PORT_PREFIX).and_then(|text| text.parse::<u8>().ok()) {
        if state.disabled_ports.contains(&number) {
            return vec![action("enable_port", "Enable port", "Switches the port back on.", false)];
        }
        return vec![
            action("restart_port", "Restart port", "Power-cycles the port and its PoE. The device on it drops off for a few seconds.", true),
            action("disable_port", "Disable port", "Switches the port off until it is enabled again. The device on it loses its link.", true),
        ];
    }
    if ACCESS_POINTS.iter().any(|(id, _, _)| *id == local) && !state.is_busy(local, now) {
        return vec![action("reboot", "Reboot", "Restarts the access point. Its Wi-Fi clients disconnect for about a minute.", true)];
    }
    Vec::new()
}

/// Runs a network action, answering what happened.
pub fn execute(local: &str, action: &str, state: &mut LabState, now: f64) -> String {
    let number = local.strip_prefix(PORT_PREFIX).and_then(|text| text.parse::<u8>().ok());
    match (action, number) {
        ("enable_port", Some(number)) => {
            state.disabled_ports.remove(&number);
            format!("Port {number} enabled.")
        }
        ("disable_port", Some(number)) => {
            state.disabled_ports.insert(number);
            format!("Port {number} disabled.")
        }
        ("restart_port", Some(number)) => {
            state.start_busy(local, now);
            format!("Port {number} is restarting.")
        }
        _ => {
            state.start_busy(local, now);
            "The access point is rebooting.".to_owned()
        }
    }
}
