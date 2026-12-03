//! The UniFi Network integration API's answers, as far as Hestia reads them. Every field the API may leave out is
//! optional, so a newer Network app with more or fewer fields still reads.

use serde::Deserialize;
use serde_json::Value;

/// One page of a list: `/v1/sites`, `/v1/sites/{site}/devices` and the rest.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Page<T> {
    /// This page's items.
    #[serde(default = "Vec::new")]
    pub data: Vec<T>,
    /// How many items there are in all.
    #[serde(default)]
    pub total_count: usize,
}

/// A site the console manages.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Site {
    /// Its id, used in every other path.
    pub id: String,
    /// The name the Network app shows, such as `Default`.
    #[serde(default)]
    pub name: Option<String>,
    /// The short name in the Network app's address, such as `default`.
    #[serde(default)]
    pub internal_reference: Option<String>,
}

/// A UniFi device: gateway, switch or access point. The list answers `features` and `interfaces` as names; one
/// device's own answer gives them as objects, with its ports.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    /// Its id.
    pub id: String,
    /// The name the owner gave it.
    #[serde(default)]
    pub name: Option<String>,
    /// Its model, such as `UDM-Pro` or `USW-Pro-24-PoE`.
    #[serde(default)]
    pub model: Option<String>,
    /// Its MAC address.
    #[serde(default)]
    pub mac_address: Option<String>,
    /// Its IP address.
    #[serde(default)]
    pub ip_address: Option<String>,
    /// `ONLINE`, `OFFLINE`, `UPDATING` and the like.
    #[serde(default)]
    pub state: Option<String>,
    /// Its firmware.
    #[serde(default)]
    pub firmware_version: Option<String>,
    /// Whether newer firmware is available.
    #[serde(default)]
    pub firmware_updatable: Option<bool>,
    /// What it does: switching, access point.
    #[serde(default)]
    pub features: Value,
    /// Its ports and radios.
    #[serde(default)]
    pub interfaces: Value,
    /// The device it hangs off.
    #[serde(default)]
    pub uplink: Option<Uplink>,
}

/// The device a device is connected through.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Uplink {
    /// That device's id.
    #[serde(default)]
    pub device_id: Option<String>,
}

/// One switch or gateway port.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Port {
    /// Its number on the device.
    pub idx: u32,
    /// `UP`, `DOWN` or `UNKNOWN`.
    #[serde(default)]
    pub state: Option<String>,
    /// `RJ45`, `SFP`, `SFPPLUS` and the like.
    #[serde(default)]
    pub connector: Option<String>,
    /// The most it can do.
    #[serde(default)]
    pub max_speed_mbps: Option<u32>,
    /// What it runs at now.
    #[serde(default)]
    pub speed_mbps: Option<u32>,
    /// Power over Ethernet, when the port has it.
    #[serde(default)]
    pub poe: Option<Poe>,
}

/// A port's Power over Ethernet.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Poe {
    /// The standard, such as `802.3at`.
    #[serde(default)]
    pub standard: Option<String>,
    /// Whether it is switched on.
    #[serde(default)]
    pub enabled: Option<bool>,
    /// `UP` when it is powering something.
    #[serde(default)]
    pub state: Option<String>,
}

/// A device's latest readings.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    /// Seconds since it started.
    #[serde(default)]
    pub uptime_sec: Option<f64>,
    /// CPU in use, 0 to 100.
    #[serde(default)]
    pub cpu_utilization_pct: Option<f64>,
    /// Memory in use, 0 to 100.
    #[serde(default)]
    pub memory_utilization_pct: Option<f64>,
    /// Traffic on its uplink: the internet for a gateway.
    #[serde(default)]
    pub uplink: Option<Rates>,
}

/// Traffic in bits a second.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rates {
    /// Sent.
    #[serde(default)]
    pub tx_rate_bps: Option<f64>,
    /// Received.
    #[serde(default)]
    pub rx_rate_bps: Option<f64>,
}

/// A client on the network: only where it is connected is read, to count clients per device.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Client {
    /// The device it is connected through.
    #[serde(default)]
    pub uplink_device_id: Option<String>,
}

/// A network or VLAN, where the Network app lists them.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Network {
    /// Its id.
    pub id: String,
    /// Its name.
    #[serde(default)]
    pub name: Option<String>,
    /// Its VLAN.
    #[serde(default)]
    pub vlan_id: Option<u32>,
    /// Whether it is on.
    #[serde(default)]
    pub enabled: Option<bool>,
}

/// One device with what Hestia read about it in a poll.
#[derive(Debug, Clone, Default)]
pub struct Seen {
    /// The device, from its own answer.
    pub device: Device,
    /// Its latest readings, when it answered.
    pub stats: Option<Stats>,
}

/// One poll of a site.
#[derive(Debug, Clone, Default)]
pub struct Lab {
    /// Every device.
    pub devices: Vec<Seen>,
    /// Every client, for the counts.
    pub clients: Vec<Client>,
    /// Every network, when the Network app lists them.
    pub networks: Vec<Network>,
}

impl Device {
    /// True when it does `feature` (`switching`, `accessPoint`), whichever way the answer spells the list.
    pub fn has(&self, feature: &str) -> bool {
        match &self.features {
            Value::Array(names) => names.iter().any(|name| name.as_str() == Some(feature)),
            Value::Object(map) => map.contains_key(feature),
            _ => false,
        }
    }

    /// Its ports, from its own answer.
    pub fn ports(&self) -> Vec<Port> {
        self.interfaces.get("ports").cloned().and_then(|ports| serde_json::from_value(ports).ok()).unwrap_or_default()
    }

    /// The device it hangs off.
    pub fn parent(&self) -> Option<&str> {
        self.uplink.as_ref().and_then(|uplink| uplink.device_id.as_deref())
    }
}
