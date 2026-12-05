//! A [`Reading`] turned into Hestia's model. Pure. The tree is the machine, with its file systems and its running
//! containers under it. CPU use and network speed need two readings: the previous one, kept by the provider, is the
//! start of the interval, and the machine's own uptime is the clock.

use std::collections::BTreeMap;

use hestia_core::{Health, Job, JobKind, Metric, MetricKey, Resource, ResourceId, ResourceKind, SANDBOX_PREFIX, Unit, rfc3339_ms};

use crate::parse::Reading;

/// The machine's own id.
pub const HOST: &str = "host";
/// The logo of a machine whose distribution Hestia has no logo for.
pub const LINUX_BRAND: &str = "linux";
/// A percent's whole.
const PERCENT: f64 = 100.0;
/// Bytes in a gibibyte, for the memory fact.
const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
/// Container names that mark a CI runner.
const RUNNER_MARKS: [&str; 2] = ["runner", "actions"];
/// The logos of a container and of a runner container.
const DOCKER_BRAND: &str = "docker";
const GITHUB_BRAND: &str = "github";
/// The logo and role of a Claude agent's sandbox, which Hestia started.
const CLAUDE_BRAND: &str = "claude";
const AGENT_ROLE: &str = "Claude agent";
/// The CPU, as a percent of one thread, above which a runner container counts as running a job.
const BUSY_CPU: f64 = 5.0;

fn count(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

#[expect(clippy::cast_precision_loss, reason = "tick and byte counts stay far below 2^52 between two readings")]
fn delta(now: u64, then: u64) -> f64 {
    now.saturating_sub(then) as f64
}

/// The share of CPU time busy between `then` and `now`, as a percent; none for the first reading.
#[must_use]
pub fn cpu_percent(now: &Reading, then: Option<&Reading>) -> Option<f64> {
    let then = then?;
    let total = delta(now.cpu_ticks.1, then.cpu_ticks.1);
    (total > 0.0).then(|| (1.0 - delta(now.cpu_ticks.0, then.cpu_ticks.0) / total).clamp(0.0, 1.0) * PERCENT)
}

/// Bytes a second received and sent between `then` and `now`; none for the first reading or after a reboot.
#[must_use]
pub fn network_rates(now: &Reading, then: Option<&Reading>) -> Option<(f64, f64)> {
    let then = then?;
    let seconds = now.uptime - then.uptime;
    (seconds > 0.0).then(|| (delta(now.network.0, then.network.0) / seconds, delta(now.network.1, then.network.1) / seconds))
}

pub(crate) fn resource(
    provider: &str,
    local: &str,
    parent: Option<&str>,
    kind: ResourceKind,
    name: &str,
    health: Health,
    facts: Vec<(&str, String)>,
) -> Resource {
    Resource {
        id: ResourceId::new(provider, local),
        parent: parent.map(|parent| ResourceId::new(provider, parent)),
        kind,
        name: name.to_owned(),
        health,
        properties: facts.into_iter().filter(|(_, value)| !value.is_empty()).map(|(key, value)| (key.to_owned(), value)).collect::<BTreeMap<_, _>>(),
        brand: None,
        job: None,
    }
}

/// A short span of seconds, as `3d 4h` or `5h 12m`.
fn span(seconds: f64) -> String {
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "uptime is positive and far below u64::MAX")]
    let minutes = (seconds / 60.0) as u64;
    let (days, hours, mins) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
    if days > 0 { format!("{days}d {hours}h") } else { format!("{hours}h {mins}m") }
}

fn disk_local(mount: &str) -> String {
    format!("disk{mount}")
}

fn container_local(name: &str) -> String {
    format!("container/{name}")
}

/// Every resource: the machine, then its file systems, then its containers.
#[must_use]
pub fn resources(provider: &str, reading: &Reading) -> Vec<Resource> {
    let name = if reading.hostname.is_empty() { "This machine" } else { reading.hostname.as_str() };
    let gpus: Vec<&str> = reading.gpus.iter().map(|gpu| gpu.name.as_str()).collect();
    let windows = reading.distro == crate::windows::WINDOWS_BRAND;
    let facts = vec![
        ("OS", reading.os.clone()),
        (if windows { "Version" } else { "Kernel" }, reading.kernel.clone()),
        ("Address", reading.addresses.join(", ")),
        ("CPU", reading.cpu_model.clone()),
        ("CPU threads", reading.cpus.to_string()),
        ("Memory", if reading.memory.total > 0.0 { format!("{:.0} GB", reading.memory.total / GIB) } else { String::new() }),
        ("GPU", gpus.join(", ")),
        ("Up", span(reading.uptime)),
        // Windows has no load average.
        ("Load", if windows { String::new() } else { format!("{:.2} {:.2} {:.2}", reading.load.0, reading.load.1, reading.load.2) }),
        ("Containers", if reading.containers.is_empty() { String::new() } else { reading.containers.len().to_string() }),
    ];
    let mut machine = resource(provider, HOST, None, ResourceKind::Host, name, Health::Healthy, facts);
    machine.brand = Some(distro_brand(&reading.distro).to_owned());
    let mut out = vec![machine];
    for disk in &reading.disks {
        out.push(resource(
            provider,
            &disk_local(&disk.mount),
            Some(HOST),
            ResourceKind::Volume,
            &disk.mount,
            Health::Healthy,
            vec![("Device", disk.device.clone())],
        ));
    }
    for container in &reading.containers {
        let lower = container.name.to_ascii_lowercase();
        let agent = container.name.starts_with(SANDBOX_PREFIX);
        let runner = !agent && RUNNER_MARKS.iter().any(|mark| lower.contains(mark));
        let role = if agent {
            AGENT_ROLE.to_owned()
        } else if runner {
            "CI runner".to_owned()
        } else {
            String::new()
        };
        let mut row = resource(
            provider,
            &container_local(&container.name),
            Some(HOST),
            ResourceKind::Container,
            &container.name,
            Health::Healthy,
            vec![("State", "Running".to_owned()), ("Role", role), ("Started", container.started.clone())],
        );
        row.brand = Some(
            if agent {
                CLAUDE_BRAND
            } else if runner {
                GITHUB_BRAND
            } else {
                DOCKER_BRAND
            }
            .to_owned(),
        );
        // A Claude agent's sandbox is a job for as long as it runs.
        if agent {
            row.job = Some(Job { kind: JobKind::Batch, started_ms: rfc3339_ms(&container.started), machine: None });
        }
        // An idle runner waits at almost no CPU; one at work is busy, so that is when it counts as a job.
        if runner && container.cpu >= BUSY_CPU {
            row.job = Some(Job { kind: JobKind::Ci, started_ms: rfc3339_ms(&container.started), machine: None });
        }
        out.push(row);
    }
    out.extend(crate::windows::resources(provider, reading));
    out.extend(crate::kube::resources(provider, reading));
    out
}

/// The logo for a distribution's os-release id: its own when Hestia has it, Tux otherwise.
#[must_use]
pub fn distro_brand(distro: &str) -> &'static str {
    match distro {
        "ubuntu" => "ubuntu",
        "arch" | "archarm" => "archlinux",
        "alpine" => "alpinelinux",
        "raspbian" => "raspberrypi",
        "windows" => crate::windows::WINDOWS_BRAND,
        _ => LINUX_BRAND,
    }
}

fn reading(provider: &str, local: &str, key: &str, label: &str, value: f64, unit: Unit, max: Option<f64>) -> Metric {
    Metric { resource: ResourceId::new(provider, local), key: MetricKey(key.to_owned()), label: label.to_owned(), value, unit, max }
}

/// The readings: CPU, memory, swap, load, temperature, network and each GPU on the machine; use per file system;
/// CPU and memory per container, its CPU as a share of the whole machine.
#[must_use]
pub fn metrics(provider: &str, now: &Reading, then: Option<&Reading>) -> Vec<Metric> {
    let mut out = Vec::new();
    if let Some(cpu) = cpu_percent(now, then) {
        out.push(reading(provider, HOST, "cpu", "CPU", cpu, Unit::Percent, Some(PERCENT)));
    }
    let memory = now.memory;
    if memory.total > 0.0 {
        out.push(reading(provider, HOST, "memory", "Memory", memory.total - memory.available, Unit::Bytes, Some(memory.total)));
    }
    if memory.swap_total > 0.0 {
        out.push(reading(provider, HOST, "swap", "Swap", memory.swap_total - memory.swap_free, Unit::Bytes, Some(memory.swap_total)));
    }
    out.push(reading(provider, HOST, "load", "Load (1 min)", now.load.0, Unit::Count, None));
    if let Some(celsius) = now.temperature {
        out.push(reading(provider, HOST, "temperature", "Temperature", celsius, Unit::Celsius, None));
    }
    if let Some((down, up)) = network_rates(now, then) {
        out.push(reading(provider, HOST, "net_in", "Network in", down, Unit::BytesPerSecond, None));
        out.push(reading(provider, HOST, "net_out", "Network out", up, Unit::BytesPerSecond, None));
    }
    let several = now.gpus.len() > 1;
    for (index, gpu) in now.gpus.iter().enumerate() {
        let name = if several { format!("GPU {index}") } else { "GPU".to_owned() };
        out.push(reading(provider, HOST, &format!("gpu{index}"), &name, gpu.utilisation, Unit::Percent, Some(PERCENT)));
        out.push(reading(provider, HOST, &format!("gpu{index}_memory"), &format!("{name} memory"), gpu.memory_used, Unit::Bytes, Some(gpu.memory_total)));
        out.push(reading(provider, HOST, &format!("gpu{index}_temperature"), &format!("{name} temperature"), gpu.temperature, Unit::Celsius, None));
    }
    out.push(reading(provider, HOST, "containers", "Containers", count(now.containers.len()), Unit::Count, None));
    for disk in &now.disks {
        out.push(reading(provider, &disk_local(&disk.mount), "used", "Used", disk.used, Unit::Bytes, Some(disk.size)));
    }
    let threads = f64::from(now.cpus.max(1));
    for container in &now.containers {
        let local = container_local(&container.name);
        out.push(reading(provider, &local, "cpu", "CPU", container.cpu / threads, Unit::Percent, Some(PERCENT)));
        let limit = if container.limit > 0.0 { container.limit } else { memory.total };
        out.push(reading(provider, &local, "memory", "Memory", container.memory, Unit::Bytes, (limit > 0.0).then_some(limit)));
    }
    out.extend(crate::kube::metrics(provider, now));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::{RECORDED, reading as parse};

    fn value(metrics: &[Metric], local: &str, key: &str) -> Option<f64> {
        metrics.iter().find(|metric| metric.resource.as_str().ends_with(local) && metric.key.0 == key).map(|metric| metric.value)
    }

    #[test]
    fn the_first_reading_has_no_cpu_and_the_second_does() {
        let first = parse(RECORDED);
        assert_eq!(value(&metrics("box", &first, None), HOST, "cpu"), None);
        let mut second = first.clone();
        second.cpu_ticks = (first.cpu_ticks.0 + 250, first.cpu_ticks.1 + 1000);
        second.uptime = first.uptime + 2.0;
        second.network = (first.network.0 + 4000, first.network.1);
        let found = metrics("box", &second, Some(&first));
        assert_eq!(value(&found, HOST, "cpu"), Some(75.0));
        assert_eq!(value(&found, HOST, "net_in"), Some(2000.0));
    }

    #[test]
    fn a_container_reads_as_a_share_of_the_machine_and_a_runner_is_marked() {
        let reading = parse(RECORDED);
        let found = metrics("box", &reading, None);
        let cpu = value(&found, "container/buun-runner-1", "cpu").unwrap_or_default();
        assert!((cpu - 312.5 / 16.0).abs() < 1e-9);
        let tree = resources("box", &reading);
        assert_eq!(tree.first().map(|resource| resource.kind), Some(ResourceKind::Host));
        let runner = tree.iter().find(|resource| resource.name == "buun-runner-1");
        assert_eq!(runner.and_then(|resource| resource.properties.get("Role")).map(String::as_str), Some("CI runner"));
        assert_eq!(runner.and_then(|resource| resource.brand.as_deref()), Some("github"));
        assert_eq!(runner.and_then(|resource| resource.job.as_ref()).and_then(|job| job.started_ms), Some(1_796_292_000_123));
        let idle = tree.iter().find(|resource| resource.name == "buun-runner-2");
        assert_eq!(idle.map(|resource| resource.job.is_none()), Some(true));
        assert_eq!(tree.first().and_then(|resource| resource.brand.as_deref()), Some("ubuntu"));
    }

    #[test]
    fn uptime_reads_short() {
        assert_eq!((span(86_400.5), span(3_700.0)), ("1d 0h".to_owned(), "1h 1m".to_owned()));
    }
}
