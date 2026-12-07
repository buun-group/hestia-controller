//! The window's own state, apart from the lab: the sidebar (open, collapsed to its rail, peeking out), the settings
//! dialog and its section, the theme, the update channel and the update dismissed, reduced motion, the groups folded
//! shut and the rows hidden. The person's choices are kept in `prefs.json` in the platform's config folder, so the
//! window opens the way they left it.

use std::collections::BTreeSet;
use std::path::PathBuf;

use gpui::{Context, Window, px};
use serde::{Deserialize, Serialize};

use crate::theme::{Theme, ThemePreference};
use crate::updater::Channel;
use crate::workspace::Workspace;

/// Narrower than this, the sidebar folds to its rail whatever the person chose.
const NARROW_WIDTH: f32 = 960.0;
/// The folder under the platform's config folder.
const APP_FOLDER: &str = "hestia";
/// The preferences file.
const PREFS_FILE: &str = "prefs.json";

/// What the person chose, kept between runs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// Light or dark.
    pub theme: ThemePreference,
    /// True when the sidebar is collapsed to its rail.
    pub sidebar_collapsed: bool,
    /// Providers and resources folded shut in the sidebar, by id.
    pub folded: BTreeSet<String>,
    /// True to hold the mark still instead of animating it.
    pub reduce_motion: bool,
    /// Stable releases only, or betas too.
    pub update_channel: Channel,
    /// The version whose update pop-up the person dismissed; the next version asks again.
    pub dismissed_update: Option<String>,
    /// True to keep alerts out of the desktop's notifications.
    pub quiet_desktop: bool,
    /// The open sidebar's width in pixels, when the person dragged it; none for the default.
    pub sidebar_width: Option<u16>,
    /// Resources hidden from the sidebar, with everything under them, by id.
    pub hidden: BTreeSet<String>,
}

/// The settings dialog's sections, in the order its side list shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Section {
    /// Theme and motion.
    #[default]
    General,
    /// The version, the channel, checking and installing.
    Updates,
    /// Desktop notifications and the daemon's notification channels.
    Notifications,
    /// The reveal code.
    Security,
    /// Machines lent to Claude agents, their limits and keys.
    Agents,
    /// Remote access through the Hestia Gateway: pairing other computers.
    Remote,
}

impl Section {
    /// Every section, in order.
    pub const ALL: [Self; 6] = [Self::General, Self::Notifications, Self::Agents, Self::Remote, Self::Updates, Self::Security];
}

/// The window's own state.
#[derive(Default)]
pub struct Chrome {
    /// What the person chose.
    pub prefs: Prefs,
    /// True while the pointer is over the collapsed sidebar, which then slides open over the main pane.
    pub peek: bool,
    /// True while the settings dialog is open.
    pub settings_open: bool,
    /// The section the settings dialog shows.
    pub section: Section,
    /// True while the window is in front, so alerts need no desktop notification.
    pub active: bool,
    /// While the sidebar's edge is dragged: where the pointer and the width were when the drag began.
    pub resizing: Option<(f32, f32)>,
    /// The provider whose sidebar rows show every resource with an eye to hide or show it, after its cog was pressed.
    pub choosing: Option<String>,
}

impl Chrome {
    /// The chrome with the saved preferences, or the defaults when there are none or they cannot be read.
    pub fn load() -> Self {
        let prefs = prefs_path().and_then(|path| std::fs::read(path).ok()).and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        Self { prefs, ..Self::default() }
    }

    /// True when the sidebar shows as its rail of icons: collapsed by choice or by a narrow window, and not peeking.
    pub fn rail(&self, window: &Window) -> bool {
        self.collapsed(window) && !self.peek
    }

    /// True when the sidebar is collapsed, by choice or by a narrow window.
    pub fn collapsed(&self, window: &Window) -> bool {
        self.prefs.sidebar_collapsed || forced_shut(window)
    }
}

/// True when the window is too narrow for the open sidebar, whatever the person chose.
pub fn forced_shut(window: &Window) -> bool {
    window.viewport_size().width < px(NARROW_WIDTH)
}

impl Workspace {
    /// Collapses the sidebar to its rail, or opens it.
    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.chrome.prefs.sidebar_collapsed = !self.chrome.prefs.sidebar_collapsed;
        self.chrome.peek = false;
        self.save_prefs(cx);
    }

    /// Slides the collapsed sidebar open while the pointer is over it.
    pub fn set_peek(&mut self, peek: bool, cx: &mut Context<Self>) {
        let peek = peek && self.confirming.is_none();
        if self.chrome.peek != peek {
            self.chrome.peek = peek;
            cx.notify();
        }
    }

    /// Opens or closes the settings dialog.
    pub fn toggle_settings(&mut self, cx: &mut Context<Self>) {
        if self.chrome.settings_open {
            self.dismiss_settings(cx);
        } else {
            self.open_settings(self.chrome.section, cx);
        }
    }

    /// Opens the settings dialog at `section`.
    pub fn open_settings(&mut self, section: Section, cx: &mut Context<Self>) {
        self.chrome.settings_open = true;
        self.chrome.section = section;
        self.load_reveal(cx);
        self.load_terminal_lock(cx);
        if section == Section::Notifications {
            self.load_channels(cx);
        }
        if section == Section::Agents {
            self.load_fleet(cx);
        }
        if section == Section::Remote {
            self.load_gateway(cx);
        }
        cx.notify();
    }

    /// Shows another section of the open dialog.
    pub fn show_section(&mut self, section: Section, cx: &mut Context<Self>) {
        self.chrome.section = section;
        if section == Section::Notifications {
            self.load_channels(cx);
        }
        if section == Section::Agents {
            self.load_fleet(cx);
        }
        if section == Section::Remote {
            self.load_gateway(cx);
        }
        cx.notify();
    }

    /// Closes the settings dialog, as its close button, a click outside it or Escape does.
    pub fn dismiss_settings(&mut self, cx: &mut Context<Self>) {
        if self.chrome.settings_open {
            self.chrome.settings_open = false;
            cx.notify();
        }
    }

    /// Opens or folds a provider or resource in the sidebar.
    pub fn toggle_fold(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.chrome.prefs.folded.remove(id) {
            self.chrome.prefs.folded.insert(id.to_owned());
        }
        self.save_prefs(cx);
    }

    /// Hides a resource, and what sits under it, from the sidebar, or shows it again.
    pub fn toggle_hidden(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.chrome.prefs.hidden.remove(id) {
            self.chrome.prefs.hidden.insert(id.to_owned());
        }
        self.save_prefs(cx);
    }

    /// True when a resource is hidden from the sidebar.
    pub fn is_hidden(&self, id: &str) -> bool {
        self.chrome.prefs.hidden.contains(id)
    }

    /// Shows provider `id`'s rows with an eye each to choose what the sidebar shows, or ends that.
    pub fn toggle_choosing(&mut self, id: &str, cx: &mut Context<Self>) {
        self.chrome.choosing = if self.chrome.choosing.as_deref() == Some(id) { None } else { Some(id.to_owned()) };
        cx.notify();
    }

    /// True when a provider or resource is folded shut.
    pub fn is_folded(&self, id: &str) -> bool {
        self.chrome.prefs.folded.contains(id)
    }

    /// Turns Reduce motion on or off.
    pub fn toggle_reduce_motion(&mut self, cx: &mut Context<Self>) {
        self.chrome.prefs.reduce_motion = !self.chrome.prefs.reduce_motion;
        self.save_prefs(cx);
    }

    /// Chooses a theme and applies it at once.
    pub fn set_theme(&mut self, preference: ThemePreference, cx: &mut Context<Self>) {
        self.chrome.prefs.theme = preference;
        cx.set_global(Theme::resolve(preference));
        self.save_prefs(cx);
    }

    /// Redraws, and writes the preferences on the background executor. A failed write is only logged: the window
    /// keeps working with the choice in memory.
    pub(crate) fn save_prefs(&self, cx: &mut Context<Self>) {
        cx.notify();
        let (Some(path), Ok(bytes)) = (prefs_path(), serde_json::to_vec_pretty(&self.chrome.prefs)) else { return };
        cx.background_executor()
            .spawn(async move {
                let written = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&path, bytes));
                if let Err(error) = written {
                    eprintln!("hestia: cannot save preferences to {}: {error}", path.display());
                }
            })
            .detach();
    }
}

/// Where the preferences live: `$XDG_CONFIG_HOME` or `~/.config` on Linux, Application Support on macOS, `%APPDATA%`
/// on Windows.
fn prefs_path() -> Option<PathBuf> {
    app_folder().map(|folder| folder.join(PREFS_FILE))
}

/// This user's folder for the window's own files: the preferences, and a gateway pairing.
pub(crate) fn app_folder() -> Option<PathBuf> {
    let base = if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
    };
    base.map(|base| base.join(APP_FOLDER))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefs_survive_a_round_trip() -> Result<(), serde_json::Error> {
        let prefs = Prefs {
            theme: ThemePreference::Dark,
            sidebar_collapsed: true,
            folded: BTreeSet::from(["network".to_owned()]),
            reduce_motion: true,
            update_channel: Channel::Beta,
            dismissed_update: Some("0.3.0".to_owned()),
            quiet_desktop: true,
            sidebar_width: Some(300),
            hidden: BTreeSet::from(["desk:disk/mnt/d".to_owned()]),
        };
        let read: Prefs = serde_json::from_slice(&serde_json::to_vec(&prefs)?)?;
        assert_eq!(read, prefs);
        Ok(())
    }

    #[test]
    fn missing_fields_take_their_defaults() -> Result<(), serde_json::Error> {
        let read: Prefs = serde_json::from_str(r#"{"theme":"light"}"#)?;
        assert_eq!(read, Prefs { theme: ThemePreference::Light, ..Prefs::default() });
        Ok(())
    }

    #[test]
    fn an_old_system_theme_reads_as_light() -> Result<(), serde_json::Error> {
        let read: Prefs = serde_json::from_str(r#"{"theme":"system"}"#)?;
        assert_eq!(read.theme, ThemePreference::Light);
        Ok(())
    }
}
