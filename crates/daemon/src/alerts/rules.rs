//! What counts as a problem: a provider not answering, a resource down or degraded, a reading near its limit.

use hestia_core::{Health, Metric, ResourceId, Unit};
use hestia_proto::{Severity, Snapshot};

/// A share of a reading's most at which it warns, and at which it is critical.
const WARN_SHARE: f64 = 0.90;
const CRITICAL_SHARE: f64 = 0.95;
/// Temperatures, in degrees Celsius, at which a reading warns and is critical.
const WARN_CELSIUS: f64 = 80.0;
const CRITICAL_CELSIUS: f64 = 90.0;
/// A percent's whole.
const PERCENT: f64 = 100.0;

/// A problem the latest poll shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    /// What it is about, stable while it lasts.
    pub subject: String,
    /// The resource, when it is one.
    pub resource: Option<ResourceId>,
    /// How bad it is.
    pub severity: Severity,
    /// One line.
    pub title: String,
    /// More.
    pub detail: String,
}

/// Every problem in `snapshot`.
pub fn problems(snapshot: &Snapshot) -> Vec<Problem> {
    let mut found = Vec::new();
    for provider in &snapshot.providers {
        if let Some(error) = &provider.error {
            found.push(Problem {
                subject: format!("provider:{}", provider.info.id),
                resource: None,
                severity: Severity::Critical,
                title: format!("{} is not answering", provider.info.label),
                detail: error.clone(),
            });
            continue;
        }
        for resource in &provider.resources {
            let (severity, words) = match resource.health {
                Health::Down => (Severity::Critical, "is down"),
                Health::Degraded => (Severity::Warning, "needs a look"),
                Health::Healthy | Health::Stopped | Health::Unknown => continue,
            };
            found.push(Problem {
                subject: format!("health:{}", resource.id),
                resource: Some(resource.id.clone()),
                severity,
                title: format!("{} {words}", resource.name),
                detail: provider.info.label.clone(),
            });
        }
        for metric in &provider.metrics {
            let Some(severity) = reading_severity(metric) else { continue };
            let name = provider
                .resources
                .iter()
                .find(|resource| resource.id == metric.resource)
                .map_or_else(|| metric.resource.to_string(), |resource| resource.name.clone());
            found.push(Problem {
                subject: format!("metric:{}:{}", metric.resource, metric.key.0),
                resource: Some(metric.resource.clone()),
                severity,
                title: format!("{name}: {} is high", metric.label),
                detail: reading_words(metric),
            });
        }
    }
    found
}

/// How bad a reading is, when it is near its limit.
fn reading_severity(metric: &Metric) -> Option<Severity> {
    let (value, warn, critical) = match (metric.unit, metric.max) {
        (Unit::Celsius, _) => (metric.value, WARN_CELSIUS, CRITICAL_CELSIUS),
        (Unit::Percent, _) => (metric.value / PERCENT, WARN_SHARE, CRITICAL_SHARE),
        (Unit::Bytes | Unit::BytesPerSecond, Some(max)) if max > 0.0 => (metric.value / max, WARN_SHARE, CRITICAL_SHARE),
        _ => return None,
    };
    if value >= critical {
        Some(Severity::Critical)
    } else if value >= warn {
        Some(Severity::Warning)
    } else {
        None
    }
}

/// The reading, as the alert's detail.
fn reading_words(metric: &Metric) -> String {
    match (metric.unit, metric.max) {
        (Unit::Celsius, _) => format!("{:.0} °C", metric.value),
        (Unit::Percent, _) => format!("{:.0}%", metric.value),
        (_, Some(max)) => format!("{:.0}% of its limit", metric.value / max * PERCENT),
        _ => format!("{}", metric.value),
    }
}

/// A one-VM lab, for the alert tests.
#[cfg(test)]
pub fn lab(health: Health, cpu: f64) -> Snapshot {
    use std::collections::BTreeMap;

    use hestia_core::{MetricKey, ProviderInfo, ProviderKind, Resource, ResourceKind};
    use hestia_proto::ProviderSnapshot;

    let id = ResourceId::new("pve", "vm/101");
    let info = ProviderInfo { id: "pve".to_owned(), kind: ProviderKind::Compute, label: "Proxmox".to_owned(), adapter: "mock".to_owned(), brand: None };
    let resource = Resource {
        id: id.clone(),
        parent: None,
        kind: ResourceKind::Vm,
        name: "k3s-01".to_owned(),
        health,
        brand: None,
        job: None,
        properties: BTreeMap::new(),
    };
    let metric = Metric { resource: id, key: MetricKey("cpu".to_owned()), label: "CPU".to_owned(), value: cpu, unit: Unit::Percent, max: None };
    let provider = ProviderSnapshot { info, health: Health::Healthy, error: None, resources: vec![resource], metrics: vec![metric] };
    Snapshot { providers: vec![provider], ..Snapshot::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calm_readings_raise_nothing() {
        assert_eq!(problems(&lab(Health::Stopped, 50.0)).len(), 0);
    }

    #[test]
    fn a_hot_reading_warns_then_turns_critical() {
        assert_eq!(problems(&lab(Health::Healthy, 91.0))[0].severity, Severity::Warning);
        assert_eq!(problems(&lab(Health::Healthy, 96.0))[0].severity, Severity::Critical);
    }
}
