//! Small builders shared by the simulated devices: drifting readings, and resources, metrics and actions in fewer
//! lines.

use std::collections::BTreeMap;

use hestia_core::{ActionId, ActionSpec, Health, Metric, MetricKey, Resource, ResourceId, ResourceKind, Unit};

/// A reading that drifts smoothly around `base` by up to `swing`, with its own phase per `seed`, never below zero.
pub fn wave(now: f64, base: f64, swing: f64, seed: f64) -> f64 {
    let slow = (now / 47.0 + seed).sin();
    let fast = (now / 7.3 + seed * 2.1).sin() * 0.35;
    (base + swing * (slow + fast) / 1.35).max(0.0)
}

/// One resource of a simulated provider.
pub struct Node<'a> {
    /// The provider id.
    pub provider: &'a str,
    /// The adapter's own id for it.
    pub local: &'a str,
    /// The parent's own id, if any.
    pub parent: Option<&'a str>,
    /// What it is.
    pub kind: ResourceKind,
    /// Its name.
    pub name: &'a str,
    /// How it is doing.
    pub health: Health,
}

impl<'a> Node<'a> {
    /// A node of `provider`.
    pub fn new(provider: &'a str, local: &'a str, parent: Option<&'a str>, kind: ResourceKind, name: &'a str, health: Health) -> Self {
        Self { provider, local, parent, kind, name, health }
    }

    /// The resource, with these facts.
    pub fn with(self, properties: &[(&str, &str)]) -> Resource {
        Resource {
            id: ResourceId::new(self.provider, self.local),
            parent: self.parent.map(|parent| ResourceId::new(self.provider, parent)),
            kind: self.kind,
            name: self.name.to_owned(),
            health: self.health,
            properties: properties.iter().map(|&(key, value)| (key.to_owned(), value.to_owned())).collect::<BTreeMap<_, _>>(),
            brand: None,
            job: None,
        }
    }
}

/// One reading of a simulated resource.
pub fn metric(provider: &str, local: &str, key: &str, label: &str, value: f64, unit: Unit, max: Option<f64>) -> Metric {
    Metric { resource: ResourceId::new(provider, local), key: MetricKey(key.to_owned()), label: label.to_owned(), value, unit, max }
}

/// One action a simulated resource offers.
pub fn action(id: &str, label: &str, description: &str, destructive: bool) -> ActionSpec {
    ActionSpec { id: ActionId(id.to_owned()), label: label.to_owned(), description: description.to_owned(), destructive }
}

/// Bytes in a gibibyte.
pub const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
/// Bytes in a tebibyte.
pub const TIB: f64 = GIB * 1024.0;
/// Bytes a second in a megabit a second.
pub const MBIT: f64 = 125_000.0;
