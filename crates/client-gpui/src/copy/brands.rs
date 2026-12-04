//! The words for the icon picker: brand names as their owners write them, and the glyphs' names. Part of `copy.rs`.

use crate::assets::Icon;
use crate::marks::Mark;

/// The picker's heading.
pub const CHOOSE_ICON: &str = "Choose an icon";
/// Puts back the default icon.
pub const DEFAULT_ICON: &str = "Default";
/// The tooltip on a row's icon.
pub const CHANGE_ICON: &str = "Change icon";

/// A chosen icon's name, for its tooltip.
#[must_use]
pub fn mark_name(mark: Mark) -> &'static str {
    match mark {
        Mark::Brand(slug) => brand_name(slug),
        Mark::Glyph(icon) => glyph_name(icon),
    }
}

fn brand_name(slug: &str) -> &'static str {
    match slug {
        "proxmox" => "Proxmox",
        "vmware" => "VMware",
        "kubernetes" => "Kubernetes",
        "docker" => "Docker",
        "portainer" => "Portainer",
        "terraform" => "Terraform",
        "packer" => "Packer",
        "ansible" => "Ansible",
        "vault" => "Vault",
        "ubuntu" => "Ubuntu",
        "linux" => "Linux",
        "archlinux" => "Arch Linux",
        "alpinelinux" => "Alpine Linux",
        "apple" => "Apple",
        "raspberrypi" => "Raspberry Pi",
        "synology" => "Synology",
        "truenas" => "TrueNAS",
        "nextcloud" => "Nextcloud",
        "ubiquiti" => "Ubiquiti",
        "opnsense" => "OPNsense",
        "pfsense" => "pfSense",
        "openwrt" => "OpenWrt",
        "mikrotik" => "MikroTik",
        "tailscale" => "Tailscale",
        "wireguard" => "WireGuard",
        "cloudflare" => "Cloudflare",
        "nginx" => "NGINX",
        "traefikproxy" => "Traefik Proxy",
        "postgresql" => "PostgreSQL",
        "mysql" => "MySQL",
        "mariadb" => "MariaDB",
        "redis" => "Redis",
        "grafana" => "Grafana",
        "prometheus" => "Prometheus",
        "homeassistant" => "Home Assistant",
        "plex" => "Plex",
        "jellyfin" => "Jellyfin",
        "github" => "GitHub",
        "gitlab" => "GitLab",
        "claude" => "Claude",
        "modelcontextprotocol" => "Model Context Protocol",
        _ => "Logo",
    }
}

fn glyph_name(icon: Icon) -> &'static str {
    match icon {
        Icon::Host => "Server",
        Icon::Vm => "Virtual machine",
        Icon::Container => "Container",
        Icon::Nas => "Storage",
        Icon::Disk => "Disk",
        Icon::Volume => "Database",
        Icon::Cloud => "Cloud",
        Icon::Cpu => "Processor",
        Icon::Gateway => "Gateway",
        Icon::Switch => "Switch",
        Icon::AccessPoint => "Wi-Fi",
        Icon::Network => "Network",
        Icon::Cluster => "Cluster",
        Icon::Workload => "Stack",
        Icon::Terminal => "Terminal",
        Icon::Code => "Code",
        Icon::Desktop => "Desktop",
        Icon::Device => "Phone",
        Icon::Home => "Home",
        Icon::Agent => "Robot",
        Icon::Windows => "Windows",
        _ => "Icon",
    }
}
