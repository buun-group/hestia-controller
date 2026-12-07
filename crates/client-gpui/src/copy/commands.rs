//! The built-in quick commands: common lines for Docker, Kubernetes, WSL, Linux and Windows, shown in the terminal's
//! quick command menu beside the owner's own. Picking one types it without Enter; a line that ends in a space waits
//! for a name to be typed after it. A Windows machine's terminal is PowerShell, so the WSL and Windows lines are written
//! for it. Part of `copy.rs`.

/// One built-in command.
pub struct Preset {
    /// The words the menu shows.
    pub label: &'static str,
    /// The line it types.
    pub command: &'static str,
}

/// A set of built-in commands, under one tab.
pub struct PresetGroup {
    /// The tab's name.
    pub name: &'static str,
    /// Its icon, as `logo:<brand>` or `icon:<glyph>`.
    pub mark: &'static str,
    /// Its commands.
    pub presets: &'static [Preset],
}

/// The tab of the owner's own commands.
pub const QUICK_SAVED: &str = "Saved";

const fn preset(label: &'static str, command: &'static str) -> Preset {
    Preset { label, command }
}

/// Every built-in set, in the menu's order.
pub const PRESET_GROUPS: [PresetGroup; 6] = [
    PresetGroup {
        name: "Docker",
        mark: "logo:docker",
        presets: &[
            preset("Running", "docker ps"),
            preset("All containers", "docker ps -a"),
            preset("Live usage", "docker stats --no-stream"),
            preset("Images", "docker images"),
            preset("Disk use", "docker system df"),
            preset("Follow logs", "docker logs --tail 100 -f "),
            preset("Shell in", "docker exec -it "),
            preset("Restart", "docker restart "),
            preset("Compose up", "docker compose up -d"),
            preset("Compose status", "docker compose ps"),
            preset("Compose logs", "docker compose logs --tail 100 -f"),
            preset("Clean up", "docker system prune"),
        ],
    },
    PresetGroup {
        name: "Kubernetes",
        mark: "logo:kubernetes",
        presets: &[
            preset("Nodes", "kubectl get nodes -o wide"),
            preset("Pods", "kubectl get pods -A"),
            preset("Not running", "kubectl get pods -A --field-selector=status.phase!=Running"),
            preset("Workloads", "kubectl get deploy,statefulset,daemonset -A"),
            preset("Services", "kubectl get svc -A"),
            preset("Recent events", "kubectl get events -A --sort-by=.lastTimestamp"),
            preset("Node usage", "kubectl top nodes"),
            preset("Pod usage", "kubectl top pods -A"),
            preset("Describe pod", "kubectl describe pod -n "),
            preset("Follow logs", "kubectl logs -f -n "),
            preset("Contexts", "kubectl config get-contexts"),
            preset("Use context", "kubectl config use-context "),
        ],
    },
    PresetGroup {
        name: "GitHub runners",
        mark: "logo:github",
        presets: &[
            preset("Runner pools", "kubectl get autoscalingrunnersets -A"),
            preset("Runners", "kubectl get ephemeralrunners -A"),
            preset("Runner pods", "kubectl get pods -n arc-runners -o wide"),
            preset("Controller", "kubectl get pods -n arc-systems"),
            preset("Controller logs", "kubectl logs -n arc-systems -l app.kubernetes.io/part-of=gha-rs-controller --tail 100 -f"),
            preset("Listener logs", "kubectl logs -n arc-systems -l actions.github.com/scale-set-name --tail 100 -f"),
            preset("Helm releases", "helm list -A"),
        ],
    },
    PresetGroup {
        name: "WSL",
        mark: "logo:ubuntu",
        presets: &[
            preset("Distributions", "wsl -l -v"),
            preset("Running", "wsl -l --running"),
            preset("Status", "wsl --status"),
            preset("Open Ubuntu", "wsl -d Ubuntu"),
            preset("Docker in Ubuntu", "wsl -d Ubuntu -e docker ps"),
            preset("k3s nodes in Ubuntu", "wsl -d Ubuntu -e kubectl get nodes"),
            preset("k3s pods in Ubuntu", "wsl -d Ubuntu -e kubectl get pods -A"),
            preset("Make Ubuntu default", "wsl --set-default Ubuntu"),
            preset("Shut WSL down", "wsl --shutdown"),
        ],
    },
    PresetGroup {
        name: "Linux",
        mark: "logo:linux",
        presets: &[
            preset("Disks", "df -h"),
            preset("Memory", "free -h"),
            preset("Uptime and load", "uptime"),
            preset("Top processes", "ps aux --sort=-%cpu | head -15"),
            preset("Failed services", "systemctl --failed"),
            preset("Service status", "systemctl status "),
            preset("Recent logs", "journalctl -n 100 -f"),
            preset("Listening ports", "ss -tlnp"),
            preset("Addresses", "ip -br addr"),
            preset("GPU", "nvidia-smi"),
        ],
    },
    PresetGroup {
        name: "Windows",
        mark: "icon:windows-logo",
        presets: &[
            preset("System", "Get-ComputerInfo -Property OsName,OsVersion,CsProcessors,CsTotalPhysicalMemory"),
            preset("Top processes", "Get-Process | Sort-Object CPU -Descending | Select-Object -First 15"),
            preset("Disks", "Get-PSDrive -PSProvider FileSystem"),
            preset("Running services", "Get-Service | Where-Object Status -eq Running"),
            preset("Listening ports", "Get-NetTCPConnection -State Listen | Sort-Object LocalPort"),
            preset("Addresses", "Get-NetIPAddress -AddressFamily IPv4 | Select-Object InterfaceAlias,IPAddress"),
            preset("Uptime", "(Get-Date) - (Get-CimInstance Win32_OperatingSystem).LastBootUpTime"),
            preset("GPU", "nvidia-smi"),
            preset("Restart service", "Restart-Service "),
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::PRESET_GROUPS;
    use crate::marks::Mark;

    #[test]
    fn every_set_has_an_icon_hestia_draws_and_no_empty_line() {
        for set in &PRESET_GROUPS {
            assert!(Mark::parse(set.mark).is_some(), "{} has no icon Hestia draws: {}", set.name, set.mark);
            assert!(!set.presets.is_empty(), "{} has no commands", set.name);
            for preset in set.presets {
                assert!(!preset.label.is_empty() && !preset.command.trim().is_empty(), "{}: an empty command", set.name);
                assert!(!preset.command.contains('\n'), "{}: {} would run on its own", set.name, preset.label);
            }
        }
    }
}
