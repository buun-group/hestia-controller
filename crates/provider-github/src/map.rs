//! GitHub's runner list turned into Hestia's model. Pure: tested against a recorded answer. The tree is one pool, the
//! organisation or repository, with its self-hosted runners under it.

use hestia_core::{ActionId, ActionSpec, Health, Job, JobKind, Metric, MetricKey, Resource, ResourceId, ResourceKind, Unit};
use serde::Deserialize;

/// The pool's own id.
pub const POOL: &str = "pool";

/// The answer to `GET /orgs/{org}/actions/runners`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Runners {
    /// Every runner on this page.
    #[serde(default)]
    pub runners: Vec<Runner>,
}

/// One self-hosted runner.
#[derive(Debug, Clone, Deserialize)]
pub struct Runner {
    /// GitHub's id for it.
    pub id: u64,
    /// Its name.
    pub name: String,
    /// Such as `Linux`.
    #[serde(default)]
    pub os: String,
    /// `online` or `offline`.
    #[serde(default)]
    pub status: String,
    /// True while it runs a job.
    #[serde(default)]
    pub busy: bool,
    /// Its labels.
    #[serde(default)]
    pub labels: Vec<Label>,
}

/// A runner label.
#[derive(Debug, Clone, Deserialize)]
pub struct Label {
    /// Such as `self-hosted`.
    pub name: String,
}

impl Runner {
    fn online(&self) -> bool {
        self.status == "online"
    }

    /// Its own id: `runner/<github id>`.
    #[must_use]
    pub fn local(&self) -> String {
        format!("runner/{}", self.id)
    }
}

fn count(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

/// The pool, then each runner.
#[must_use]
pub fn resources(provider: &str, scope: &str, runners: &[Runner]) -> Vec<Resource> {
    let online = runners.iter().filter(|runner| runner.online()).count();
    let health = match (runners.len(), online) {
        (0, _) => Health::Unknown,
        (_, 0) => Health::Down,
        (all, up) if up < all => Health::Degraded,
        _ => Health::Healthy,
    };
    let mut out = vec![Resource {
        id: ResourceId::new(provider, POOL),
        parent: None,
        kind: ResourceKind::Pool,
        name: scope.to_owned(),
        health,
        properties: [("Runners".to_owned(), runners.len().to_string()), ("Online".to_owned(), online.to_string())].into_iter().collect(),
        brand: None,
        job: None,
    }];
    for runner in runners {
        let labels: Vec<&str> = runner.labels.iter().map(|label| label.name.as_str()).collect();
        let state = match (runner.online(), runner.busy) {
            (false, _) => "Offline",
            (true, true) => "Running a job",
            (true, false) => "Idle",
        };
        out.push(Resource {
            id: ResourceId::new(provider, &runner.local()),
            parent: Some(ResourceId::new(provider, POOL)),
            kind: ResourceKind::Runner,
            name: runner.name.clone(),
            health: if runner.online() { Health::Healthy } else { Health::Down },
            properties: [("State".to_owned(), state.to_owned()), ("OS".to_owned(), runner.os.clone()), ("Labels".to_owned(), labels.join(", "))]
                .into_iter()
                .collect(),
            brand: None,
            job: (runner.online() && runner.busy).then_some(Job { kind: JobKind::Ci, started_ms: None, machine: None }),
        });
    }
    out
}

/// Runners online and busy, for the pool.
#[must_use]
pub fn metrics(provider: &str, runners: &[Runner]) -> Vec<Metric> {
    let total = Some(count(runners.len()));
    let reading = |key: &str, label: &str, value: usize| Metric {
        resource: ResourceId::new(provider, POOL),
        key: MetricKey(key.to_owned()),
        label: label.to_owned(),
        value: count(value),
        unit: Unit::Count,
        max: total,
    };
    vec![
        reading("online", "Online", runners.iter().filter(|runner| runner.online()).count()),
        reading("busy", "Running jobs", runners.iter().filter(|runner| runner.busy).count()),
    ]
}

/// The runner `local` names, with what can be done to it now: an offline runner can be removed from GitHub.
#[must_use]
pub fn actions<'a>(runners: &'a [Runner], local: &str) -> Option<(&'a Runner, Vec<ActionSpec>)> {
    let runner = runners.iter().find(|runner| runner.local() == local)?;
    let specs = if runner.online() {
        Vec::new()
    } else {
        vec![ActionSpec {
            id: ActionId("remove".to_owned()),
            label: "Remove".to_owned(),
            description: "Removes the runner from GitHub. Its machine must register again to come back.".to_owned(),
            destructive: true,
        }]
    };
    Some((runner, specs))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECORDED: &str = r#"{"total_count":3,"runners":[
        {"id":11,"name":"k3s-runner-a","os":"Linux","status":"online","busy":true,"labels":[{"name":"self-hosted"},{"name":"linux"}]},
        {"id":12,"name":"k3s-runner-b","os":"Linux","status":"online","busy":false,"labels":[]},
        {"id":13,"name":"old-mac","os":"macOS","status":"offline","busy":false,"labels":[]}]}"#;

    #[test]
    fn a_pool_with_an_offline_runner_is_degraded() -> Result<(), serde_json::Error> {
        let runners = serde_json::from_str::<Runners>(RECORDED)?.runners;
        let resources = resources("gh", "buun-group", &runners);
        assert_eq!(resources.first().map(|resource| resource.health), Some(Health::Degraded));
        assert_eq!(resources.len(), 4);
        let busy = metrics("gh", &runners).into_iter().find(|metric| metric.key.0 == "busy").map(|metric| metric.value);
        assert_eq!(busy, Some(1.0));
        Ok(())
    }

    #[test]
    fn only_an_offline_runner_can_be_removed() -> Result<(), serde_json::Error> {
        let runners = serde_json::from_str::<Runners>(RECORDED)?.runners;
        assert_eq!(actions(&runners, "runner/11").map(|(_, specs)| specs.len()), Some(0));
        assert_eq!(actions(&runners, "runner/13").map(|(_, specs)| specs.len()), Some(1));
        assert!(actions(&runners, "runner/99").is_none());
        Ok(())
    }
}
