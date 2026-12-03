//! The mapping, against answers shaped as UniFi Network 9 gives them.

use serde_json::json;

use super::*;
use crate::shapes::{Client, Network, Page, Stats};

fn device(value: serde_json::Value) -> Result<Device, serde_json::Error> {
    serde_json::from_value(value)
}

fn lab() -> Result<Lab, serde_json::Error> {
    let gateway = device(json!({
        "id": "gw", "name": "Dream Machine Pro", "model": "UDM-Pro", "state": "ONLINE", "ipAddress": "192.168.1.1",
        "firmwareVersion": "4.1.13", "firmwareUpdatable": true, "features": { "switching": {} },
        "interfaces": { "ports": [ { "idx": 1, "state": "UP", "connector": "RJ45", "maxSpeedMbps": 1000, "speedMbps": 1000 } ] }
    }))?;
    let switch = device(json!({
        "id": "sw", "name": "Switch Pro 24", "model": "USW-Pro-24-PoE", "state": "ONLINE", "uplink": { "deviceId": "gw" },
        "features": { "switching": {} },
        "interfaces": { "ports": [
            { "idx": 1, "state": "UP", "connector": "RJ45", "maxSpeedMbps": 1000, "speedMbps": 1000 },
            { "idx": 8, "state": "UP", "connector": "RJ45", "maxSpeedMbps": 2500, "speedMbps": 2500,
              "poe": { "standard": "802.3at", "type": 2, "enabled": true, "state": "UP" } },
            { "idx": 9, "state": "DOWN", "connector": "SFPPLUS", "maxSpeedMbps": 10000 }
        ] }
    }))?;
    let ap = device(json!({
        "id": "ap", "name": "U6 Pro Lounge", "model": "U6-Pro", "state": "OFFLINE", "uplink": { "deviceId": "sw" },
        "features": { "accessPoint": {} }, "interfaces": { "radios": [] }
    }))?;
    let stats: Stats = serde_json::from_value(json!({
        "uptimeSec": 86_400, "cpuUtilizationPct": 12.5, "memoryUtilizationPct": 61.0,
        "uplink": { "txRateBps": 8_000_000, "rxRateBps": 80_000_000 }
    }))?;
    let clients: Page<Client> = serde_json::from_value(json!({
        "offset": 0, "limit": 200, "count": 3, "totalCount": 3,
        "data": [ { "type": "WIRED", "uplinkDeviceId": "sw" }, { "type": "WIRED", "uplinkDeviceId": "sw" }, { "type": "WIRELESS", "uplinkDeviceId": "ap" } ]
    }))?;
    let networks: Vec<Network> = serde_json::from_value(json!([ { "id": "n1", "name": "Servers", "vlanId": 30, "enabled": true } ]))?;
    Ok(Lab {
        devices: vec![Seen { device: ap, stats: None }, Seen { device: switch, stats: None }, Seen { device: gateway, stats: Some(stats) }],
        clients: clients.data,
        networks,
    })
}

#[test]
fn the_gateway_is_on_top_and_ports_sit_under_their_device() -> Result<(), serde_json::Error> {
    let found = resources("unifi", &lab()?);
    let first = found.first().map(|resource| (resource.kind, resource.parent.is_none()));
    assert_eq!(first, Some((ResourceKind::Gateway, true)));
    let by_id = |local: &str| found.iter().find(|resource| resource.id.as_str() == format!("unifi:{local}"));
    assert_eq!(by_id("device/sw").and_then(|switch| switch.parent.clone()).map(|parent| parent.to_string()), Some("unifi:device/gw".to_owned()));
    assert_eq!(by_id("device/ap").map(|ap| (ap.kind, ap.health)), Some((ResourceKind::AccessPoint, Health::Down)));
    assert_eq!(by_id("network/n1").and_then(|network| network.properties.get("VLAN").cloned()), Some("30".to_owned()));
    let port = by_id("device/sw/port/8");
    assert_eq!(port.and_then(|port| port.properties.get("Link").cloned()), Some("2.5 GbE".to_owned()));
    assert_eq!(by_id("device/sw/port/9").map(|port| port.health), Some(Health::Stopped));
    assert_eq!(by_id("device/gw").and_then(|gateway| gateway.properties.get("Firmware").cloned()), Some("4.1.13 (update available)".to_owned()));
    Ok(())
}

#[test]
fn readings_count_clients_and_turn_bits_into_bytes() -> Result<(), serde_json::Error> {
    let readings = metrics("unifi", &lab()?);
    let value = |local: &str, key: &str| {
        readings.iter().find(|metric| metric.resource.as_str() == format!("unifi:{local}") && metric.key.0 == key).map(|metric| metric.value)
    };
    assert_eq!(value("device/gw", "uplink_rx"), Some(10_000_000.0));
    assert_eq!(value("device/gw", "clients"), Some(3.0));
    assert_eq!(value("device/sw", "clients"), Some(2.0));
    assert_eq!(value("device/sw", "ports_up"), Some(2.0));
    assert_eq!(value("device/ap", "cpu"), None);
    Ok(())
}

#[test]
fn only_an_online_device_and_a_powered_port_offer_actions() -> Result<(), serde_json::Error> {
    let lab = lab()?;
    let ids = |local: &str| actions(&lab, local).into_iter().map(|(spec, act)| (spec.id.0, act)).collect::<Vec<_>>();
    assert_eq!(ids("device/gw"), vec![("restart".to_owned(), Act::Restart { device: "gw".to_owned() })]);
    assert_eq!(ids("device/ap"), vec![]);
    assert_eq!(ids("device/sw/port/8"), vec![("power_cycle".to_owned(), Act::PowerCycle { device: "sw".to_owned(), port: 8 })]);
    assert_eq!(ids("device/sw/port/1"), vec![]);
    assert_eq!(ids("device/nope"), vec![]);
    Ok(())
}
