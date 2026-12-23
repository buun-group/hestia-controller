//! The parts of Kubernetes API answers the adapter reads. Only the fields it uses are named; the rest are ignored.

use std::collections::BTreeMap;

use serde::Deserialize;

pub use crate::pod::{Pod, PodUsage};
pub use crate::runners::{Runner, RunnerSet};

/// The metadata every object has.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Meta {
    /// Its name.
    pub name: String,
    /// Its namespace, for a namespaced object.
    #[serde(default)]
    pub namespace: String,
    /// Its labels.
    #[serde(default)]
    pub labels: BTreeMap<String, String>,
    /// Its annotations.
    #[serde(default)]
    pub annotations: BTreeMap<String, String>,
    /// What owns it, such as the Job or the runner set that made a pod.
    #[serde(default, rename = "ownerReferences")]
    pub owners: Vec<Owner>,
}

/// An object's owner.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Owner {
    /// Such as `Job` or `EphemeralRunner`.
    #[serde(default)]
    pub kind: String,
}

/// A list answer: `{ "items": [...] }`.
#[derive(Debug, Deserialize)]
pub struct List<T> {
    /// The objects.
    pub items: Vec<T>,
}

/// A node.
#[derive(Debug, Clone, Deserialize)]
pub struct Node {
    /// Its metadata.
    pub metadata: Meta,
    /// What it should be.
    #[serde(default)]
    pub spec: NodeSpec,
    /// What it is.
    #[serde(default)]
    pub status: NodeStatus,
}

/// A node's spec.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct NodeSpec {
    /// True when cordoned.
    #[serde(default)]
    pub unschedulable: bool,
}

/// A node's status.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeStatus {
    /// `Ready`, `MemoryPressure` and the rest.
    #[serde(default)]
    pub conditions: Vec<Condition>,
    /// What it runs.
    #[serde(default)]
    pub node_info: NodeInfo,
    /// Its cores and memory, as Kubernetes quantities.
    #[serde(default)]
    pub capacity: BTreeMap<String, String>,
    /// Its addresses.
    #[serde(default)]
    pub addresses: Vec<Address>,
}

/// One condition.
#[derive(Debug, Clone, Deserialize)]
pub struct Condition {
    /// Such as `Ready`.
    #[serde(rename = "type")]
    pub kind: String,
    /// `True`, `False` or `Unknown`.
    pub status: String,
}

/// What a node runs.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeInfo {
    /// Such as `v1.31.4+k3s1`.
    #[serde(default)]
    pub kubelet_version: String,
    /// Such as `Ubuntu 24.04.1 LTS`.
    #[serde(default)]
    pub os_image: String,
}

/// One address.
#[derive(Debug, Clone, Deserialize)]
pub struct Address {
    /// Such as `InternalIP`.
    #[serde(rename = "type")]
    pub kind: String,
    /// The address.
    pub address: String,
}

/// A deployment, stateful set or daemon set.
#[derive(Debug, Clone, Deserialize)]
pub struct Workload {
    /// `Deployment`, `StatefulSet` or `DaemonSet`; set by the adapter, since list items leave it out.
    #[serde(default)]
    pub kind: String,
    /// Its metadata.
    pub metadata: Meta,
    /// What it should be.
    #[serde(default)]
    pub spec: WorkloadSpec,
    /// What it is.
    #[serde(default)]
    pub status: WorkloadStatus,
}

/// A workload's spec.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct WorkloadSpec {
    /// Pods wanted; none for a daemon set.
    pub replicas: Option<u32>,
    /// How a deployment replaces its pods.
    #[serde(default)]
    pub strategy: Strategy,
}

/// How a deployment replaces its pods.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Strategy {
    /// `RollingUpdate`, or `Recreate`, which stops every pod before starting one.
    #[serde(rename = "type")]
    pub kind: String,
    /// The rolling update's limits.
    pub rolling_update: Option<RollingUpdate>,
}

/// A rolling update's limits.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RollingUpdate {
    /// The pods that may be missing meanwhile, as a count or a percentage.
    pub max_unavailable: Option<serde_json::Value>,
}

/// A workload's status.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkloadStatus {
    /// Ready pods of a deployment or stateful set.
    pub ready_replicas: Option<u32>,
    /// Ready pods of a daemon set.
    pub number_ready: Option<u32>,
    /// Pods a daemon set wants.
    pub desired_number_scheduled: Option<u32>,
}

impl Workload {
    /// Whether replacing its pods is known to keep some serving throughout: a deployment with more than one pod, all
    /// ready, that never takes the last away. A stateful set waits for each pod in turn and a daemon set has one a
    /// node, so neither counts.
    #[must_use]
    pub fn keeps_serving(&self) -> bool {
        let (wanted, ready) = self.counts();
        if self.kind != "Deployment" || wanted < 2 || ready < wanted || self.spec.strategy.kind != "RollingUpdate" {
            return false;
        }
        let limit = self.spec.strategy.rolling_update.as_ref().and_then(|update| update.max_unavailable.as_ref());
        match limit {
            // The API fills this in, so its absence says nothing about the limit.
            None => false,
            Some(serde_json::Value::Number(count)) => count.as_u64().is_some_and(|count| count < u64::from(wanted)),
            Some(value) => {
                value.as_str().and_then(|text| text.strip_suffix('%')).and_then(|text| text.parse::<u32>().ok()).is_some_and(|percent| percent < 100)
            }
        }
    }

    /// Pods wanted and pods ready.
    #[must_use]
    pub fn counts(&self) -> (u32, u32) {
        if self.kind == "DaemonSet" {
            (self.status.desired_number_scheduled.unwrap_or_default(), self.status.number_ready.unwrap_or_default())
        } else {
            (self.spec.replicas.unwrap_or(1), self.status.ready_replicas.unwrap_or_default())
        }
    }

    /// Its own id: `deploy/ns/name`, `sts/ns/name`, `ds/ns/name`.
    #[must_use]
    pub fn local(&self) -> String {
        format!("{}/{}/{}", short(&self.kind), self.metadata.namespace, self.metadata.name)
    }

    /// Its API path, for a patch: `/apis/apps/v1/namespaces/ns/deployments/name`.
    #[must_use]
    pub fn path(&self) -> String {
        let plural = match self.kind.as_str() {
            "StatefulSet" => "statefulsets",
            "DaemonSet" => "daemonsets",
            _ => "deployments",
        };
        format!("/apis/apps/v1/namespaces/{}/{plural}/{}", self.metadata.namespace, self.metadata.name)
    }
}

fn short(kind: &str) -> &'static str {
    match kind {
        "StatefulSet" => "sts",
        "DaemonSet" => "ds",
        _ => "deploy",
    }
}

/// A node's usage, from metrics-server.
#[derive(Debug, Clone, Deserialize)]
pub struct NodeUsage {
    /// Its metadata.
    pub metadata: Meta,
    /// Its CPU and memory now, as quantities.
    #[serde(default)]
    pub usage: BTreeMap<String, String>,
}

/// One poll of the cluster.
#[derive(Debug, Clone, Default)]
pub struct Cluster {
    /// The words the UI shows for it.
    pub label: String,
    /// Its nodes.
    pub nodes: Vec<Node>,
    /// Its workloads, every kind.
    pub workloads: Vec<Workload>,
    /// Its pods.
    pub pods: Vec<Pod>,
    /// Node usage, when metrics-server answers.
    pub usage: Vec<NodeUsage>,
    /// Pod usage, when metrics-server answers.
    pub pod_usage: Vec<PodUsage>,
    /// ARC's runner scale sets, when it runs here.
    pub runner_sets: Vec<RunnerSet>,
    /// ARC's ephemeral runners, when it runs here.
    pub runners: Vec<Runner>,
}

impl Node {
    pub(crate) fn ready(&self) -> bool {
        self.status.conditions.iter().any(|condition| condition.kind == "Ready" && condition.status == "True")
    }
}
