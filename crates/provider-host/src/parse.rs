//! The script's output read into a [`Reading`]. Pure: tested against a recorded run.

use std::collections::BTreeMap;

use serde::Deserialize;

/// Bytes in a kibibyte, as `/proc/meminfo` counts.
const KIB: f64 = 1024.0;
/// `/sys` temperatures are in thousandths of a degree.
const MILLI: f64 = 1000.0;
/// nvidia-smi gives memory in mebibytes.
const MIB: f64 = 1024.0 * 1024.0;
/// Interfaces that are not the machine's own link: loopback, bridges, container and tunnel ends.
const VIRTUAL: [&str; 9] = ["lo", "veth", "cni", "flannel", "docker", "br-", "virbr", "vxlan", "kube"];
/// Mount points that are the system's plumbing, not the owner's storage: always full or read-only by design.
const PLUMBING: [&str; 7] = ["/boot/efi", "/snap", "/usr/", "/init", "/mnt/wsl", "/run/", "/var/lib/docker"];
/// Devices that are images or pseudo file systems, not disks.
const NOT_DISKS: [&str; 4] = ["/dev/loop", "rootfs", "none", "overlay"];

/// Everything one run of the script read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reading {
    /// The machine's name.
    pub hostname: String,
    /// Such as `Ubuntu 24.04.1 LTS`.
    pub os: String,
    /// The kernel release.
    pub kernel: String,
    /// CPU threads.
    pub cpus: u32,
    /// Idle and total CPU time since boot, in the kernel's ticks.
    pub cpu_ticks: (u64, u64),
    /// Memory: total, available, swap total and swap free, in bytes.
    pub memory: Memory,
    /// Load over 1, 5 and 15 minutes.
    pub load: (f64, f64, f64),
    /// Seconds since boot.
    pub uptime: f64,
    /// Mounted file systems.
    pub disks: Vec<Disk>,
    /// Bytes received and sent since boot on the machine's own links.
    pub network: (u64, u64),
    /// The hottest thermal zone, in degrees Celsius.
    pub temperature: Option<f64>,
    /// NVIDIA GPUs.
    pub gpus: Vec<Gpu>,
    /// Running Docker containers.
    pub containers: Vec<Container>,
}

/// Memory, in bytes.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Memory {
    /// All of it.
    pub total: f64,
    /// What programs could still use.
    pub available: f64,
    /// Swap, all of it.
    pub swap_total: f64,
    /// Swap unused.
    pub swap_free: f64,
}

/// A mounted file system.
#[derive(Debug, Clone, PartialEq)]
pub struct Disk {
    /// Where it is mounted, such as `/`.
    pub mount: String,
    /// The device, such as `/dev/nvme0n1p2`.
    pub device: String,
    /// Its size and use, in bytes.
    pub size: f64,
    /// Bytes used.
    pub used: f64,
}

/// An NVIDIA GPU.
#[derive(Debug, Clone, PartialEq)]
pub struct Gpu {
    /// Such as `NVIDIA GeForce RTX 4090`.
    pub name: String,
    /// How busy, as a percent.
    pub utilisation: f64,
    /// Memory used and total, in bytes.
    pub memory_used: f64,
    /// Memory in all.
    pub memory_total: f64,
    /// Degrees Celsius.
    pub temperature: f64,
}

/// A running container, as `docker stats` shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Container {
    /// Its name.
    pub name: String,
    /// CPU, as a percent of one thread (so up to 100 times the threads).
    pub cpu: f64,
    /// Memory used and its limit, in bytes.
    pub memory: f64,
    /// The limit, or the machine's memory.
    pub limit: f64,
}

/// One line of `docker stats --format '{{json .}}'`.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Stats {
    name: String,
    #[serde(rename = "CPUPerc")]
    cpu_perc: String,
    mem_usage: String,
}

/// True for a file system the owner keeps things on.
fn wanted(disk: &Disk) -> bool {
    !PLUMBING.iter().any(|prefix| disk.mount.starts_with(prefix)) && !NOT_DISKS.iter().any(|prefix| disk.device.starts_with(prefix))
}

/// The script's output, section by section.
fn sections(output: &str) -> BTreeMap<&str, Vec<&str>> {
    let mut found: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut current = None;
    for line in output.lines() {
        if let Some(name) = line.strip_prefix("@@") {
            current = Some(name.trim());
            found.entry(name.trim()).or_default();
        } else if let Some(name) = current
            && !line.trim().is_empty()
        {
            found.entry(name).or_default().push(line);
        }
    }
    found
}

/// A size as Docker writes it, such as `12.5MiB` or `1.2GB`, in bytes.
fn docker_size(text: &str) -> f64 {
    let text = text.trim();
    let split = text.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(text.len());
    let (number, unit) = text.split_at(split);
    let scale = match unit {
        "KiB" => KIB,
        "MiB" => KIB * KIB,
        "GiB" => KIB * KIB * KIB,
        "TiB" => KIB * KIB * KIB * KIB,
        "kB" | "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        _ => 1.0,
    };
    number.trim().parse::<f64>().unwrap_or(0.0) * scale
}

fn number<T: std::str::FromStr + Default>(text: Option<&&str>) -> T {
    text.and_then(|text| text.trim().parse().ok()).unwrap_or_default()
}

/// Reads the script's output. Missing sections leave their parts empty.
#[must_use]
pub fn reading(output: &str) -> Reading {
    let found = sections(output);
    let lines = |name: &str| found.get(name).cloned().unwrap_or_default();
    let host = lines("host");
    let mut reading = Reading {
        hostname: host.first().map(|line| line.trim().to_owned()).unwrap_or_default(),
        os: host.get(1).map(|line| line.trim().to_owned()).unwrap_or_default(),
        kernel: host.get(2).map(|line| line.trim().to_owned()).unwrap_or_default(),
        cpus: number(lines("cpus").first()),
        ..Reading::default()
    };
    if let Some(line) = lines("stat").first() {
        let ticks: Vec<u64> = line.split_whitespace().skip(1).filter_map(|field| field.parse().ok()).collect();
        let idle = ticks.get(3).copied().unwrap_or(0) + ticks.get(4).copied().unwrap_or(0);
        reading.cpu_ticks = (idle, ticks.iter().take(8).sum());
    }
    let meminfo: BTreeMap<&str, f64> = lines("mem")
        .iter()
        .filter_map(|line| {
            let (key, rest) = line.split_once(':')?;
            Some((key.trim(), rest.split_whitespace().next()?.parse::<f64>().ok()? * KIB))
        })
        .collect();
    let field = |key: &str| meminfo.get(key).copied().unwrap_or(0.0);
    reading.memory = Memory { total: field("MemTotal"), available: field("MemAvailable"), swap_total: field("SwapTotal"), swap_free: field("SwapFree") };
    if let Some(line) = lines("load").first() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        reading.load = (number(parts.first()), number(parts.get(1)), number(parts.get(2)));
    }
    reading.uptime = number(lines("uptime").first().and_then(|line| line.split_whitespace().next()).as_ref());
    reading.disks = lines("df")
        .iter()
        .skip(1)
        .filter_map(|line| {
            let parts: Vec<&str> = line.split_whitespace().collect();
            let mount = parts.get(5..)?.join(" ");
            Some(Disk { mount, device: (*parts.first()?).to_owned(), size: parts.get(1)?.parse().ok()?, used: parts.get(2)?.parse().ok()? })
        })
        .filter(|disk| disk.size > 0.0 && wanted(disk))
        .fold(Vec::<Disk>::new(), |mut kept, disk| {
            // One file system mounted twice (WSL shows C: at /mnt/c and again for its drivers) counts once.
            if !kept.iter().any(|seen| seen.device == disk.device || (seen.size, seen.used) == (disk.size, disk.used)) {
                kept.push(disk);
            }
            kept
        });
    reading.network = lines("net").iter().skip(2).fold((0, 0), |(rx, tx), line| {
        let Some((name, rest)) = line.split_once(':') else { return (rx, tx) };
        if VIRTUAL.iter().any(|prefix| name.trim().starts_with(prefix)) {
            return (rx, tx);
        }
        let fields: Vec<u64> = rest.split_whitespace().filter_map(|field| field.parse().ok()).collect();
        (rx + fields.first().copied().unwrap_or(0), tx + fields.get(8).copied().unwrap_or(0))
    });
    reading.temperature = lines("temp").iter().filter_map(|line| line.trim().parse::<f64>().ok()).map(|milli| milli / MILLI).reduce(f64::max);
    reading.gpus = lines("gpu")
        .iter()
        .filter_map(|line| {
            let parts: Vec<&str> = line.split(',').map(str::trim).collect();
            Some(Gpu {
                name: (*parts.first()?).to_owned(),
                utilisation: parts.get(1)?.parse().ok()?,
                memory_used: parts.get(2)?.parse::<f64>().ok()? * MIB,
                memory_total: parts.get(3)?.parse::<f64>().ok()? * MIB,
                temperature: parts.get(4)?.parse().ok()?,
            })
        })
        .collect();
    reading.containers = lines("docker")
        .iter()
        .filter_map(|line| serde_json::from_str::<Stats>(line).ok())
        .map(|stats| {
            let (used, limit) = stats.mem_usage.split_once('/').unwrap_or((&stats.mem_usage, ""));
            Container {
                name: stats.name,
                cpu: stats.cpu_perc.trim_end_matches('%').trim().parse().unwrap_or(0.0),
                memory: docker_size(used),
                limit: docker_size(limit),
            }
        })
        .collect();
    reading
}

/// A recorded run on a k3s machine with one GPU and two runner containers, for the tests.
#[cfg(test)]
pub const RECORDED: &str = r#"@@host
buun-runner-01
Ubuntu 24.04.1 LTS
6.8.0-49-generic
@@cpus
16
@@stat
cpu  1000 0 500 8000 500 0 0 0 0 0
@@mem
MemTotal:       65536000 kB
MemFree:         1000000 kB
MemAvailable:   32768000 kB
SwapTotal:       8388608 kB
SwapFree:        8388608 kB
@@load
3.50 2.10 1.20 4/812 12345
@@uptime
86400.50 1000000.00
@@df
Filesystem        1-blocks         Used    Available Capacity Mounted on
/dev/nvme0n1p2 1000000000000 400000000000 600000000000      40% /
/dev/sda1      4000000000000 3800000000000 200000000000      95% /mnt/data cache
@@net
Inter-|   Receive                                                |  Transmit
 face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed
    lo: 999999 10 0 0 0 0 0 0 999999 10 0 0 0 0 0 0
  eno1: 5000000 100 0 0 0 0 0 0 2000000 50 0 0 0 0 0 0
vethab12: 777 1 0 0 0 0 0 0 777 1 0 0 0 0 0 0
@@temp
45000
71500
@@gpu
NVIDIA GeForce RTX 4090, 87, 12000, 24564, 66
@@docker
{"BlockIO":"0B / 0B","CPUPerc":"312.50%","Container":"a1","ID":"a1","MemPerc":"6.25%","MemUsage":"3.906GiB / 62.5GiB","Name":"buun-runner-1","NetIO":"1kB / 2kB","PIDs":"40"}
{"BlockIO":"0B / 0B","CPUPerc":"0.10%","Container":"b2","ID":"b2","MemPerc":"0.20%","MemUsage":"128MiB / 62.5GiB","Name":"buun-runner-2","NetIO":"1kB / 2kB","PIDs":"3"}
@@end
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recorded_run_reads_whole() {
        let reading = reading(RECORDED);
        assert_eq!((reading.hostname.as_str(), reading.cpus, reading.cpu_ticks), ("buun-runner-01", 16, (8500, 10000)));
        assert_eq!(reading.disks.len(), 2);
        assert_eq!(reading.disks[1].mount, "/mnt/data cache");
        assert_eq!(reading.network, (5_000_000, 2_000_000));
        assert_eq!(reading.temperature, Some(71.5));
        assert_eq!(reading.gpus.len(), 1);
        assert_eq!(reading.containers.len(), 2);
        assert!((reading.containers[0].cpu - 312.5).abs() < f64::EPSILON);
        assert!((reading.containers[1].memory - 128.0 * MIB).abs() < 1.0);
    }

    #[test]
    fn a_machine_without_docker_or_a_gpu_reads_empty_parts() {
        let reading = reading("@@host\nbox\n@@gpu\n@@docker\n@@end\n");
        assert_eq!((reading.gpus.len(), reading.containers.len(), reading.temperature), (0, 0, None));
    }
}
