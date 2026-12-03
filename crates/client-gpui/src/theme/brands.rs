//! The brand logos an owner may choose for a connection or SSH login, in the picker's order, with each brand's colour
//! as Simple Icons publishes it. Part of `theme.rs`, the one place colours are written.

use gpui::Hsla;

use super::{LOGO_CONTRAST, Theme, hex};

/// Every brand the picker offers: its Simple Icons slug (the file under `assets/logos/`) and its colour.
pub const BRANDS: [(&str, u32); 41] = [
    ("proxmox", 0xE5_7000),
    ("vmware", 0x60_7078),
    ("kubernetes", 0x32_6CE5),
    ("docker", 0x61_72FF),
    ("portainer", 0x13_BEF9),
    ("terraform", 0x84_4FBA),
    ("packer", 0x02_A8EF),
    ("ansible", 0xEE_0000),
    ("vault", 0xFF_EC6E),
    ("ubuntu", 0xE9_5420),
    ("linux", 0xFC_C624),
    ("archlinux", 0x17_93D1),
    ("alpinelinux", 0x0D_597F),
    ("apple", 0x00_0000),
    ("raspberrypi", 0xA2_2846),
    ("synology", 0xB5_B5B6),
    ("truenas", 0x00_95D5),
    ("nextcloud", 0x00_82C9),
    ("ubiquiti", 0x05_59C9),
    ("opnsense", 0xE4_4A20),
    ("pfsense", 0x21_2121),
    ("openwrt", 0x00_B5E2),
    ("mikrotik", 0x29_3239),
    ("tailscale", 0x24_2424),
    ("wireguard", 0x88_171A),
    ("cloudflare", 0xF3_8020),
    ("nginx", 0x00_9639),
    ("traefikproxy", 0x24_A1C1),
    ("postgresql", 0x41_69E1),
    ("mysql", 0x44_79A1),
    ("mariadb", 0x00_3545),
    ("redis", 0xFF_4438),
    ("grafana", 0xF4_6800),
    ("prometheus", 0xE6_522C),
    ("homeassistant", 0x18_BCF2),
    ("plex", 0xEB_AF00),
    ("jellyfin", 0x00_A4DC),
    ("github", 0x18_1717),
    ("gitlab", 0xFC_6D26),
    ("claude", 0xD9_7757),
    ("modelcontextprotocol", 0x00_0000),
];

impl Theme {
    /// The colour brand `slug`'s logo is drawn in: its own, or the text colour when that would not show here.
    #[must_use]
    pub fn brand(&self, slug: &str) -> Hsla {
        let colour = BRANDS.iter().find(|(each, _)| *each == slug).map_or(self.text_primary, |(_, value)| hex(*value));
        let lost = if self.dark { colour.l < LOGO_CONTRAST.0 } else { colour.l > LOGO_CONTRAST.1 };
        if lost { self.text_primary } else { colour }
    }
}
