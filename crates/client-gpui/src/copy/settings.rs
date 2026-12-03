//! The words of the settings dialog and of updates: the sections, the update status, the pop-up and its toasts; and
//! the names of keys in a tooltip's shortcut.

/// The General section.
pub const SECTION_GENERAL: &str = "General";
/// The Updates section.
pub const SECTION_UPDATES: &str = "Updates";
/// The Security section.
pub const SECTION_SECURITY: &str = "Security";

/// The update channel's label.
pub const UPDATE_CHANNEL: &str = "Channel";
/// The stable channel.
pub const CHANNEL_STABLE: &str = "Stable";
/// The beta channel.
pub const CHANNEL_BETA: &str = "Beta";
/// Under the channel, on stable.
pub const CHANNEL_STABLE_HINT: &str = "Stable releases only.";
/// Under the channel, on beta.
pub const CHANNEL_BETA_HINT: &str = "Betas too: new things first, a little rougher.";
/// The update status's label.
pub const UPDATE_STATUS: &str = "Version";
/// Under the status.
pub const UPDATE_STATUS_HINT: &str = "Hestia checks when it opens and twice a day after.";
/// Before the first check of this session.
pub const UPDATE_UNCHECKED: &str = "Not checked yet.";
/// Checks now.
pub const CHECK_NOW: &str = "Check now";
/// While the installer downloads.
pub const DOWNLOADING: &str = "Downloading";
/// The pop-up's install button.
pub const INSTALL: &str = "Install";
/// Opens the release's notes.
pub const WHATS_NEW: &str = "What's new";
/// Hides the pop-up until the next version.
pub const DISMISS: &str = "Dismiss";
/// A failed check, as a toast.
pub const UPDATE_CHECK_FAILED: &str = "Could not check for updates";

/// The status when nothing newer is out.
pub fn update_current(version: &str) -> String {
    format!("Hestia {version} is up to date.")
}

/// The status when a newer release is out.
pub fn update_newer(latest: &str, current: &str) -> String {
    format!("Hestia {latest} is out. You have {current}.")
}

/// The install button.
pub fn install_version(version: &str) -> String {
    format!("Install {version}")
}

/// The pop-up's title.
pub fn update_prompt(version: &str) -> String {
    format!("Hestia {version} is out")
}

/// The pop-up's detail line.
pub fn update_prompt_detail(current: &str) -> String {
    format!("You have {current}. Install downloads it, checks it and opens the installer.")
}

/// After the installer opened.
pub fn update_opened(version: &str) -> String {
    format!("Opened the installer for Hestia {version}")
}

/// After an `AppImage` was saved and its folder shown.
pub fn update_saved(version: &str) -> String {
    format!("Saved Hestia {version}. Run it from the folder that opened.")
}

/// A failed install, as a toast.
pub fn update_failed(version: &str) -> String {
    format!("Could not install Hestia {version}")
}

/// A key of a shortcut as a tooltip shows it: `ctrl` as Ctrl, `cmd` as the Command sign, `b` as B.
pub fn key_name(key: &str) -> String {
    match key {
        "ctrl" => "Ctrl".to_owned(),
        "cmd" => "\u{2318}".to_owned(),
        "shift" => "Shift".to_owned(),
        "alt" => {
            if cfg!(target_os = "macos") {
                "\u{2325}".to_owned()
            } else {
                "Alt".to_owned()
            }
        }
        other => other.to_uppercase(),
    }
}
