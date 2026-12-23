//! A Kubernetes cluster's API answers turned into Hestia's model. Pure: no I/O, so every rule here is tested against
//! recorded answers. The tree is the cluster, its nodes, and its namespaces with their workloads; a pod shows only
//! while it is in trouble or running a job (a GitHub runner, a Kubernetes Job), so a healthy cluster stays short and
//! a busy one shows its work.

use std::collections::BTreeSet;

use hestia_core::{ActionId, ActionSpec, Health, Job, JobKind, Resource, ResourceId, ResourceKind, rfc3339_ms};

use crate::objects::{Cluster, Pod, Workload};
use crate::pod::JOB_RUNNER;

/// The logo a runner pod shows.
const GITHUB_BRAND: &str = "github";

/// The root resource's own id.
pub const CLUSTER: &str = "cluster";
/// The annotation a stopped workload keeps its replica count in, so Start brings back as many as there were.
pub const REPLICAS_ANNOTATION: &str = "hestia.buungroup.com/replicas";
/// The extended resource a node's NVIDIA GPUs show under.
pub const GPU_RESOURCE: &str = "nvidia.com/gpu";
/// The namespace the cluster itself runs in: DNS, networking and storage. Restarting one of those can stop the rest.
const SYSTEM_NAMESPACE: &str = "kube-system";
fn workload_health(workload: &Workload) -> Health {
    match workload.counts() {
        (0, _) => Health::Stopped,
        (wanted, ready) if ready >= wanted => Health::Healthy,
        (_, 0) => Health::Down,
        _ => Health::Degraded,
    }
}

fn pod_health(pod: &Pod) -> Health {
    match (pod.trouble(), pod.status.phase.as_str()) {
        (None, _) => Health::Healthy,
        (Some(_), "Pending") => Health::Degraded,
        (Some(_), _) => Health::Down,
    }
}

fn worst(healths: impl Iterator<Item = Health>) -> Health {
    healths.fold(Health::Healthy, |worst, health| match (worst, health) {
        (Health::Down, _) | (_, Health::Down) => Health::Down,
        (Health::Degraded, _) | (_, Health::Degraded) => Health::Degraded,
        _ => Health::Healthy,
    })
}

fn resource(provider: &str, local: &str, parent: Option<&str>, kind: ResourceKind, name: &str, health: Health, facts: &[(&str, String)]) -> Resource {
    Resource {
        id: ResourceId::new(provider, local),
        parent: parent.map(|parent| ResourceId::new(provider, parent)),
        kind,
        name: name.to_owned(),
        health,
        properties: facts.iter().filter(|(_, value)| !value.is_empty()).map(|(label, value)| ((*label).to_owned(), value.clone())).collect(),
        brand: None,
        job: None,
    }
}

/// Every resource, parents first: the cluster, its nodes, then each namespace with its workloads, and its pods in
/// trouble or running a job.
#[must_use]
pub fn resources(provider: &str, cluster: &Cluster) -> Vec<Resource> {
    let shown: Vec<&Pod> = cluster.pods.iter().filter(|pod| cluster.shown(pod)).collect();
    let jobs = cluster.pods.iter().filter(|pod| cluster.job(pod).is_some()).count();
    let node_health = cluster.nodes.iter().map(|node| if node.ready() { Health::Healthy } else { Health::Down });
    let overall = worst(node_health.chain(cluster.workloads.iter().map(workload_health).filter(|health| *health != Health::Stopped)));
    let version = cluster.nodes.first().map(|node| node.status.node_info.kubelet_version.clone()).unwrap_or_default();
    let mut out = vec![resource(
        provider,
        CLUSTER,
        None,
        ResourceKind::Cluster,
        &cluster.label,
        overall,
        &[("Version", version), ("Nodes", cluster.nodes.len().to_string()), ("Jobs running", jobs.to_string())],
    )];

    for node in &cluster.nodes {
        let roles: Vec<&str> = node.metadata.labels.keys().filter_map(|key| key.strip_prefix("node-role.kubernetes.io/")).collect();
        let address = node.status.addresses.iter().find(|address| address.kind == "InternalIP").map(|address| address.address.clone()).unwrap_or_default();
        let health = if !node.ready() {
            Health::Down
        } else if node.spec.unschedulable {
            Health::Degraded
        } else {
            Health::Healthy
        };
        out.push(resource(
            provider,
            &format!("node/{}", node.metadata.name),
            Some(CLUSTER),
            ResourceKind::Host,
            &node.metadata.name,
            health,
            &[
                ("Roles", roles.join(", ")),
                ("Kubelet", node.status.node_info.kubelet_version.clone()),
                ("OS", node.status.node_info.os_image.clone()),
                ("IP address", address),
                ("Scheduling", if node.spec.unschedulable { "Cordoned" } else { "Open" }.to_owned()),
                ("CPU cores", node.status.capacity.get("cpu").cloned().unwrap_or_default()),
                ("GPUs", node.status.capacity.get(GPU_RESOURCE).cloned().unwrap_or_default()),
            ],
        ));
    }

    let namespaces: BTreeSet<&str> = cluster
        .workloads
        .iter()
        .map(|workload| workload.metadata.namespace.as_str())
        .chain(shown.iter().map(|pod| pod.metadata.namespace.as_str()))
        .chain(cluster.runner_sets.iter().map(|set| set.metadata.namespace.as_str()))
        .collect();
    for namespace in namespaces {
        let workloads: Vec<&Workload> = cluster.workloads.iter().filter(|workload| workload.metadata.namespace == namespace).collect();
        let pods: Vec<&&Pod> = shown.iter().filter(|pod| pod.metadata.namespace == namespace).collect();
        let health = worst(
            workloads
                .iter()
                .map(|workload| workload_health(workload))
                .filter(|health| *health != Health::Stopped)
                .chain(pods.iter().map(|pod| pod_health(pod))),
        );
        let local = format!("ns/{namespace}");
        out.push(resource(provider, &local, Some(CLUSTER), ResourceKind::Namespace, namespace, health, &[("Workloads", workloads.len().to_string())]));
        for workload in workloads {
            let (wanted, ready) = workload.counts();
            out.push(resource(
                provider,
                &workload.local(),
                Some(&local),
                ResourceKind::Workload,
                &workload.metadata.name,
                workload_health(workload),
                &[("Type", workload.kind.clone()), ("Namespace", namespace.to_owned()), ("Pods ready", format!("{ready} of {wanted}"))],
            ));
        }
        for set in cluster.runner_sets.iter().filter(|set| set.metadata.namespace == namespace) {
            let health = if set.status.failed_ephemeral_runners > 0 { Health::Degraded } else { Health::Healthy };
            let mut row = resource(provider, &set.local(), Some(&local), ResourceKind::Pool, set.name(), health, &set.facts(cluster));
            row.brand = Some(GITHUB_BRAND.to_owned());
            out.push(row);
        }
        for pod in pods {
            let parent = cluster.pool(pod).map_or_else(|| local.clone(), crate::runners::RunnerSet::local);
            out.push(pod_row(provider, cluster, pod, &parent));
        }
    }
    out
}

/// A pod the tree shows, under its pool or its namespace, with its job when it runs one.
fn pod_row(provider: &str, cluster: &Cluster, pod: &Pod, parent: &str) -> Resource {
    let runner = cluster.runner(pod).map(|runner| &runner.status);
    let mut row = resource(
        provider,
        &pod.local(),
        Some(parent),
        ResourceKind::Pod,
        &pod.metadata.name,
        pod_health(pod),
        &[
            ("Running", cluster.job(pod).unwrap_or_default().to_owned()),
            ("Job", runner.map(|status| status.job_display_name.clone()).unwrap_or_default()),
            ("Repository", runner.map(|status| status.job_repository_name.clone()).unwrap_or_default()),
            ("Phase", pod.status.phase.clone()),
            ("Node", pod.spec.node_name.clone()),
            ("Started", pod.status.start_time.clone()),
            ("Reason", pod.trouble().unwrap_or_default()),
            ("Restarts", pod.restarts().to_string()),
        ],
    );
    if let Some(what) = cluster.job(pod) {
        let kind = if what == JOB_RUNNER { JobKind::Ci } else { JobKind::Batch };
        let machine = Some(pod.spec.node_name.clone()).filter(|node| !node.is_empty());
        row.job = Some(Job { kind, started_ms: rfc3339_ms(&pod.status.start_time), machine });
        row.brand = (kind == JobKind::Ci).then(|| GITHUB_BRAND.to_owned());
    }
    row
}

/// What can be done to a resource now.
pub enum Act {
    /// Rolling restart of a workload.
    Restart(Workload),
    /// Scale a workload to zero, keeping its count.
    Stop(Workload),
    /// Scale a stopped workload back up.
    Start(Workload),
    /// Delete a pod; its controller makes a new one.
    DeletePod(Pod),
    /// Stop scheduling new pods on a node.
    Cordon(String),
    /// Allow scheduling on a node again.
    Uncordon(String),
}

/// The actions `local` offers now, with what each does.
#[must_use]
pub fn actions(cluster: &Cluster, local: &str) -> Vec<(ActionSpec, Act)> {
    let spec = |id: &str, label: &str, description: &str, destructive: bool| ActionSpec {
        id: ActionId(id.to_owned()),
        label: label.to_owned(),
        description: description.to_owned(),
        destructive,
    };
    if let Some(workload) = cluster.workloads.iter().find(|workload| workload.local() == local) {
        let (wanted, _) = workload.counts();
        let safe = workload.keeps_serving() && workload.metadata.namespace != SYSTEM_NAMESPACE;
        let what = if safe {
            "Replaces its pods a few at a time, so it keeps serving."
        } else {
            "Replaces its pods. It can stop serving until the new ones are ready."
        };
        let restart = (spec("restart", "Restart", what, !safe), Act::Restart(workload.clone()));
        return match (workload.kind.as_str(), wanted) {
            ("DaemonSet", _) => vec![restart],
            (_, 0) => vec![(spec("start", "Start", "Scales it back to the pods it had before it was stopped.", false), Act::Start(workload.clone()))],
            _ => vec![restart, (spec("stop", "Stop", "Scales it to zero pods. It stops serving until started again.", true), Act::Stop(workload.clone()))],
        };
    }
    if let Some(pod) = cluster.pods.iter().find(|pod| pod.local() == local) {
        return vec![(spec("delete", "Delete pod", "Deletes the pod; its workload starts a fresh one.", true), Act::DeletePod(pod.clone()))];
    }
    if let Some(node) = cluster.nodes.iter().find(|node| format!("node/{}", node.metadata.name) == local) {
        let name = node.metadata.name.clone();
        return if node.spec.unschedulable {
            vec![(spec("uncordon", "Uncordon", "Lets new pods be scheduled on the node again.", false), Act::Uncordon(name))]
        } else {
            vec![(
                spec("cordon", "Cordon", "Stops new pods being scheduled on the node. Running pods stay, but one that stops may have nowhere to start.", true),
                Act::Cordon(name),
            )]
        };
    }
    Vec::new()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::objects::{List, Node, NodeUsage, PodUsage};

    /// A k3s node, two workloads, a crash-looping pod, a healthy one, and a busy GitHub runner pod with its usage.
    pub(crate) fn cluster() -> Result<Cluster, serde_json::Error> {
        let nodes: List<Node> = serde_json::from_str(
            r#"{"items":[{"metadata":{"name":"k3s-01","labels":{"node-role.kubernetes.io/control-plane":"true"}},"status":{"conditions":[{"type":"Ready","status":"True"}],"nodeInfo":{"kubeletVersion":"v1.31.4+k3s1","osImage":"Ubuntu 24.04"},"capacity":{"cpu":"4","memory":"16Gi"},"addresses":[{"type":"InternalIP","address":"192.168.30.21"}]}}]}"#,
        )?;
        let deployments: List<Workload> = serde_json::from_str(
            r#"{"items":[{"metadata":{"name":"web","namespace":"shop"},"spec":{"replicas":3},"status":{"readyReplicas":2}},{"metadata":{"name":"batch","namespace":"shop"},"spec":{"replicas":0},"status":{}}]}"#,
        )?;
        let pods: List<Pod> = serde_json::from_str(
            r#"{"items":[{"metadata":{"name":"web-1","namespace":"shop"},"status":{"phase":"Running","containerStatuses":[{"ready":false,"restartCount":7,"state":{"waiting":{"reason":"CrashLoopBackOff"}}}]}},{"metadata":{"name":"web-2","namespace":"shop"},"status":{"phase":"Running","containerStatuses":[{"ready":true,"restartCount":0,"state":{"running":{}}}]}},{"metadata":{"name":"buun-runner-x7k2","namespace":"arc-runners","labels":{"actions.github.com/scale-set-name":"buun"},"ownerReferences":[{"kind":"EphemeralRunner"}]},"spec":{"nodeName":"k3s-01"},"status":{"phase":"Running","startTime":"2026-12-03T10:00:00Z","containerStatuses":[{"ready":true,"restartCount":0,"state":{"running":{}}}]}},{"metadata":{"name":"buun-runner-idle","namespace":"arc-runners","labels":{"actions.github.com/scale-set-name":"buun"},"ownerReferences":[{"kind":"EphemeralRunner"}]},"spec":{"nodeName":"k3s-01"},"status":{"phase":"Running","containerStatuses":[{"ready":true,"restartCount":0,"state":{"running":{}}}]}}]}"#,
        )?;
        let usage: List<NodeUsage> = serde_json::from_str(r#"{"items":[{"metadata":{"name":"k3s-01"},"usage":{"cpu":"1000m","memory":"4Gi"}}]}"#)?;
        let pod_usage: List<PodUsage> = serde_json::from_str(
            r#"{"items":[{"metadata":{"name":"buun-runner-x7k2","namespace":"arc-runners"},"containers":[{"usage":{"cpu":"1500m","memory":"2Gi"}},{"usage":{"cpu":"500m","memory":"1Gi"}}]}]}"#,
        )?;
        let sets: List<crate::runners::RunnerSet> = serde_json::from_str(
            r#"{"items":[{"metadata":{"name":"buun","namespace":"arc-runners"},"spec":{"githubConfigUrl":"https://github.com/buun-group","runnerScaleSetName":"buun","minRunners":1,"maxRunners":6,"runnerScaleSetLabels":["buun","gpu"]},"status":{"currentRunners":2,"runningEphemeralRunners":2}}]}"#,
        )?;
        let runners: List<crate::runners::Runner> = serde_json::from_str(
            r#"{"items":[{"metadata":{"name":"buun-runner-x7k2","namespace":"arc-runners","labels":{"actions.github.com/scale-set-name":"buun"}},"status":{"jobRepositoryName":"buun-group/hestia-controller","jobDisplayName":"check"}},{"metadata":{"name":"buun-runner-idle","namespace":"arc-runners","labels":{"actions.github.com/scale-set-name":"buun"}},"status":{}}]}"#,
        )?;
        let workloads = deployments.items.into_iter().map(|mut workload| {
            workload.kind = "Deployment".to_owned();
            workload
        });
        Ok(Cluster {
            label: "k3s".to_owned(),
            nodes: nodes.items,
            workloads: workloads.collect(),
            pods: pods.items,
            usage: usage.items,
            pod_usage: pod_usage.items,
            runner_sets: sets.items,
            runners: runners.items,
        })
    }

    #[test]
    fn only_troubled_and_busy_pods_show_and_health_rolls_up() -> Result<(), serde_json::Error> {
        let resources = resources("k3s", &cluster()?);
        let find = |local: &str| resources.iter().find(|resource| resource.id == ResourceId::new("k3s", local)).map(|resource| resource.health);
        assert_eq!(find("pod/shop/web-1"), Some(Health::Down));
        assert_eq!(find("pod/shop/web-2"), None);
        assert_eq!(find("pod/arc-runners/buun-runner-x7k2"), Some(Health::Healthy));
        let runner = resources.iter().find(|resource| resource.name == "buun-runner-x7k2");
        assert_eq!(runner.and_then(|resource| resource.brand.as_deref()), Some("github"));
        let job = runner.and_then(|resource| resource.job.clone());
        assert_eq!(job.map(|job| (job.kind, job.started_ms, job.machine)), Some((JobKind::Ci, Some(1_796_292_000_000), Some("k3s-01".to_owned()))));
        assert_eq!(find("pod/arc-runners/buun-runner-idle"), None, "a runner waiting for a job is not one");
        let pool = resources.iter().find(|resource| resource.id == ResourceId::new("k3s", "runners/arc-runners/buun"));
        assert_eq!(
            pool.map(|pool| (pool.kind, pool.brand.as_deref(), pool.parent.clone())),
            Some((ResourceKind::Pool, Some("github"), Some(ResourceId::new("k3s", "ns/arc-runners"))))
        );
        let facts = pool.map(|pool| pool.properties.clone()).unwrap_or_default();
        assert_eq!(facts.get("Organisation").map(String::as_str), Some("buun-group"));
        assert_eq!(facts.get("Busy").map(String::as_str), Some("1"));
        assert_eq!(facts.get("Runners").map(String::as_str), Some("1 to 6"));
        assert_eq!(facts.get("Labels").map(String::as_str), Some("buun, gpu"));
        assert_eq!(runner.and_then(|resource| resource.parent.clone()), Some(ResourceId::new("k3s", "runners/arc-runners/buun")));
        assert_eq!(runner.and_then(|resource| resource.properties.get("Repository").cloned()).as_deref(), Some("buun-group/hestia-controller"));
        assert_eq!(find("deploy/shop/web"), Some(Health::Degraded));
        assert_eq!(find("deploy/shop/batch"), Some(Health::Stopped));
        assert_eq!(find("ns/shop"), Some(Health::Down));
        assert_eq!(find(CLUSTER), Some(Health::Degraded));
        assert_eq!(resources.first().map(|resource| resource.kind), Some(ResourceKind::Cluster));
        Ok(())
    }

    #[test]
    fn a_running_workload_offers_restart_and_stop_and_a_stopped_one_offers_start() -> Result<(), serde_json::Error> {
        let cluster = cluster()?;
        let ids = |local: &str| actions(&cluster, local).into_iter().map(|(spec, _)| (spec.id.0, spec.destructive)).collect::<Vec<_>>();
        assert_eq!(ids("deploy/shop/web"), [("restart".to_owned(), true), ("stop".to_owned(), true)]);
        assert_eq!(ids("deploy/shop/batch"), [("start".to_owned(), false)]);
        assert_eq!(ids("pod/shop/web-1"), [("delete".to_owned(), true)]);
        assert_eq!(ids("node/k3s-01"), [("cordon".to_owned(), true)]);
        Ok(())
    }

    #[test]
    fn a_restart_is_safe_only_when_pods_keep_serving() -> Result<(), serde_json::Error> {
        let safe = |kind: &str, namespace: &str, replicas: u32, ready: u32, strategy: &str| -> Result<bool, serde_json::Error> {
            let mut workload: Workload = serde_json::from_str(&format!(
                r#"{{"metadata":{{"name":"web","namespace":"{namespace}"}},"spec":{{"replicas":{replicas},"strategy":{strategy}}},"status":{{"readyReplicas":{ready},"numberReady":{ready},"desiredNumberScheduled":{replicas}}}}}"#
            ))?;
            workload.kind = kind.to_owned();
            let local = workload.local();
            let cluster = Cluster { workloads: vec![workload], ..cluster()? };
            Ok(actions(&cluster, &local).iter().any(|(spec, _)| spec.id.0 == "restart" && !spec.destructive))
        };
        let rolling = r#"{"type":"RollingUpdate","rollingUpdate":{"maxUnavailable":"25%","maxSurge":"25%"}}"#;
        assert!(safe("Deployment", "shop", 2, 2, rolling)?);
        assert!(safe("Deployment", "shop", 3, 3, r#"{"type":"RollingUpdate","rollingUpdate":{"maxUnavailable":2}}"#)?);
        assert!(!safe("Deployment", "kube-system", 2, 2, rolling)?, "the cluster's own parts");
        assert!(!safe("Deployment", "shop", 1, 1, rolling)?, "one pod");
        assert!(!safe("Deployment", "shop", 3, 2, rolling)?, "already short of a pod");
        assert!(!safe("StatefulSet", "shop", 3, 3, rolling)? && !safe("DaemonSet", "shop", 3, 3, rolling)?);
        for all_at_once in [
            r#"{"type":"Recreate"}"#,
            r#"{"type":"RollingUpdate","rollingUpdate":{"maxUnavailable":"100%"}}"#,
            r#"{"type":"RollingUpdate","rollingUpdate":{"maxUnavailable":3}}"#,
            "{}",
        ] {
            assert!(!safe("Deployment", "shop", 3, 3, all_at_once)?, "{all_at_once}");
        }
        Ok(())
    }
}
