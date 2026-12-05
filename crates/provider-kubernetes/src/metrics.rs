//! A cluster's readings. Pure, like `map.rs`: nodes ready, CPU and memory per node, pods ready per workload, and for
//! each pod the tree shows, its restarts, and its CPU and memory while it runs a job, so a busy runner shows what it
//! costs its node.

use hestia_core::{Metric, MetricKey, ResourceId, Unit};

use crate::map::CLUSTER;
use crate::objects::{Cluster, Pod};
use crate::quantity::{bytes, cores};

/// CPU load as a percentage.
const PERCENT: f64 = 100.0;

fn count(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

/// A pod's CPU, in cores, and memory, in bytes, summed over its containers; none without metrics-server.
fn pod_use(cluster: &Cluster, pod: &Pod) -> Option<(f64, f64)> {
    let usage = cluster.pod_usage.iter().find(|usage| usage.metadata.name == pod.metadata.name && usage.metadata.namespace == pod.metadata.namespace)?;
    Some(usage.containers.iter().fold((0.0, 0.0), |(cpu, memory), container| {
        (
            cpu + container.usage.get("cpu").and_then(|text| cores(text)).unwrap_or(0.0),
            memory + container.usage.get("memory").and_then(|text| bytes(text)).unwrap_or(0.0),
        )
    }))
}

/// Every reading.
#[must_use]
pub fn metrics(provider: &str, cluster: &Cluster) -> Vec<Metric> {
    let reading = |local: &str, key: &str, label: &str, value: f64, unit: Unit, max: Option<f64>| Metric {
        resource: ResourceId::new(provider, local),
        key: MetricKey(key.to_owned()),
        label: label.to_owned(),
        value,
        unit,
        max,
    };
    let ready = cluster.nodes.iter().filter(|node| node.ready()).count();
    let jobs = cluster.pods.iter().filter(|pod| cluster.job(pod).is_some()).count();
    let mut out = vec![
        reading(CLUSTER, "nodes_ready", "Nodes ready", count(ready), Unit::Count, Some(count(cluster.nodes.len()))),
        reading(CLUSTER, "jobs", "Jobs running", count(jobs), Unit::Count, None),
    ];
    for set in &cluster.runner_sets {
        let most = set.spec.max_runners.map(f64::from);
        out.push(reading(&set.local(), "runners_busy", "Runners busy", count(set.busy(cluster)), Unit::Count, most));
    }
    for usage in &cluster.usage {
        let Some(node) = cluster.nodes.iter().find(|node| node.metadata.name == usage.metadata.name) else { continue };
        let local = format!("node/{}", node.metadata.name);
        let capacity_cores = node.status.capacity.get("cpu").and_then(|text| cores(text));
        if let (Some(used), Some(total)) = (usage.usage.get("cpu").and_then(|text| cores(text)), capacity_cores)
            && total > 0.0
        {
            out.push(reading(&local, "cpu", "CPU", used / total * PERCENT, Unit::Percent, Some(PERCENT)));
        }
        if let Some(used) = usage.usage.get("memory").and_then(|text| bytes(text)) {
            out.push(reading(&local, "memory", "Memory", used, Unit::Bytes, node.status.capacity.get("memory").and_then(|text| bytes(text))));
        }
    }
    for workload in &cluster.workloads {
        let (wanted, ready) = workload.counts();
        out.push(reading(&workload.local(), "ready", "Pods ready", f64::from(ready), Unit::Count, Some(f64::from(wanted))));
    }
    for pod in cluster.pods.iter().filter(|pod| cluster.shown(pod)) {
        out.push(reading(&pod.local(), "restarts", "Restarts", f64::from(pod.restarts()), Unit::Count, None));
        if cluster.job(pod).is_none() {
            continue;
        }
        let Some((cpu, memory)) = pod_use(cluster, pod) else { continue };
        // CPU as a share of the node it runs on, so a runner reads like what it takes from the machine.
        let node = cluster.nodes.iter().find(|node| node.metadata.name == pod.spec.node_name);
        let node_cores = node.and_then(|node| node.status.capacity.get("cpu")).and_then(|text| cores(text)).filter(|total| *total > 0.0);
        match node_cores {
            Some(total) => out.push(reading(&pod.local(), "cpu", "CPU", cpu / total * PERCENT, Unit::Percent, Some(PERCENT))),
            None => out.push(reading(&pod.local(), "cpu_cores", "CPU cores", cpu, Unit::Count, None)),
        }
        let node_memory = node.and_then(|node| node.status.capacity.get("memory")).and_then(|text| bytes(text));
        out.push(reading(&pod.local(), "memory", "Memory", memory, Unit::Bytes, node_memory));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::tests::cluster;

    fn value(metrics: &[Metric], local: &str, key: &str) -> Option<f64> {
        metrics.iter().find(|metric| metric.resource == ResourceId::new("k3s", local) && metric.key.0 == key).map(|metric| metric.value)
    }

    #[test]
    fn node_cpu_is_a_share_of_its_cores() -> Result<(), serde_json::Error> {
        let metrics = metrics("k3s", &cluster()?);
        assert!(value(&metrics, "node/k3s-01", "cpu").is_some_and(|cpu| (cpu - 25.0).abs() < 1e-9));
        Ok(())
    }

    #[test]
    fn a_busy_runner_shows_its_share_of_the_node() -> Result<(), serde_json::Error> {
        let metrics = metrics("k3s", &cluster()?);
        let runner = "pod/arc-runners/buun-runner-x7k2";
        assert!(value(&metrics, runner, "cpu").is_some_and(|cpu| (cpu - 50.0).abs() < 1e-9));
        assert!(value(&metrics, runner, "memory").is_some_and(|memory| (memory - 3.0 * 1024.0 * 1024.0 * 1024.0).abs() < 1.0));
        assert_eq!(value(&metrics, CLUSTER, "jobs"), Some(1.0));
        Ok(())
    }
}
