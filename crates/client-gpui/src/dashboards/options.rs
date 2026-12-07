//! What the inspector offers for a widget, read from the lab as it is now: the kinds of resource a provider has, the
//! readings the picked resources carry, and the facts a table can show. Pure, so it is tested without a window.

use hestia_core::ResourceKind;
use hestia_proto::{Select, Snapshot};

use super::eval::{Picked, pick};

/// The most facts a table offers as columns, so a resource with many does not flood the inspector.
const MAX_FACTS: usize = 12;

/// The kinds of resource `select`'s provider has (every provider's, when it names none), in the sidebar's order.
#[must_use]
pub fn kinds(snapshot: &Snapshot, select: &Select) -> Vec<ResourceKind> {
    let wider = Select { provider: select.provider.clone(), ..Select::default() };
    let mut kinds: Vec<ResourceKind> = Vec::new();
    for picked in pick(snapshot, &wider) {
        if !kinds.contains(&picked.resource.kind) {
            kinds.push(picked.resource.kind);
        }
    }
    kinds
}

/// The readings any of `picked` carries now, as key and label, in the order first met.
#[must_use]
pub fn readings(picked: &[Picked<'_>]) -> Vec<(String, String)> {
    let mut readings: Vec<(String, String)> = Vec::new();
    for one in picked {
        for metric in one.provider.metrics.iter().filter(|metric| metric.resource == one.resource.id) {
            if !readings.iter().any(|(key, _)| key == &metric.key.0) {
                readings.push((metric.key.0.clone(), metric.label.clone()));
            }
        }
    }
    readings
}

/// The facts (a resource's named properties) any of `picked` has, in the order first met.
#[must_use]
pub fn facts(picked: &[Picked<'_>]) -> Vec<String> {
    let mut facts: Vec<String> = Vec::new();
    for one in picked {
        for name in one.resource.properties.keys() {
            if facts.len() < MAX_FACTS && !facts.contains(name) {
                facts.push(name.clone());
            }
        }
    }
    facts
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use hestia_core::{Health, Metric, MetricKey, ProviderInfo, ProviderKind, Resource, ResourceId, Unit};
    use hestia_proto::ProviderSnapshot;

    use super::*;

    fn lab() -> Snapshot {
        let resource = |local: &str, kind| Resource {
            id: ResourceId::new("desk", local),
            parent: None,
            kind,
            name: local.to_owned(),
            health: Health::Healthy,
            properties: BTreeMap::from([("OS".to_owned(), "Windows".to_owned())]),
            brand: None,
            job: None,
        };
        let metric = |local: &str, key: &str, label: &str| Metric {
            resource: ResourceId::new("desk", local),
            key: MetricKey(key.to_owned()),
            label: label.to_owned(),
            value: 1.0,
            unit: Unit::Percent,
            max: None,
        };
        Snapshot {
            providers: vec![ProviderSnapshot {
                info: ProviderInfo {
                    id: "desk".to_owned(),
                    kind: ProviderKind::Compute,
                    label: "Desk".to_owned(),
                    adapter: "reporter".to_owned(),
                    brand: None,
                },
                health: Health::Healthy,
                error: None,
                resources: vec![resource("host", ResourceKind::Host), resource("c", ResourceKind::Disk), resource("d", ResourceKind::Disk)],
                metrics: vec![metric("host", "cpu", "CPU"), metric("c", "used", "Used"), metric("d", "used", "Used")],
            }],
            ..Snapshot::default()
        }
    }

    #[test]
    fn the_inspector_offers_what_the_lab_has() {
        let lab = lab();
        let disks = Select { kind: Some(ResourceKind::Disk), ..Select::default() };
        assert_eq!(kinds(&lab, &disks), [ResourceKind::Host, ResourceKind::Disk]);
        let picked = pick(&lab, &disks);
        assert_eq!(readings(&picked), [("used".to_owned(), "Used".to_owned())]);
        assert_eq!(facts(&picked), ["OS".to_owned()]);
        assert_eq!(kinds(&lab, &Select { provider: Some("nowhere".to_owned()), ..Select::default() }), []);
    }
}
