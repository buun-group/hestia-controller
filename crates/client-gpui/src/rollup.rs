//! What a group (a namespace, a cluster, a machine) holds, rolled up from its children: how many are in each health,
//! the readings they share added up, the numeric facts they share added up (runners now, busy, a range such as
//! `0 to 6`), and one series that adds up their histories for a chart of the whole group. Pure, so it is tested
//! without a window; `views/contents.rs` draws the answers.

use hestia_core::{Health, Metric, MetricKey, Resource, ResourceId, Unit};
use hestia_proto::Series;

/// The word between a range's two ends, as adapters write it (`0 to 6`).
const RANGE: &str = " to ";

/// How many children are in each health.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Healths {
    /// Healthy.
    pub healthy: usize,
    /// Degraded.
    pub degraded: usize,
    /// Down.
    pub down: usize,
    /// Stopped or unknown.
    pub other: usize,
}

/// The children's healths, counted.
#[must_use]
pub fn healths(children: &[&Resource]) -> Healths {
    children.iter().fold(Healths::default(), |mut count, child| {
        match child.health {
            Health::Healthy => count.healthy += 1,
            Health::Degraded => count.degraded += 1,
            Health::Down => count.down += 1,
            Health::Stopped | Health::Unknown => count.other += 1,
        }
        count
    })
}

/// A reading the children share, added up across them, as a metric the readings' views can draw.
#[must_use]
pub fn totals(group: &ResourceId, children: &[&Resource], metrics: &[Metric]) -> Vec<Metric> {
    let mut totals: Vec<Metric> = Vec::new();
    for child in children {
        for metric in metrics.iter().filter(|metric| metric.resource == child.id) {
            match totals.iter_mut().find(|total| total.key == metric.key && total.unit == metric.unit) {
                Some(total) => {
                    total.value += metric.value;
                    total.max = total.max.zip(metric.max).map(|(a, b)| a + b);
                }
                None => totals.push(Metric { resource: group.clone(), ..metric.clone() }),
            }
        }
    }
    // A share added up means nothing; only amounts and counts total.
    totals.retain(|total| total.unit != Unit::Percent);
    totals
}

/// A fact every child has as a whole number (or a range of two), added up across them: `(name, total)`, such as
/// `("Runners now", "4")` or `("Runners", "0 to 36")`.
#[must_use]
pub fn facts(children: &[&Resource]) -> Vec<(String, String)> {
    let Some(first) = children.first() else { return Vec::new() };
    let mut out = Vec::new();
    for name in first.properties.keys() {
        let values: Option<Vec<(u64, Option<u64>)>> = children.iter().map(|child| child.properties.get(name).and_then(|value| number(value))).collect();
        let Some(values) = values else { continue };
        let low: u64 = values.iter().map(|(low, _)| low).sum();
        let highs: Vec<Option<u64>> = values.iter().map(|(_, high)| *high).collect();
        let total = if highs.iter().all(Option::is_some) {
            format!("{low}{RANGE}{}", highs.iter().flatten().sum::<u64>())
        } else if highs.iter().all(Option::is_none) {
            low.to_string()
        } else {
            // Some a range, some a number: not one fact to add up.
            continue;
        };
        out.push((name.clone(), total));
    }
    out
}

/// A whole number, or a range of two such as `0 to 6`.
fn number(value: &str) -> Option<(u64, Option<u64>)> {
    match value.split_once(RANGE) {
        Some((low, high)) => Some((low.trim().parse().ok()?, Some(high.trim().parse().ok()?))),
        None => Some((value.trim().parse().ok()?, None)),
    }
}

/// True when `resource` sits anywhere under `group`, following parents through `resources`.
#[must_use]
pub fn within(resource: &Resource, group: &ResourceId, resources: &[Resource]) -> bool {
    let mut parent = resource.parent.as_ref();
    // A parent loop in a bad snapshot ends after as many steps as there are resources.
    for _ in 0..resources.len() {
        match parent {
            Some(id) if id == group => return true,
            Some(id) => parent = resources.iter().find(|other| &other.id == id).and_then(|other| other.parent.as_ref()),
            None => return false,
        }
    }
    false
}

/// `series` added up into one: at each moment of the longest, each adds its latest sample at or before it.
#[must_use]
pub fn summed(key: &MetricKey, series: &[&Series]) -> Option<Series> {
    let longest = series.iter().max_by_key(|series| series.samples.len())?;
    let samples = longest
        .samples
        .iter()
        .map(|(at, _)| {
            let total = series.iter().filter_map(|series| series.samples.iter().rev().find(|(when, _)| when <= at).map(|(_, value)| value)).sum();
            (*at, total)
        })
        .collect();
    Some(Series { key: key.0.clone(), samples })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn pool(name: &str, health: Health, now: &str, range: &str) -> Resource {
        Resource {
            id: ResourceId::new("desk", name),
            parent: Some(ResourceId::new("desk", "ns")),
            kind: hestia_core::ResourceKind::Pool,
            name: name.to_owned(),
            health,
            properties: BTreeMap::from([
                ("Runners now".to_owned(), now.to_owned()),
                ("Runners".to_owned(), range.to_owned()),
                ("Org".to_owned(), "buun".to_owned()),
            ]),
            brand: None,
            job: None,
        }
    }

    fn busy(name: &str, value: f64, unit: Unit) -> Metric {
        Metric { resource: ResourceId::new("desk", name), key: MetricKey("runners_busy".to_owned()), label: "Busy".to_owned(), value, unit, max: None }
    }

    #[test]
    fn a_group_counts_healths_and_adds_up_what_its_children_share() {
        let (a, b) = (pool("a", Health::Healthy, "2", "0 to 6"), pool("b", Health::Down, "1", "1 to 8"));
        let children = [&a, &b];
        assert_eq!(healths(&children), Healths { healthy: 1, down: 1, ..Healths::default() });
        assert_eq!(facts(&children), [("Runners".to_owned(), "1 to 14".to_owned()), ("Runners now".to_owned(), "3".to_owned())]);
        let group = ResourceId::new("desk", "ns");
        let metrics = [busy("a", 2.0, Unit::Count), busy("b", 1.0, Unit::Count)];
        let total = totals(&group, &children, &metrics);
        assert_eq!((total.len(), total[0].value, &total[0].resource), (1, 3.0, &group));
        assert_eq!(totals(&group, &children, &[busy("a", 50.0, Unit::Percent)]), []);
    }

    #[test]
    fn a_resource_is_within_every_group_above_it() {
        let ns = Resource { id: ResourceId::new("desk", "ns"), parent: Some(ResourceId::new("desk", "cluster")), ..pool("ns", Health::Healthy, "0", "0 to 1") };
        let runner = Resource { parent: Some(ResourceId::new("desk", "a")), ..pool("r", Health::Healthy, "0", "0 to 1") };
        let lab = [ns, pool("a", Health::Healthy, "1", "0 to 6"), runner.clone()];
        assert!(within(&runner, &ResourceId::new("desk", "ns"), &lab));
        assert!(within(&runner, &ResourceId::new("desk", "cluster"), &lab));
        assert!(!within(&runner, &ResourceId::new("desk", "other"), &lab));
    }

    #[test]
    fn histories_add_up_at_each_moment() {
        let key = MetricKey("runners_busy".to_owned());
        let a = Series { key: key.0.clone(), samples: vec![(10, 1.0), (20, 2.0), (30, 3.0)] };
        let b = Series { key: key.0.clone(), samples: vec![(15, 10.0), (28, 20.0)] };
        let sum = summed(&key, &[&a, &b]).map(|series| series.samples);
        assert_eq!(sum, Some(vec![(10, 1.0), (20, 12.0), (30, 23.0)]));
        assert_eq!(summed(&key, &[]), None);
    }
}
