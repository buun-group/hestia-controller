//! Active jobs: every resource in the snapshot that says it is doing work now (`Resource::job`), whatever adapter it
//! came from, with the readings that show what it costs. The page draws these; nothing here knows an adapter.

use gpui::Context;
use hestia_core::{Metric, Resource};
use hestia_proto::{ProviderSnapshot, Snapshot};

use crate::workspace::{Selection, Workspace};

/// The readings a job row shows, by key.
const CPU: &str = "cpu";
const MEMORY: &str = "memory";

/// One resource at work.
pub struct Active<'a> {
    /// The provider that owns it.
    pub provider: &'a ProviderSnapshot,
    /// The resource.
    pub resource: &'a Resource,
    /// Where it runs: the job's machine, else its parent's name.
    pub machine: Option<String>,
    /// Its CPU and memory readings, when its adapter gives them.
    pub cpu: Option<&'a Metric>,
    /// Its memory.
    pub memory: Option<&'a Metric>,
}

/// Every resource doing work, longest running first, those with no start time last.
#[must_use]
pub fn active(snapshot: &Snapshot) -> Vec<Active<'_>> {
    let mut found: Vec<Active<'_>> = snapshot
        .providers
        .iter()
        .flat_map(|provider| {
            provider.resources.iter().filter_map(move |resource| {
                let job = resource.job.as_ref()?;
                let parent = resource.parent.as_ref().and_then(|parent| provider.resources.iter().find(|each| &each.id == parent));
                let reading = |key: &str| provider.metrics.iter().find(|metric| metric.resource == resource.id && metric.key.0 == key);
                Some(Active {
                    provider,
                    resource,
                    machine: job.machine.clone().or_else(|| parent.map(|parent| parent.name.clone())),
                    cpu: reading(CPU),
                    memory: reading(MEMORY),
                })
            })
        })
        .collect();
    found.sort_by_key(|each| each.resource.job.as_ref().and_then(|job| job.started_ms).unwrap_or(i64::MAX));
    found
}

impl Workspace {
    /// Shows the Active jobs page.
    pub fn select_jobs(&mut self, cx: &mut Context<Self>) {
        self.selection = Selection::Jobs;
        self.notice = None;
        cx.notify();
    }

    /// How many resources are doing work now.
    #[must_use]
    pub fn jobs_running(&self) -> usize {
        self.snapshot.providers.iter().flat_map(|provider| &provider.resources).filter(|resource| resource.job.is_some()).count()
    }
}

#[cfg(test)]
mod tests {
    use hestia_core::{Health, Job, JobKind, MetricKey, ProviderInfo, ProviderKind, ResourceId, ResourceKind, Unit};

    use super::*;

    fn resource(local: &str, parent: Option<&str>, started_ms: Option<i64>) -> Resource {
        Resource {
            id: ResourceId::new("box", local),
            parent: parent.map(|parent| ResourceId::new("box", parent)),
            kind: ResourceKind::Container,
            name: local.to_owned(),
            health: Health::Healthy,
            properties: std::collections::BTreeMap::new(),
            brand: None,
            job: started_ms.map(|at| Job { kind: JobKind::Ci, started_ms: (at > 0).then_some(at), machine: None }),
        }
    }

    #[test]
    fn jobs_are_found_with_their_machine_and_readings_oldest_first() {
        let provider = ProviderSnapshot {
            info: ProviderInfo { id: "box".to_owned(), kind: ProviderKind::Compute, label: "Box".to_owned(), adapter: "host".to_owned(), brand: None },
            health: Health::Healthy,
            error: None,
            resources: vec![
                resource("host", None, None),
                resource("new", Some("host"), Some(2_000)),
                resource("old", Some("host"), Some(1_000)),
                resource("unknown", Some("host"), Some(0)),
            ],
            metrics: vec![Metric {
                resource: ResourceId::new("box", "old"),
                key: MetricKey(CPU.to_owned()),
                label: "CPU".to_owned(),
                value: 40.0,
                unit: Unit::Percent,
                max: None,
            }],
        };
        let snapshot = Snapshot { providers: vec![provider], ..Snapshot::default() };
        let found = active(&snapshot);
        let names: Vec<&str> = found.iter().map(|each| each.resource.name.as_str()).collect();
        assert_eq!(names, ["old", "new", "unknown"]);
        assert_eq!(found.first().and_then(|each| each.machine.as_deref()), Some("host"));
        assert_eq!(found.first().and_then(|each| each.cpu).map(|metric| metric.value), Some(40.0));
    }
}
