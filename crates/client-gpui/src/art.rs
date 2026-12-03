//! Artwork: the Hestia mark, the Buun Group logo, the paper grain, and the logos of the products Hestia connects to
//! and the AI agents that connect to it.
//! Product logos are Simple Icons (CC0, see `assets/logos/NOTICE.md`); each trademark stays with its owner. They are
//! one-colour shapes that `svg()` tints with the brand's colour from `Theme::logo`.

use crate::assets::bundled;

/// The Buun Group logo, for light and dark, drawn in its own colours by `img()`.
pub const BUUN_LOGO: (&str, &str) = ("brand/buun-group.svg", "brand/buun-group-dark.svg");

/// The Hestia mark's left and right halves, drawn by `tools/brand/build.mjs`. `views::mark` stacks them and moves them.
pub const MARK: (&str, &str) = ("brand/hestia-left.svg", "brand/hestia-right.svg");

/// "estia" in Sora `SemiBold`, outlined, for `svg()` to tint: the logo sets it after the mark, which stands in for the H.
pub const WORDMARK: &str = "brand/wordmark.svg";

/// The paper grain tile, as buun-mail's `grain.svg`: dark specks for the light theme, light specks for the dark.
pub const GRAIN: (&str, &str) = ("brand/grain-light.svg", "brand/grain-dark.svg");

/// Artwork drawn in its own colours.
pub(crate) const BRAND: &[(&str, &[u8])] = bundled![
    "brand/buun-group.svg",
    "brand/buun-group-dark.svg",
    "brand/grain-light.svg",
    "brand/grain-dark.svg",
    "brand/hestia-left.svg",
    "brand/hestia-right.svg",
    "brand/wordmark.svg",
];

/// Product logos, tinted by `svg()`.
pub(crate) const LOGOS: &[(&str, &[u8])] = bundled![
    "logos/claude.svg",
    "logos/discord.svg",
    "logos/ntfy.svg",
    "logos/github.svg",
    "logos/kubernetes.svg",
    "logos/modelcontextprotocol.svg",
    "logos/proxmox.svg",
    "logos/synology.svg",
    "logos/ubiquiti.svg",
    "logos/vmware.svg",
    "logos/alpinelinux.svg",
    "logos/ansible.svg",
    "logos/apple.svg",
    "logos/archlinux.svg",
    "logos/cloudflare.svg",
    "logos/docker.svg",
    "logos/gitlab.svg",
    "logos/grafana.svg",
    "logos/homeassistant.svg",
    "logos/jellyfin.svg",
    "logos/linux.svg",
    "logos/mariadb.svg",
    "logos/mikrotik.svg",
    "logos/mysql.svg",
    "logos/nextcloud.svg",
    "logos/nginx.svg",
    "logos/openwrt.svg",
    "logos/opnsense.svg",
    "logos/packer.svg",
    "logos/pfsense.svg",
    "logos/plex.svg",
    "logos/portainer.svg",
    "logos/postgresql.svg",
    "logos/prometheus.svg",
    "logos/raspberrypi.svg",
    "logos/redis.svg",
    "logos/tailscale.svg",
    "logos/terraform.svg",
    "logos/traefikproxy.svg",
    "logos/truenas.svg",
    "logos/ubuntu.svg",
    "logos/vault.svg",
    "logos/wireguard.svg",
];

/// A product Hestia connects to, for its logo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Logo {
    /// Claude, for the agents page's Claude Code and Claude Desktop.
    Claude,
    /// Discord, for a notification channel.
    Discord,
    /// ntfy, for a notification channel.
    Ntfy,
    /// GitHub, for its Actions runners.
    Github,
    /// Kubernetes, k3s included.
    Kubernetes,
    /// The Model Context Protocol, for any other MCP client.
    Mcp,
    /// Proxmox VE.
    Proxmox,
    /// Synology DSM.
    Synology,
    /// Ubiquiti UniFi.
    Ubiquiti,
    /// The vSphere hypervisor.
    Vmware,
}

impl Logo {
    /// The logo for the brand a provider or adapter names, such as `proxmox`; none for a brand without one.
    #[must_use]
    pub fn for_brand(brand: &str) -> Option<Self> {
        match brand {
            "claude" => Some(Self::Claude),
            "discord" => Some(Self::Discord),
            "ntfy" => Some(Self::Ntfy),
            "github" => Some(Self::Github),
            "kubernetes" | "k3s" => Some(Self::Kubernetes),
            "mcp" => Some(Self::Mcp),
            "proxmox" => Some(Self::Proxmox),
            "synology" => Some(Self::Synology),
            "ubiquiti" | "unifi" => Some(Self::Ubiquiti),
            "vmware" | "vsphere" => Some(Self::Vmware),
            _ => None,
        }
    }

    /// Its asset path.
    #[must_use]
    pub fn path(self) -> &'static str {
        match self {
            Self::Claude => "logos/claude.svg",
            Self::Discord => "logos/discord.svg",
            Self::Ntfy => "logos/ntfy.svg",
            Self::Github => "logos/github.svg",
            Self::Kubernetes => "logos/kubernetes.svg",
            Self::Mcp => "logos/modelcontextprotocol.svg",
            Self::Proxmox => "logos/proxmox.svg",
            Self::Synology => "logos/synology.svg",
            Self::Ubiquiti => "logos/ubiquiti.svg",
            Self::Vmware => "logos/vmware.svg",
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::{AssetSource, Result};

    use super::*;
    use crate::assets::Assets;

    #[test]
    fn every_logo_and_artwork_is_bundled() -> Result<()> {
        for brand in ["claude", "discord", "ntfy", "mcp", "github", "kubernetes", "k3s", "proxmox", "synology", "unifi", "vsphere"] {
            let logo = Logo::for_brand(brand);
            assert!(logo.is_some(), "{brand} has no logo");
            if let Some(logo) = logo {
                assert!(Assets.load(logo.path())?.is_some(), "{logo:?} is not bundled");
            }
        }
        assert!(Assets.load(BUUN_LOGO.0)?.is_some() && Assets.load(BUUN_LOGO.1)?.is_some(), "the Buun Group logo is not bundled");
        assert!(Assets.load(MARK.0)?.is_some() && Assets.load(MARK.1)?.is_some(), "the Hestia mark is not bundled");
        assert!(Assets.load(GRAIN.0)?.is_some() && Assets.load(GRAIN.1)?.is_some(), "the grain is not bundled");
        Ok(())
    }
}
