//! A UniFi site turned into Hestia's model. Pure: tested against recorded answers. The gateway sits at the top, its
//! networks and the devices that hang off it below, and each switch's ports under the switch.

use std::collections::{BTreeMap, HashMap};

use hestia_core::{ActionId, ActionSpec, Health, Metric, MetricKey, Resource, ResourceId, ResourceKind, Unit};

use crate::shapes::{Device, Lab, Port, Seen};

/// Model prefixes of UniFi gateways: Dream Machines, Cloud Gateways, Next-Gen Gateways, Dream Routers, the old USG,
/// Express and the Enterprise Fortress Gateway.
const GATEWAY_MODELS: [&str; 8] = ["UDM", "UCG", "UXG", "UDR", "UDW", "USG", "UX", "EFG"];
/// Bits in a byte, since UniFi counts traffic in bits a second.
const BITS: f64 = 8.0;
/// The most a percentage reading can be.
const PERCENT: f64 = 100.0;
/// Megabits a gigabit.
const MBPS_PER_GBPS: u32 = 1000;

/// What a UniFi action does, read back from a resource and an action id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    /// Restart a device.
    Restart {
        /// Its id.
        device: String,
    },
    /// Turn a port's power over Ethernet off and on.
    PowerCycle {
        /// The device's id.
        device: String,
        /// The port.
        port: u32,
    },
}

/// The resource id of a device.
fn device_local(id: &str) -> String {
    format!("device/{id}")
}

fn port_local(device: &str, port: u32) -> String {
    format!("device/{device}/port/{port}")
}

fn count(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

/// What kind of device it is.
pub fn kind(device: &Device) -> ResourceKind {
    let model = device.model.as_deref().unwrap_or_default().to_ascii_uppercase();
    if GATEWAY_MODELS.iter().any(|prefix| model.starts_with(prefix)) {
        ResourceKind::Gateway
    } else if device.has("accessPoint") {
        ResourceKind::AccessPoint
    } else {
        ResourceKind::Switch
    }
}

fn online(device: &Device) -> bool {
    device.state.as_deref() == Some("ONLINE")
}

fn health(device: &Device) -> Health {
    match device.state.as_deref() {
        Some("ONLINE") => Health::Healthy,
        Some("OFFLINE" | "DISCONNECTED" | "ISOLATED") => Health::Down,
        Some("PENDING_ADOPTION") | None => Health::Unknown,
        Some(_) => Health::Degraded,
    }
}

fn speed(mbps: u32) -> String {
    match mbps {
        0 => "No link".to_owned(),
        n if n >= MBPS_PER_GBPS && n % MBPS_PER_GBPS == 0 => format!("{} GbE", n / MBPS_PER_GBPS),
        n if n >= MBPS_PER_GBPS => format!("{:.1} GbE", f64::from(n) / f64::from(MBPS_PER_GBPS)),
        n => format!("{n} Mb/s"),
    }
}

fn gateway(lab: &Lab) -> Option<&Seen> {
    lab.devices.iter().find(|seen| kind(&seen.device) == ResourceKind::Gateway)
}

/// Every resource, parents first.
pub fn resources(provider: &str, lab: &Lab) -> Vec<Resource> {
    let id = |local: &str| ResourceId::new(provider, local);
    let known: Vec<&str> = lab.devices.iter().map(|seen| seen.device.id.as_str()).collect();
    let top = gateway(lab).map(|seen| seen.device.id.clone());
    let mut out = Vec::new();
    let mut ordered: Vec<&Seen> = lab.devices.iter().collect();
    ordered.sort_by_key(|seen| (kind(&seen.device) != ResourceKind::Gateway, seen.device.name.clone()));
    for seen in &ordered {
        let device = &seen.device;
        let is_top = top.as_deref() == Some(device.id.as_str());
        let parent = if is_top {
            None
        } else {
            device.parent().filter(|parent| known.contains(parent) && *parent != device.id).map(str::to_owned).or_else(|| top.clone())
        };
        let mut properties = BTreeMap::new();
        for (label, value) in [("Model", &device.model), ("IP address", &device.ip_address), ("MAC address", &device.mac_address)] {
            if let Some(value) = value {
                properties.insert(label.to_owned(), value.clone());
            }
        }
        if let Some(firmware) = &device.firmware_version {
            let note = if device.firmware_updatable == Some(true) { " (update available)" } else { "" };
            properties.insert("Firmware".to_owned(), format!("{firmware}{note}"));
        }
        if let Some(state) = &device.state {
            properties.insert("State".to_owned(), state.replace('_', " ").to_lowercase());
        }
        out.push(Resource {
            id: id(&device_local(&device.id)),
            parent: parent.map(|parent| id(&device_local(&parent))),
            kind: kind(device),
            name: device.name.clone().or_else(|| device.model.clone()).unwrap_or_else(|| device.id.clone()),
            health: health(device),
            properties,
            brand: None,
            job: None,
        });
        if is_top {
            out.extend(networks(provider, lab, &device.id));
        }
        out.extend(device.ports().iter().map(|port| port_resource(provider, device, port)));
    }
    if top.is_none() {
        out.extend(lab.networks.iter().map(|network| network_resource(provider, network, None)));
    }
    out
}

fn networks(provider: &str, lab: &Lab, gateway: &str) -> Vec<Resource> {
    let parent = ResourceId::new(provider, &device_local(gateway));
    lab.networks.iter().map(|network| network_resource(provider, network, Some(parent.clone()))).collect()
}

fn network_resource(provider: &str, network: &crate::shapes::Network, parent: Option<ResourceId>) -> Resource {
    let mut properties = BTreeMap::new();
    if let Some(vlan) = network.vlan_id {
        properties.insert("VLAN".to_owned(), vlan.to_string());
    }
    let on = network.enabled != Some(false);
    properties.insert("Enabled".to_owned(), if on { "Yes" } else { "No" }.to_owned());
    Resource {
        id: ResourceId::new(provider, &format!("network/{}", network.id)),
        parent,
        kind: ResourceKind::Network,
        name: network.name.clone().unwrap_or_else(|| network.id.clone()),
        health: if on { Health::Healthy } else { Health::Stopped },
        properties,
        brand: None,
        job: None,
    }
}

fn port_resource(provider: &str, device: &Device, port: &Port) -> Resource {
    let up = port.state.as_deref() == Some("UP");
    let health = match (online(device), up) {
        (false, _) => Health::Unknown,
        (true, true) => Health::Healthy,
        (true, false) => Health::Stopped,
    };
    let mut properties = BTreeMap::new();
    properties.insert("Link".to_owned(), if up { speed(port.speed_mbps.unwrap_or_default()) } else { "Down".to_owned() });
    if let Some(max) = port.max_speed_mbps {
        properties.insert("Fastest".to_owned(), speed(max));
    }
    if let Some(connector) = &port.connector {
        properties.insert("Connector".to_owned(), connector.clone());
    }
    if let Some(poe) = &port.poe {
        let on = match (poe.enabled, poe.state.as_deref()) {
            (Some(true), Some("UP")) => "On, powering",
            (Some(true), _) => "On",
            _ => "Off",
        };
        properties.insert("PoE".to_owned(), poe.standard.as_ref().map_or_else(|| on.to_owned(), |standard| format!("{on}, {standard}")));
    }
    Resource {
        id: ResourceId::new(provider, &port_local(&device.id, port.idx)),
        parent: Some(ResourceId::new(provider, &device_local(&device.id))),
        kind: ResourceKind::Port,
        name: format!("Port {}", port.idx),
        health,
        properties,
        brand: None,
        job: None,
    }
}

/// The current readings.
pub fn metrics(provider: &str, lab: &Lab) -> Vec<Metric> {
    let mut clients: HashMap<&str, usize> = HashMap::new();
    for client in &lab.clients {
        if let Some(device) = &client.uplink_device_id {
            *clients.entry(device.as_str()).or_default() += 1;
        }
    }
    let mut out = Vec::new();
    for seen in &lab.devices {
        let device = &seen.device;
        let resource = ResourceId::new(provider, &device_local(&device.id));
        let mut add = |key: &str, label: &str, value: f64, unit: Unit, max: Option<f64>| {
            out.push(Metric { resource: resource.clone(), key: MetricKey(key.to_owned()), label: label.to_owned(), value, unit, max });
        };
        let is_gateway = kind(device) == ResourceKind::Gateway;
        if let Some(stats) = seen.stats.as_ref().filter(|_| online(device)) {
            if let Some(cpu) = stats.cpu_utilization_pct {
                add("cpu", "CPU", cpu, Unit::Percent, Some(PERCENT));
            }
            if let Some(memory) = stats.memory_utilization_pct {
                add("memory", "Memory", memory, Unit::Percent, Some(PERCENT));
            }
            if let Some(rates) = &stats.uplink {
                let (down, up) = if is_gateway { ("WAN down", "WAN up") } else { ("Uplink down", "Uplink up") };
                if let Some(rx) = rates.rx_rate_bps {
                    add("uplink_rx", down, rx / BITS, Unit::BytesPerSecond, None);
                }
                if let Some(tx) = rates.tx_rate_bps {
                    add("uplink_tx", up, tx / BITS, Unit::BytesPerSecond, None);
                }
            }
            if let Some(uptime) = stats.uptime_sec {
                add("uptime", "Uptime", uptime, Unit::Seconds, None);
            }
        }
        let connected = if is_gateway { lab.clients.len() } else { clients.get(device.id.as_str()).copied().unwrap_or_default() };
        if is_gateway || connected > 0 || kind(device) == ResourceKind::AccessPoint {
            add("clients", "Clients", count(connected), Unit::Count, None);
        }
        let ports = device.ports();
        if !ports.is_empty() {
            let up = ports.iter().filter(|port| port.state.as_deref() == Some("UP")).count();
            add("ports_up", "Ports up", count(up), Unit::Count, Some(count(ports.len())));
        }
    }
    out
}

fn spec(id: &str, label: &str, description: &str) -> ActionSpec {
    ActionSpec { id: ActionId(id.to_owned()), label: label.to_owned(), description: description.to_owned(), destructive: true }
}

/// What a resource offers now, with what each action would do.
pub fn actions(lab: &Lab, local: &str) -> Vec<(ActionSpec, Act)> {
    let parts: Vec<&str> = local.split('/').collect();
    let find = |id: &str| lab.devices.iter().map(|seen| &seen.device).find(|device| device.id == id && online(device));
    match parts.as_slice() {
        ["device", id] => find(id).map_or_else(Vec::new, |device| {
            let words = match kind(device) {
                ResourceKind::Gateway => "Restarts the gateway. Every network loses the internet and routing for a few minutes.",
                ResourceKind::AccessPoint => "Restarts the access point. Its Wi-Fi clients disconnect for about a minute.",
                _ => "Restarts the switch. Everything plugged into it loses its link for a minute or two.",
            };
            vec![(spec("restart", "Restart", words), Act::Restart { device: device.id.clone() })]
        }),
        ["device", id, "port", number] => {
            let port = number.parse::<u32>().ok();
            find(id)
                .zip(port)
                .filter(|(device, port)| {
                    device.ports().iter().any(|candidate| candidate.idx == *port && candidate.poe.as_ref().and_then(|poe| poe.enabled) == Some(true))
                })
                .map_or_else(Vec::new, |(device, port)| {
                    let words = "Turns the port's PoE off and on. The device it powers restarts.";
                    vec![(spec("power_cycle", "Power-cycle PoE", words), Act::PowerCycle { device: device.id.clone(), port })]
                })
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests;
