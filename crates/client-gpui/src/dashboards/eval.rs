//! What a dashboard's widgets show, worked out from the latest snapshot: the resources a selector picks, a stat's
//! number, a gauge's share, a table's cells. Pure, so it is tested without a window; the views only draw the answers.

use hestia_core::{Health, Metric, Resource, Unit};
use hestia_proto::{Gauge, ProviderSnapshot, Reduce, Select, Snapshot, Stat};

/// A percent's whole.
const PERCENT: f64 = 100.0;

/// One resource a selector picked, with the provider it belongs to.
#[derive(Clone, Copy)]
pub struct Picked<'a> {
    /// Its provider.
    pub provider: &'a ProviderSnapshot,
    /// The resource.
    pub resource: &'a Resource,
}

impl<'a> Picked<'a> {
    /// Its reading `key`, when it has one now.
    #[must_use]
    pub fn metric(&self, key: &str) -> Option<&'a Metric> {
        self.provider.metrics.iter().find(|metric| metric.resource == self.resource.id && metric.key.0 == key)
    }
}

/// Every resource `select` matches, in the sidebar's order.
#[must_use]
pub fn pick<'a>(snapshot: &'a Snapshot, select: &Select) -> Vec<Picked<'a>> {
    snapshot
        .providers
        .iter()
        .filter(|provider| select.provider.as_deref().is_none_or(|wanted| same(wanted, &provider.info.id) || same(wanted, &provider.info.label)))
        .flat_map(|provider| provider.resources.iter().map(move |resource| Picked { provider, resource }))
        .filter(|picked| {
            let resource = picked.resource;
            select.id.as_deref().is_none_or(|id| resource.id.as_str() == id)
                && select.kind.is_none_or(|kind| resource.kind == kind)
                && select.health.is_none_or(|health| resource.health == health)
                && select.name.as_deref().is_none_or(|pattern| glob(pattern, &resource.name))
        })
        .collect()
}

/// A stat's number and the unit to show it in, or `None` when nothing it reads has the reading.
#[must_use]
pub fn stat(snapshot: &Snapshot, stat: &Stat) -> Option<(f64, Unit)> {
    let picked = pick(snapshot, &stat.select);
    let Some(key) = stat.metric.as_deref() else {
        #[expect(clippy::cast_precision_loss, reason = "a count of resources")]
        return Some((picked.len() as f64, Unit::Count));
    };
    let readings: Vec<&Metric> = picked.iter().filter_map(|picked| picked.metric(key)).collect();
    let unit = readings.first()?.unit;
    let values = readings.iter().map(|metric| metric.value);
    #[expect(clippy::cast_precision_loss, reason = "a count of readings")]
    let value = match stat.reduce.unwrap_or(Reduce::Avg) {
        Reduce::Count => return Some((readings.len() as f64, Unit::Count)),
        Reduce::Sum => values.sum(),
        Reduce::Avg => values.sum::<f64>() / readings.len() as f64,
        Reduce::Min => values.fold(f64::INFINITY, f64::min),
        Reduce::Max => values.fold(f64::NEG_INFINITY, f64::max),
    };
    Some((value, unit))
}

/// What a gauge shows: the resource, its reading, and the reading's share of its limit in percent.
pub struct GaugeValue<'a> {
    /// The resource read.
    pub picked: Picked<'a>,
    /// The reading.
    pub metric: &'a Metric,
    /// Its share of the limit, 0 to 100.
    pub share: f64,
}

/// A gauge's reading: the first picked resource that has it, read as a percent, or against its limit.
#[must_use]
pub fn gauge<'a>(snapshot: &'a Snapshot, gauge: &Gauge) -> Option<GaugeValue<'a>> {
    pick(snapshot, &gauge.select).into_iter().find_map(|picked| {
        let metric = picked.metric(&gauge.metric)?;
        let share = match (metric.unit, metric.max) {
            (Unit::Percent, _) => metric.value,
            (_, Some(max)) if max > 0.0 => metric.value / max * PERCENT,
            _ => return None,
        };
        Some(GaugeValue { picked, metric, share: share.clamp(0.0, PERCENT) })
    })
}

/// How a gauge's share reads against its thresholds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Below warn.
    Fine,
    /// At warn or over.
    Warn,
    /// At critical or over.
    Critical,
}

/// Where `share` sits against `gauge`'s thresholds (80 and 90 when it does not say).
#[must_use]
pub fn level(gauge: &Gauge, share: f64) -> Level {
    /// The thresholds when a gauge leaves them out.
    const WARN: f64 = 80.0;
    const CRITICAL: f64 = 90.0;
    if share >= gauge.critical.unwrap_or(CRITICAL) {
        Level::Critical
    } else if share >= gauge.warn.unwrap_or(WARN) {
        Level::Warn
    } else {
        Level::Fine
    }
}

/// One table cell.
pub enum Cell<'a> {
    /// Words.
    Text(String),
    /// A health, drawn as a dot and its word.
    Health(Health),
    /// A reading, formatted by its unit.
    Reading(&'a Metric),
    /// Nothing to show.
    Empty,
}

/// The table columns when a table does not say.
pub const DEFAULT_COLUMNS: [&str; 2] = ["name", "health"];

/// What column `column` shows for `picked`: a built-in, else a reading by key, else a fact by name.
#[must_use]
pub fn cell<'a>(picked: &Picked<'a>, column: &str) -> Cell<'a> {
    let resource = picked.resource;
    match column.trim().to_ascii_lowercase().as_str() {
        "name" => return Cell::Text(resource.name.clone()),
        "health" => return Cell::Health(resource.health),
        "kind" => return Cell::Text(crate::copy::resource_kind(resource.kind).to_owned()),
        "provider" => return Cell::Text(picked.provider.info.label.clone()),
        _ => {}
    }
    if let Some(metric) = picked.metric(column.trim()) {
        return Cell::Reading(metric);
    }
    resource.properties.iter().find(|(name, _)| same(name, column)).map_or(Cell::Empty, |(_, value)| Cell::Text(value.clone()))
}

/// True when `a` and `b` are the same words, ignoring case and the space around them.
fn same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// True when `text` matches `pattern`, ignoring case; `*` in the pattern stands for any run of characters.
fn glob(pattern: &str, text: &str) -> bool {
    let (pattern, text) = (pattern.trim().to_lowercase(), text.to_lowercase());
    let parts: Vec<&str> = pattern.split('*').collect();
    let [first, middle @ .., last] = parts.as_slice() else { return text == pattern };
    if !text.starts_with(first) {
        return false;
    }
    let mut rest = &text[first.len()..];
    for part in middle {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.len() >= last.len() && rest.ends_with(last)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use hestia_core::{MetricKey, ProviderInfo, ProviderKind, ResourceId, ResourceKind};

    use super::*;

    fn resource(provider: &str, local: &str, kind: ResourceKind, health: Health) -> Resource {
        Resource {
            id: ResourceId::new(provider, local),
            parent: None,
            kind,
            name: local.to_owned(),
            health,
            properties: BTreeMap::from([("Phase".to_owned(), "Running".to_owned())]),
            brand: None,
            job: None,
        }
    }

    fn metric(provider: &str, local: &str, key: &str, value: f64, unit: Unit, max: Option<f64>) -> Metric {
        Metric { resource: ResourceId::new(provider, local), key: MetricKey(key.to_owned()), label: key.to_owned(), value, unit, max }
    }

    fn provider(id: &str, label: &str, resources: Vec<Resource>, metrics: Vec<Metric>) -> ProviderSnapshot {
        ProviderSnapshot {
            info: ProviderInfo { id: id.to_owned(), kind: ProviderKind::Compute, label: label.to_owned(), adapter: "reporter".to_owned(), brand: None },
            health: Health::Healthy,
            error: None,
            resources,
            metrics,
        }
    }

    fn lab() -> Snapshot {
        Snapshot {
            providers: vec![
                provider(
                    "desk",
                    "SACHA-DESKTOP",
                    vec![resource("desk", "host", ResourceKind::Host, Health::Healthy), resource("desk", "gunspec-listener", ResourceKind::Pod, Health::Down)],
                    vec![metric("desk", "host", "cpu", 60.0, Unit::Percent, Some(100.0)), metric("desk", "host", "memory", 2.0, Unit::Bytes, Some(8.0))],
                ),
                provider(
                    "dell",
                    "DESKTOP-8RT71GA",
                    vec![resource("dell", "host", ResourceKind::Host, Health::Healthy)],
                    vec![metric("dell", "host", "cpu", 20.0, Unit::Percent, Some(100.0))],
                ),
            ],
            ..Snapshot::default()
        }
    }

    #[test]
    fn a_selector_matches_on_every_field_it_gives() {
        let lab = lab();
        assert_eq!(pick(&lab, &Select::default()).len(), 3);
        assert_eq!(pick(&lab, &Select { kind: Some(ResourceKind::Host), ..Select::default() }).len(), 2);
        assert_eq!(pick(&lab, &Select { provider: Some("sacha-desktop".to_owned()), ..Select::default() }).len(), 2);
        let listeners = pick(&lab, &Select { name: Some("*-LISTENER".to_owned()), health: Some(Health::Down), ..Select::default() });
        assert_eq!(listeners.len(), 1);
    }

    #[test]
    fn stats_count_or_fold_readings() {
        let lab = lab();
        let hosts = Select { kind: Some(ResourceKind::Host), ..Select::default() };
        let count = Stat { title: None, span: None, icon: None, select: hosts.clone(), metric: None, reduce: None };
        assert_eq!(stat(&lab, &count), Some((2.0, Unit::Count)));
        let avg = Stat { metric: Some("cpu".to_owned()), ..count.clone() };
        assert_eq!(stat(&lab, &avg), Some((40.0, Unit::Percent)));
        let max = Stat { reduce: Some(Reduce::Max), ..avg.clone() };
        assert_eq!(stat(&lab, &max), Some((60.0, Unit::Percent)));
        let missing = Stat { metric: Some("gpu0".to_owned()), ..avg };
        assert_eq!(stat(&lab, &missing), None);
    }

    #[test]
    fn a_gauge_reads_against_its_limit() {
        let lab = lab();
        let memory = Gauge {
            title: None,
            span: None,
            icon: None,
            select: Select { provider: Some("desk".to_owned()), ..Select::default() },
            metric: "memory".to_owned(),
            warn: None,
            critical: Some(20.0),
        };
        let read = gauge(&lab, &memory).map(|value| value.share);
        assert_eq!(read, Some(25.0));
        assert_eq!(level(&memory, 25.0), Level::Critical);
    }

    #[test]
    fn cells_are_built_ins_readings_or_facts() {
        let lab = lab();
        let picked = pick(&lab, &Select { id: Some("desk:host".to_owned()), ..Select::default() });
        assert!(matches!(cell(&picked[0], "provider"), Cell::Text(text) if text == "SACHA-DESKTOP"));
        assert!(matches!(cell(&picked[0], "cpu"), Cell::Reading(metric) if (metric.value - 60.0).abs() < f64::EPSILON));
        assert!(matches!(cell(&picked[0], "phase"), Cell::Text(text) if text == "Running"));
        assert!(matches!(cell(&picked[0], "nothing"), Cell::Empty));
    }

    #[test]
    fn globs_match_any_run_of_characters() {
        assert!(glob("*-listener", "gunspec-54c5d554-listener"));
        assert!(glob("gun*listener", "gunspec-54c5d554-listener"));
        assert!(glob("/mnt/d", "/MNT/D"));
        assert!(!glob("*-listener", "gunspec-runner"));
        assert!(!glob("a*a", "a"));
    }
}
