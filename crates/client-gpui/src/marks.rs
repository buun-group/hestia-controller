//! The icons an owner may choose for a connection or SSH login: a brand logo (`logo:<slug>`) or a Phosphor glyph
//! (`icon:<name>`). The daemon keeps the name; this file turns it back into something to draw, and sets it.

use gpui::{Context, SharedString};
use hestia_proto::{IconRequest, Saved};

use crate::assets::Icon;
use crate::theme::BRANDS;
use crate::workspace::Workspace;

/// The prefix of a brand logo's name.
const LOGO: &str = "logo:";
/// The prefix of a glyph's name.
const GLYPH: &str = "icon:";

/// The glyphs the picker offers, by their Phosphor names.
pub const GLYPHS: [(&str, Icon); 21] = [
    ("desktop-tower", Icon::Host),
    ("cube", Icon::Vm),
    ("package", Icon::Container),
    ("hard-drives", Icon::Nas),
    ("hard-drive", Icon::Disk),
    ("database", Icon::Volume),
    ("cloud", Icon::Cloud),
    ("cpu", Icon::Cpu),
    ("globe-simple", Icon::Gateway),
    ("network", Icon::Switch),
    ("wifi-high", Icon::AccessPoint),
    ("share-network", Icon::Network),
    ("hexagon", Icon::Cluster),
    ("stack", Icon::Workload),
    ("terminal-window", Icon::Terminal),
    ("code", Icon::Code),
    ("desktop", Icon::Desktop),
    ("device-mobile", Icon::Device),
    ("house", Icon::Home),
    ("robot", Icon::Agent),
    ("windows-logo", Icon::Windows),
];

/// A chosen icon, ready to draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// A brand logo, by its slug.
    Brand(&'static str),
    /// A Phosphor glyph.
    Glyph(Icon),
}

impl Mark {
    /// The icon a daemon-kept name stands for; none for a name this build does not know.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        if let Some(slug) = name.strip_prefix(LOGO) {
            return BRANDS.iter().find(|(each, _)| *each == slug).map(|(each, _)| Self::Brand(each));
        }
        let glyph = name.strip_prefix(GLYPH)?;
        GLYPHS.iter().find(|(each, _)| *each == glyph).map(|(_, icon)| Self::Glyph(*icon))
    }

    /// The name the daemon keeps.
    #[must_use]
    pub fn name(self) -> String {
        match self {
            Self::Brand(slug) => format!("{LOGO}{slug}"),
            Self::Glyph(icon) => format!("{GLYPH}{}", GLYPHS.iter().find(|(_, each)| *each == icon).map_or("", |(name, _)| name)),
        }
    }

    /// A brand logo's asset path.
    #[must_use]
    pub fn logo_path(slug: &str) -> SharedString {
        SharedString::from(format!("logos/{slug}.svg"))
    }

    /// Every icon the picker offers: brands, then glyphs.
    pub fn all() -> impl Iterator<Item = Self> {
        BRANDS.iter().map(|(slug, _)| Self::Brand(slug)).chain(GLYPHS.iter().map(|(_, icon)| Self::Glyph(*icon)))
    }
}

impl Workspace {
    /// Opens the icon picker for `target`, or closes it when it is open for it.
    pub fn toggle_picker(&mut self, target: Saved, cx: &mut Context<Self>) {
        self.picking = if self.picking.as_ref() == Some(&target) { None } else { Some(target) };
        cx.notify();
    }

    /// Sets `target`'s icon (none for its default), here at once and on the daemon.
    pub fn set_icon(&mut self, target: Saved, mark: Option<Mark>, cx: &mut Context<Self>) {
        let icon = mark.map(Mark::name);
        match &target {
            Saved::Connection(id) => {
                if let Some(info) = self.connections.list.iter_mut().find(|info| &info.id == id) {
                    info.icon.clone_from(&icon);
                }
            }
            Saved::Shell(id) => {
                for info in self.shells.list.iter_mut().filter(|info| &info.id == id) {
                    info.icon.clone_from(&icon);
                }
                for session in self.terminals.sessions.iter_mut().filter(|session| &session.shell.id == id) {
                    session.shell.icon.clone_from(&icon);
                }
            }
        }
        self.picking = None;
        cx.notify();
        let Some(api) = self.api.clone() else { return };
        let request = IconRequest { target, icon };
        cx.spawn(async move |this, cx| {
            let saved = cx.background_executor().spawn(async move { api.set_icon(&request) }).await;
            if let Err(error) = saved {
                let _ = this.update(cx, |this, cx| {
                    this.connections.error = Some(error.to_string());
                    cx.notify();
                });
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_offered_icon_round_trips_by_name_and_its_logo_is_bundled() -> gpui::Result<()> {
        use gpui::AssetSource;
        for mark in Mark::all() {
            assert_eq!(Mark::parse(&mark.name()), Some(mark), "{mark:?}");
            if let Mark::Brand(slug) = mark {
                assert!(crate::assets::Assets.load(&Mark::logo_path(slug))?.is_some(), "{slug} is not bundled");
            }
        }
        assert_eq!(Mark::parse("logo:nothing"), None);
        Ok(())
    }
}
