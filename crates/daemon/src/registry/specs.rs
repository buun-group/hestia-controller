//! The words the app's add form shows for each adapter it can connect: the address, account and key it asks for, and
//! where to find them. Part of the registry, the one place that knows which adapters exist.

use hestia_core::ProviderKind;
use hestia_proto::AdapterSpec;

/// The adapters the app can connect, with the words for its form.
pub fn specs() -> Vec<AdapterSpec> {
    vec![
        AdapterSpec {
            id: hestia_provider_unifi::ADAPTER.to_owned(),
            label: "UniFi".to_owned(),
            kind: ProviderKind::Network,
            url_example: "https://192.168.1.1".to_owned(),
            account: Some("Site (optional)".to_owned()),
            account_example: Some("Default".to_owned()),
            secret: "API key".to_owned(),
            help: "In the UniFi Network app, open Settings, Control Plane, Integrations and create an API key. It acts as the admin who made it, so use a dedicated admin limited to the Network app. Leave the site empty for the first one.".to_owned(),
            brand: Some("ubiquiti".to_owned()),
        },
        AdapterSpec {
            id: hestia_provider_proxmox::ADAPTER.to_owned(),
            label: "Proxmox VE".to_owned(),
            kind: ProviderKind::Compute,
            url_example: "https://pve.lan:8006".to_owned(),
            account: Some("API token ID".to_owned()),
            account_example: Some("hestia@pve!controller".to_owned()),
            secret: "API token secret".to_owned(),
            help: "In Proxmox, open Datacenter, Permissions, API Tokens and add a token for a dedicated user. Give it PVEAuditor on / to read, and PVEVMUser on the VMs Hestia may power on and off.".to_owned(),
            brand: Some("proxmox".to_owned()),
        },
        AdapterSpec {
            id: hestia_provider_kubernetes::ADAPTER.to_owned(),
            label: "Kubernetes or k3s".to_owned(),
            kind: ProviderKind::Services,
            url_example: "https://k3s.lan:6443".to_owned(),
            account: None,
            account_example: None,
            secret: "Service account token".to_owned(),
            help: "Make a service account for Hestia whose ClusterRole can list nodes, pods and workloads, patch workloads and nodes, and delete pods. Then run kubectl create token hestia -n kube-system --duration=8760h and paste what it prints.".to_owned(),
            brand: Some("kubernetes".to_owned()),
        },
        AdapterSpec {
            id: hestia_provider_github::ADAPTER.to_owned(),
            label: "GitHub runners".to_owned(),
            kind: ProviderKind::Services,
            url_example: hestia_provider_github::API.to_owned(),
            account: Some("Organisation or repository".to_owned()),
            account_example: Some("buun-group or buun-group/hestia".to_owned()),
            secret: "Fine-grained token".to_owned(),
            help: "On GitHub, open Settings, Developer settings, Fine-grained tokens. Grant Self-hosted runners read and write for an organisation, or Administration read and write for one repository.".to_owned(),
            brand: Some("github".to_owned()),
        },
        AdapterSpec {
            id: hestia_provider_host::ADAPTER.to_owned(),
            label: "Linux machine".to_owned(),
            kind: ProviderKind::Compute,
            url_example: "ssh://runner.lan or local".to_owned(),
            account: Some("User".to_owned()),
            account_example: Some("hestia".to_owned()),
            secret: "SSH private key or password".to_owned(),
            help: "Reads CPU, memory, disks, temperature, NVIDIA GPUs and Docker containers; it changes nothing. Write local for the machine the daemon runs on (no key needed), or ssh://host for another. Make a key pair in Connections, SSH, and add its public half to the user's ~/.ssh/authorized_keys. Docker readings need the user in the docker group.".to_owned(),
            brand: Some("linux".to_owned()),
        },
        AdapterSpec {
            id: hestia_provider_host::WINDOWS_ADAPTER.to_owned(),
            label: "Windows machine".to_owned(),
            kind: ProviderKind::Compute,
            url_example: "ssh://192.168.1.215".to_owned(),
            account: Some("User".to_owned()),
            account_example: Some("Administrator".to_owned()),
            secret: "SSH private key or password".to_owned(),
            help: "Reads CPU, memory, drives, NVIDIA GPUs, Docker Desktop containers and WSL distributions with PowerShell; it changes nothing. On the Windows machine, open Settings, System, Optional features, add OpenSSH Server, then run Start-Service sshd and Set-Service sshd -StartupType Automatic in an admin PowerShell. Compute agents' sandboxes run in its default WSL distribution. To watch a k3s inside WSL, add a Kubernetes connection that goes through this machine's SSH login.".to_owned(),
            brand: None,
        },
        AdapterSpec {
            id: hestia_provider_host::REPORTER_ADAPTER.to_owned(),
            label: "Machine with hestia-reporter".to_owned(),
            kind: ProviderKind::Compute,
            url_example: "reporter://win-lab".to_owned(),
            account: None,
            account_example: None,
            secret: "Reporter key".to_owned(),
            help: "For a Linux or Windows machine that sends its own readings, with nothing listening on it. The daemon needs [reporters] bind in config.toml. Run hestia-reporter key on the machine and paste the key here; the address is only a name. Once added, the connection's row shows the install command to run on the machine.".to_owned(),
            brand: None,
        },
    ]
}
