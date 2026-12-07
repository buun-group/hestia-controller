//! GitHub's Actions Runner Controller (ARC): its runner scale sets (a pool of runners for one organisation or
//! repository) and its ephemeral runners (one runner, one job). Read so a pool shows as itself, with its runners under
//! it, and so a runner waiting for a job is not counted as running one. Both lists are optional: a cluster without ARC,
//! or an account that cannot read them, answers none.

use serde::Deserialize;

use crate::objects::{Cluster, Meta};
use crate::pod::Pod;

/// Where ARC's runner scale sets are listed.
pub const SETS_PATH: &str = "/apis/actions.github.com/v1alpha1/autoscalingrunnersets";
/// Where ARC's ephemeral runners are listed.
pub const RUNNERS_PATH: &str = "/apis/actions.github.com/v1alpha1/ephemeralrunners";
/// The label ARC puts on a runner pod naming its scale set.
const SET_LABEL: &str = "actions.github.com/scale-set-name";
/// The address an organisation's or repository's settings URL starts with.
const GITHUB_URL: &str = "https://github.com/";

/// A runner scale set: one pool.
#[derive(Debug, Clone, Deserialize)]
pub struct RunnerSet {
    /// Its metadata.
    pub metadata: Meta,
    /// What it should be.
    #[serde(default)]
    pub spec: RunnerSetSpec,
    /// What it is.
    #[serde(default)]
    pub status: RunnerSetStatus,
}

/// A scale set's spec.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunnerSetSpec {
    /// The organisation or repository it serves, such as `https://github.com/buun-group`.
    #[serde(default)]
    pub github_config_url: String,
    /// Its name in GitHub, which jobs can name.
    #[serde(default)]
    pub runner_scale_set_name: String,
    /// The runner group in GitHub.
    #[serde(default)]
    pub runner_group: String,
    /// Runners kept waiting with no job.
    pub min_runners: Option<u32>,
    /// The most runners at once.
    pub max_runners: Option<u32>,
    /// The labels jobs ask for, beside its name.
    #[serde(default, alias = "scaleSetLabels")]
    pub runner_scale_set_labels: Vec<String>,
}

/// A scale set's status.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(clippy::struct_field_names, reason = "the names are ARC's own, as its API spells them")]
pub struct RunnerSetStatus {
    /// Runners that exist now.
    #[serde(default)]
    pub current_runners: u32,
    /// Runners still starting.
    #[serde(default)]
    pub pending_ephemeral_runners: u32,
    /// Runners that failed.
    #[serde(default)]
    pub failed_ephemeral_runners: u32,
}

/// One ephemeral runner: the object ARC makes a runner pod for, carrying the job GitHub gave it.
#[derive(Debug, Clone, Deserialize)]
pub struct Runner {
    /// Its metadata; its pod has the same name.
    pub metadata: Meta,
    /// What it is.
    #[serde(default)]
    pub status: RunnerStatus,
}

/// An ephemeral runner's status.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunnerStatus {
    /// The repository whose job it runs, such as `buun-group/hestia-controller`; empty while it waits for one.
    #[serde(default)]
    pub job_repository_name: String,
    /// The job's name as the workflow shows it.
    #[serde(default)]
    pub job_display_name: String,
}

impl RunnerSet {
    /// Its own id: `runners/ns/name`.
    #[must_use]
    pub fn local(&self) -> String {
        format!("runners/{}/{}", self.metadata.namespace, self.metadata.name)
    }

    /// The name GitHub knows it by, else its object's name.
    #[must_use]
    pub fn name(&self) -> &str {
        if self.spec.runner_scale_set_name.is_empty() { &self.metadata.name } else { &self.spec.runner_scale_set_name }
    }

    /// The organisation or repository it serves, without the address: `buun-group`.
    #[must_use]
    pub fn owner(&self) -> &str {
        self.spec.github_config_url.strip_prefix(GITHUB_URL).unwrap_or(&self.spec.github_config_url).trim_end_matches('/')
    }

    /// Runners busy with a job, from the runners themselves.
    #[must_use]
    pub fn busy(&self, cluster: &Cluster) -> usize {
        cluster.runners.iter().filter(|runner| self.owns(&runner.metadata) && !runner.status.job_repository_name.is_empty()).count()
    }

    /// True when `meta` (a runner's or a pod's) belongs to this pool.
    #[must_use]
    pub fn owns(&self, meta: &Meta) -> bool {
        meta.namespace == self.metadata.namespace && meta.labels.get(SET_LABEL).is_some_and(|set| set == self.name() || set == &self.metadata.name)
    }

    /// Its facts for the details card.
    #[must_use]
    pub fn facts(&self, cluster: &Cluster) -> Vec<(&'static str, String)> {
        let range = match (self.spec.min_runners, self.spec.max_runners) {
            (Some(min), Some(max)) => format!("{min} to {max}"),
            (None, Some(max)) => format!("up to {max}"),
            _ => String::new(),
        };
        let mut labels = vec![self.name().to_owned()];
        labels.extend(self.spec.runner_scale_set_labels.iter().filter(|label| label.as_str() != self.name()).cloned());
        vec![
            ("Organisation", self.owner().to_owned()),
            ("Labels", labels.join(", ")),
            ("Runner group", self.spec.runner_group.clone()),
            ("Runners", range),
            ("Runners now", self.status.current_runners.to_string()),
            ("Busy", self.busy(cluster).to_string()),
            ("Starting", self.status.pending_ephemeral_runners.to_string()),
            ("Failed", if self.status.failed_ephemeral_runners > 0 { self.status.failed_ephemeral_runners.to_string() } else { String::new() }),
        ]
    }
}

impl Cluster {
    /// The ephemeral runner behind `pod`, when ARC made it.
    #[must_use]
    pub fn runner(&self, pod: &Pod) -> Option<&Runner> {
        self.runners.iter().find(|runner| runner.metadata.name == pod.metadata.name && runner.metadata.namespace == pod.metadata.namespace)
    }

    /// What job `pod` runs (see [`Pod::job`]), except a runner pod whose runner is still waiting for one.
    #[must_use]
    pub fn job(&self, pod: &Pod) -> Option<&'static str> {
        let waiting = self.runner(pod).is_some_and(|runner| runner.status.job_repository_name.is_empty());
        pod.job().filter(|_| !waiting)
    }

    /// True when the tree shows `pod`: while it is in trouble or running a job.
    #[must_use]
    pub fn shown(&self, pod: &Pod) -> bool {
        pod.trouble().is_some() || self.job(pod).is_some()
    }

    /// The pool `pod` belongs to, when ARC made it.
    #[must_use]
    pub fn pool(&self, pod: &Pod) -> Option<&RunnerSet> {
        self.runner_sets.iter().find(|set| set.owns(&pod.metadata))
    }
}
