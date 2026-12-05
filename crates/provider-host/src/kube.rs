//! The Kubernetes a machine runs (k3s on it, or in one of its WSL distributions), read with its own `kubectl` over the
//! same login and shown under the machine, so connecting the machine is enough. The Kubernetes adapter maps it, as a
//! Kubernetes connection would; every id gets the `k8s/` prefix so it never meets the machine's own.

use hestia_core::{Metric, Resource, ResourceId};
use hestia_provider_kubernetes::read;

use crate::map::HOST;
use crate::parse::Reading;

/// What the cluster's ids start with, under the machine.
const PREFIX: &str = "k8s/";
/// How a k3s kubelet's version marks it.
const K3S_MARK: &str = "k3s";
/// The cluster's name when it is k3s.
const K3S_NAME: &str = "k3s";
/// The cluster's name otherwise.
const KUBERNETES_NAME: &str = "Kubernetes";
/// The logo the cluster shows.
const KUBERNETES_BRAND: &str = "kubernetes";

/// The cluster's own id `local` under the machine: `k8s/<local>`.
fn moved(provider: &str, id: &ResourceId) -> ResourceId {
    let local = id.as_str().split_once(ResourceId::SEPARATOR).map_or("", |(_, local)| local);
    ResourceId::new(provider, &format!("{PREFIX}{local}"))
}

fn name(reading: &Reading) -> &'static str {
    if read::version(&reading.kube).contains(K3S_MARK) { K3S_NAME } else { KUBERNETES_NAME }
}

/// The script's `@@kube-*` sections, given how to read one: what `kubectl` answered, and the WSL distribution it ran in.
pub fn answers<'a>(lines: &impl Fn(&str) -> Vec<&'a str>) -> (read::Answers, String) {
    let joined = |name: &str| lines(name).join("\n");
    let answers = read::Answers {
        nodes: joined("kube-nodes"),
        workloads: joined("kube-workloads"),
        pods: joined("kube-pods"),
        sets: joined("kube-sets"),
        runners: joined("kube-runners"),
        node_usage: joined("kube-node-usage"),
        pod_usage: joined("kube-pod-usage"),
    };
    (answers, lines("kube-distro").first().map(|line| line.trim().to_owned()).unwrap_or_default())
}

/// The cluster's resources, its root under the WSL distribution it runs in (or the machine).
#[must_use]
pub fn resources(provider: &str, reading: &Reading) -> Vec<Resource> {
    if !reading.kube.found() {
        return Vec::new();
    }
    let home = if reading.kube_distro.is_empty() { HOST.to_owned() } else { format!("wsl/{}", reading.kube_distro) };
    read::resources(provider, name(reading), &reading.kube)
        .into_iter()
        .map(|mut resource| {
            resource.id = moved(provider, &resource.id);
            resource.parent = Some(resource.parent.map_or_else(|| ResourceId::new(provider, &home), |parent| moved(provider, &parent)));
            if resource.kind == hestia_core::ResourceKind::Cluster {
                resource.brand = Some(KUBERNETES_BRAND.to_owned());
            }
            resource
        })
        .collect()
}

/// The cluster's readings.
#[must_use]
pub fn metrics(provider: &str, reading: &Reading) -> Vec<Metric> {
    if !reading.kube.found() {
        return Vec::new();
    }
    read::metrics(provider, name(reading), &reading.kube)
        .into_iter()
        .map(|mut metric| {
            metric.resource = moved(provider, &metric.resource);
            metric
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_k3s_in_wsl_shows_under_its_distribution() {
        let mut reading = Reading { kube_distro: "Ubuntu".to_owned(), ..Reading::default() };
        reading.kube.nodes = r#"{"items":[{"metadata":{"name":"desk"},"status":{"conditions":[{"type":"Ready","status":"True"}],"nodeInfo":{"kubeletVersion":"v1.37.2+k3s1"}}}]}"#.to_owned();
        let found = resources("pc", &reading);
        let root = found.iter().find(|resource| resource.kind == hestia_core::ResourceKind::Cluster);
        assert_eq!(
            root.map(|root| (root.name.as_str(), root.id.as_str(), root.parent.clone())),
            Some(("k3s", "pc:k8s/cluster", Some(ResourceId::new("pc", "wsl/Ubuntu"))))
        );
        let node = found.iter().find(|resource| resource.name == "desk");
        assert_eq!(node.and_then(|node| node.parent.clone()), Some(ResourceId::new("pc", "k8s/cluster")));
        assert_eq!(resources("pc", &Reading::default()).len(), 0);
    }

    #[test]
    fn the_scripts_kube_sections_become_a_cluster_with_its_runner_pools() {
        let output = [
            "@@kube-distro",
            "Ubuntu",
            "@@kube-nodes",
            r#"{"items":[{"metadata":{"name":"desk"},"status":{"conditions":[{"type":"Ready","status":"True"}],"nodeInfo":{"kubeletVersion":"v1.37.2+k3s1"}}}]}"#,
            "@@kube-workloads",
            "{",
            r#"  "items": [{"kind":"Deployment","metadata":{"name":"coredns","namespace":"kube-system"},"spec":{"replicas":1},"status":{"readyReplicas":1}}]"#,
            "}",
            "@@kube-sets",
            r#"{"items":[{"metadata":{"name":"buun-group","namespace":"arc-runners"},"spec":{"githubConfigUrl":"https://github.com/buun-group","minRunners":0,"maxRunners":6}}]}"#,
            "@@end",
        ]
        .join("\r\n");
        let reading = crate::parse::reading(&output);
        let found = resources("pc", &reading);
        let pool = found.iter().find(|resource| resource.id == ResourceId::new("pc", "k8s/runners/arc-runners/buun-group"));
        assert_eq!(pool.and_then(|pool| pool.brand.as_deref()), Some("github"));
        assert!(found.iter().any(|resource| resource.name == "coredns"));
        assert!(found.iter().any(|resource| resource.parent == Some(ResourceId::new("pc", "wsl/Ubuntu"))));
    }
}
