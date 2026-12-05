//! A cluster read without the API client: from the `kubectl get ... -o json` answers another adapter collected, such as
//! the host adapter finding k3s on a machine it already reaches. The same mapping as a Kubernetes connection, read only.

use hestia_core::{Metric, Resource};
use serde::de::DeserializeOwned;

use crate::objects::{Cluster, List};

/// The JSON answers, each as `kubectl get -o json` (or `kubectl get --raw` for metrics-server) prints it; empty for one
/// not read. Every list is optional: one that does not parse reads as empty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Answers {
    /// `kubectl get nodes -o json`.
    pub nodes: String,
    /// `kubectl get deployments,statefulsets,daemonsets -A -o json`.
    pub workloads: String,
    /// `kubectl get pods -A -o json`.
    pub pods: String,
    /// `kubectl get autoscalingrunnersets.actions.github.com -A -o json`.
    pub sets: String,
    /// `kubectl get ephemeralrunners.actions.github.com -A -o json`.
    pub runners: String,
    /// `kubectl get --raw /apis/metrics.k8s.io/v1beta1/nodes`.
    pub node_usage: String,
    /// `kubectl get --raw /apis/metrics.k8s.io/v1beta1/pods`.
    pub pod_usage: String,
}

impl Answers {
    /// True when a cluster answered: its nodes came back.
    #[must_use]
    pub fn found(&self) -> bool {
        !self.nodes.trim().is_empty()
    }

    fn cluster(&self, label: &str) -> Cluster {
        Cluster {
            label: label.to_owned(),
            nodes: items(&self.nodes),
            workloads: items(&self.workloads),
            pods: items(&self.pods),
            usage: items(&self.node_usage),
            pod_usage: items(&self.pod_usage),
            runner_sets: items(&self.sets),
            runners: items(&self.runners),
        }
    }
}

fn items<T: DeserializeOwned>(json: &str) -> Vec<T> {
    serde_json::from_str::<List<T>>(json).map(|list| list.items).unwrap_or_default()
}

/// The cluster's resources, as a Kubernetes connection shows them, under `provider` and named `label`.
#[must_use]
pub fn resources(provider: &str, label: &str, answers: &Answers) -> Vec<Resource> {
    crate::map::resources(provider, &answers.cluster(label))
}

/// The cluster's readings, as a Kubernetes connection reads them.
#[must_use]
pub fn metrics(provider: &str, label: &str, answers: &Answers) -> Vec<Metric> {
    crate::metrics::metrics(provider, &answers.cluster(label))
}

/// The cluster's version, from its first node's kubelet, such as `v1.37.2+k3s1`.
#[must_use]
pub fn version(answers: &Answers) -> String {
    items::<crate::objects::Node>(&answers.nodes).first().map(|node| node.status.node_info.kubelet_version.clone()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kubectl_answers_read_as_a_cluster() {
        let answers = Answers {
            nodes: r#"{"kind":"List","items":[{"metadata":{"name":"desk"},"status":{"conditions":[{"type":"Ready","status":"True"}],"nodeInfo":{"kubeletVersion":"v1.37.2+k3s1"}}}]}"#.to_owned(),
            workloads: r#"{"items":[{"kind":"Deployment","metadata":{"name":"coredns","namespace":"kube-system"},"spec":{"replicas":1},"status":{"readyReplicas":1}}]}"#.to_owned(),
            ..Answers::default()
        };
        assert!(answers.found());
        assert_eq!(version(&answers), "v1.37.2+k3s1");
        let found = resources("pc", "k3s", &answers);
        assert!(found.iter().any(|resource| resource.name == "desk"));
        assert!(found.iter().any(|resource| resource.name == "coredns"));
        assert!(!Answers::default().found());
    }
}
