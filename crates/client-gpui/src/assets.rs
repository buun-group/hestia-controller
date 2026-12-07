//! Everything the window draws that is not code: Geist and Geist Mono (SIL OFL), and Phosphor Light icons (MIT), the
//! set buungroup.com uses, the Hestia mark, the Buun Group logo, and the paper grain. Bundled into the binary, so the app runs offline from any folder.

use std::borrow::Cow;

use gpui::{App, AssetSource, Result, SharedString};

use crate::art::{BRAND, LOGOS};

mod icon;
pub use crate::art::{BUUN_LOGO, GRAIN, MARK, WORDMARK};
pub use icon::Icon;

/// Includes one bundled file under its asset path.
macro_rules! bundled {
    ($($path:literal),* $(,)?) => {
        &[$(($path, include_bytes!(concat!("../assets/", $path)) as &[u8])),*]
    };
}
pub(crate) use bundled;

/// Every icon file, by asset path.
const ICONS: &[(&str, &[u8])] = bundled![
    "icons/arrow-clockwise.svg",
    "icons/arrow-elbow-down-left.svg",
    "icons/git-branch.svg",
    "icons/windows-logo.svg",
    "icons/broadcast.svg",
    "icons/key.svg",
    "icons/play.svg",
    "icons/stop.svg",
    "icons/caret-up.svg",
    "icons/lock-simple.svg",
    "icons/square-half-bottom.svg",
    "icons/bell-simple.svg",
    "icons/slack-logo.svg",
    "icons/webhooks-logo.svg",
    "icons/lightning.svg",
    "icons/magnifying-glass.svg",
    "icons/cloud.svg",
    "icons/code.svg",
    "icons/cpu.svg",
    "icons/graphics-card.svg",
    "icons/thermometer-simple.svg",
    "icons/timer.svg",
    "icons/memory.svg",
    "icons/push-pin.svg",
    "icons/arrows-in-line-vertical.svg",
    "icons/arrows-out-line-vertical.svg",
    "icons/eye.svg",
    "icons/eye-slash.svg",
    "icons/arrows-in.svg",
    "icons/arrows-out.svg",
    "icons/terminal-window.svg",
    "icons/question.svg",
    "icons/download-simple.svg",
    "icons/caret-down.svg",
    "icons/check-circle.svg",
    "icons/check.svg",
    "icons/clock-counter-clockwise.svg",
    "icons/copy-simple.svg",
    "icons/copy.svg",
    "icons/cube-focus.svg",
    "icons/cube-transparent.svg",
    "icons/cube.svg",
    "icons/database.svg",
    "icons/desktop-tower.svg",
    "icons/desktop.svg",
    "icons/device-mobile.svg",
    "icons/folder-simple.svg",
    "icons/folders.svg",
    "icons/gear-six.svg",
    "icons/squares-four.svg",
    "icons/caret-left.svg",
    "icons/caret-right.svg",
    "icons/hash.svg",
    "icons/gauge.svg",
    "icons/chart-line.svg",
    "icons/table.svg",
    "icons/circles-four.svg",
    "icons/text-t.svg",
    "icons/globe-simple.svg",
    "icons/hard-drive.svg",
    "icons/hard-drives.svg",
    "icons/hexagon.svg",
    "icons/house.svg",
    "icons/minus.svg",
    "icons/moon.svg",
    "icons/network.svg",
    "icons/package.svg",
    "icons/plug.svg",
    "icons/plugs-connected.svg",
    "icons/person-simple-run.svg",
    "icons/plus.svg",
    "icons/robot.svg",
    "icons/share-network.svg",
    "icons/stack.svg",
    "icons/shield-check.svg",
    "icons/sidebar-simple.svg",
    "icons/square.svg",
    "icons/upload-simple.svg",
    "icons/users-three.svg",
    "icons/sun.svg",
    "icons/warning.svg",
    "icons/wifi-high.svg",
    "icons/x.svg",
];

/// Geist and Geist Mono, Latin, the weights the UI uses.
const FONTS: &[(&str, &[u8])] =
    bundled!["fonts/geist-regular.ttf", "fonts/geist-medium.ttf", "fonts/geist-semibold.ttf", "fonts/geist-mono-regular.ttf", "fonts/geist-mono-medium.ttf",];

/// The bundled icons and artwork, served to GPUI's `svg()` and `img()`.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(ICONS.iter().chain(BRAND).chain(LOGOS).find(|(name, _)| *name == path).map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(ICONS.iter().chain(BRAND).chain(LOGOS).filter(|(name, _)| name.starts_with(path)).map(|(name, _)| SharedString::from(*name)).collect())
    }
}

/// Registers the bundled fonts with the text system.
///
/// # Errors
/// When a font file cannot be read by the text system.
pub fn load_fonts(cx: &App) -> Result<()> {
    cx.text_system().add_fonts(FONTS.iter().map(|(_, bytes)| Cow::Borrowed(*bytes)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_bundled() -> Result<()> {
        let all = [
            Icon::CaretDown,
            Icon::CheckCircle,
            Icon::History,
            Icon::Restore,
            Icon::Template,
            Icon::Vm,
            Icon::Volume,
            Icon::Host,
            Icon::Device,
            Icon::Share,
            Icon::Settings,
            Icon::Dashboard,
            Icon::CaretLeft,
            Icon::CaretRight,
            Icon::Stat,
            Icon::Gauge,
            Icon::LineChart,
            Icon::Table,
            Icon::HealthGrid,
            Icon::Words,
            Icon::Gateway,
            Icon::Disk,
            Icon::Nas,
            Icon::Home,
            Icon::Minimise,
            Icon::Moon,
            Icon::Switch,
            Icon::Container,
            Icon::Port,
            Icon::Network,
            Icon::Sidebar,
            Icon::Maximise,
            Icon::Sun,
            Icon::Warning,
            Icon::AccessPoint,
            Icon::Close,
            Icon::Desktop,
            Icon::Refresh,
            Icon::Agent,
            Icon::Approval,
            Icon::Copy,
            Icon::Check,
            Icon::Connection,
            Icon::Add,
            Icon::Cluster,
            Icon::Workload,
            Icon::Pod,
            Icon::Namespace,
            Icon::Pool,
            Icon::Runner,
            Icon::Import,
            Icon::Help,
            Icon::Branch,
            Icon::Windows,
            Icon::Broadcast,
            Icon::Key,
            Icon::Start,
            Icon::Stop,
            Icon::CaretUp,
            Icon::Lock,
            Icon::Dock,
            Icon::Update,
        ];
        for icon in all {
            assert!(Assets.load(icon.path())?.is_some(), "{icon:?} is not bundled");
        }
        Ok(())
    }
}
