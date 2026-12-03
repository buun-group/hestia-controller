//! Pods: what the adapter reads of one, when it is in trouble, and when it runs a job (a GitHub runner or a Kubernetes
//! Job), with its usage from metrics-server.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::objects::Meta;

/// Labels the GitHub Actions Runner Controller puts on a runner pod start with this.
const RUNNER_LABEL: &str = "actions.github.com/";
/// The kind that owns a runner pod made by a runner scale set.
const RUNNER_OWNER: &str = "EphemeralRunner";
/// The kind that owns a Kubernetes Job's pod.
const JOB_OWNER: &str = "Job";
/// What [`Pod::job`] answers for a GitHub Actions runner.
pub const JOB_RUNNER: &str = "GitHub runner";
/// What [`Pod::job`] answers for a Kubernetes Job.
pub const JOB_KUBERNETES: &str = "Job";

/// A pod.
#[derive(Debug, Clone, Deserialize)]
pub struct Pod {
    /// Its metadata.
    pub metadata: Meta,
    /// Where it runs.
    #[serde(default)]
    pub spec: PodSpec,
    /// What it is.
    #[serde(default)]
    pub status: PodStatus,
}

/// Where a pod runs.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PodSpec {
    /// The node it was scheduled on.
    #[serde(default)]
    pub node_name: String,
}

/// A pod's status.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PodStatus {
    /// `Pending`, `Running`, `Succeeded`, `Failed`.
    #[serde(default)]
    pub phase: String,
    /// Its containers.
    #[serde(default)]
    pub container_statuses: Vec<ContainerStatus>,
    /// When it started, as RFC 3339.
    #[serde(default)]
    pub start_time: String,
}

/// One container of a pod.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContainerStatus {
    /// True when ready.
    #[serde(default)]
    pub ready: bool,
    /// Restarts so far.
    #[serde(default)]
    pub restart_count: u32,
    /// Its state; a waiting one says why, such as `CrashLoopBackOff`.
    #[serde(default)]
    pub state: BTreeMap<String, serde_json::Value>,
}

impl Pod {
    /// Why it is in trouble, or none when it is fine.
    #[must_use]
    pub fn trouble(&self) -> Option<String> {
        let waiting = self.status.container_statuses.iter().find_map(|container| {
            container.state.get("waiting").and_then(|waiting| waiting.get("reason")).and_then(serde_json::Value::as_str).map(str::to_owned)
        });
        match self.status.phase.as_str() {
            "Succeeded" => None,
            "Running" if self.status.container_statuses.iter().all(|container| container.ready) => None,
            "Failed" | "Pending" | "Unknown" => Some(waiting.unwrap_or_else(|| self.status.phase.clone())),
            _ => Some(waiting.unwrap_or_else(|| "NotReady".to_owned())),
        }
    }

    /// What kind of job it runs, while it is pending or running: a GitHub Actions runner (made by the Actions Runner
    /// Controller) or a Kubernetes Job; none for any other pod.
    #[must_use]
    pub fn job(&self) -> Option<&'static str> {
        if !matches!(self.status.phase.as_str(), "Pending" | "Running") {
            return None;
        }
        let runner =
            self.metadata.labels.keys().any(|key| key.starts_with(RUNNER_LABEL)) || self.metadata.owners.iter().any(|owner| owner.kind == RUNNER_OWNER);
        if runner {
            Some(JOB_RUNNER)
        } else if self.metadata.owners.iter().any(|owner| owner.kind == JOB_OWNER) {
            Some(JOB_KUBERNETES)
        } else {
            None
        }
    }

    /// True when the tree shows it: while it is in trouble or running a job.
    #[must_use]
    pub fn shown(&self) -> bool {
        self.trouble().is_some() || self.job().is_some()
    }

    /// Its own id: `pod/ns/name`.
    #[must_use]
    pub fn local(&self) -> String {
        format!("pod/{}/{}", self.metadata.namespace, self.metadata.name)
    }

    pub(crate) fn restarts(&self) -> u32 {
        self.status.container_statuses.iter().map(|container| container.restart_count).sum()
    }
}

/// A pod's usage, from metrics-server.
#[derive(Debug, Clone, Deserialize)]
pub struct PodUsage {
    /// Its metadata.
    pub metadata: Meta,
    /// Each container's CPU and memory now.
    #[serde(default)]
    pub containers: Vec<ContainerUsage>,
}

/// One container's usage.
#[derive(Debug, Clone, Deserialize)]
pub struct ContainerUsage {
    /// Its CPU and memory, as quantities.
    #[serde(default)]
    pub usage: BTreeMap<String, String>,
}
