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

/// The charts card on a resource's page.
pub const HISTORY: &str = "History";
/// The charts card before the daemon has two samples of anything.
pub const HISTORY_EMPTY: &str = "Charts fill in as the daemon polls. Check back in a minute.";

/// A chart range's button: 1h, 24h, 7d.
pub fn history_range(hours: u64) -> String {
    if hours.is_multiple_of(24) && hours > 24 { format!("{}d", hours / 24) } else { format!("{hours}h") }
}

/// Under a chart, on the left: where it starts.
pub fn history_since(hours: u64) -> String {
    match hours {
        1 => "Last hour".to_owned(),
        24 => "Last 24 hours".to_owned(),
        _ => format!("Last {} days", hours / 24),
    }
}

/// Under a chart, on the right: its low and high over the range.
pub fn history_low_high(low: &str, high: &str) -> String {
    format!("Low {low}   High {high}")
}

/// A resource's id, among its details.
pub const ID: &str = "ID";

/// The palette's search field.
pub const PALETTE_PLACEHOLDER: &str = "Search devices, pages and commands";
/// The palette's groups.
pub const PALETTE_ACTIONS: &str = "Actions";
pub const PALETTE_PAGES: &str = "Pages";
pub const PALETTE_RESOURCES: &str = "Devices and resources";
pub const PALETTE_COMMANDS: &str = "Commands";
/// The palette's commands.
pub const PALETTE_SIDEBAR: &str = "Collapse or open the sidebar";
pub const PALETTE_CHECK_UPDATES: &str = "Check for updates";
/// Nothing matches.
pub const PALETTE_EMPTY: &str = "Nothing matches. Try a device name, a kind such as VM, or a page.";
/// The palette's foot.
pub const PALETTE_MOVE: &str = "Move";
pub const PALETTE_OPEN: &str = "Open";
/// The search button in the title bar.
pub const SEARCH: &str = "Search";

/// The theme command.
pub fn palette_theme(preference: crate::theme::ThemePreference) -> String {
    format!("Switch to {} theme", super::theme_preference(preference).to_lowercase())
}

/// The alerts page and its sidebar row.
pub const ALERTS: &str = "Alerts";
/// Under the alerts page's heading.
pub const ALERTS_LEAD: &str = "What the daemon noticed after each poll. An alert ends by itself when the problem does.";
/// The alerts page's cards.
pub const ALERTS_OPEN: &str = "Now";
pub const ALERTS_RESOLVED: &str = "Lately";
/// Nothing open.
pub const ALERTS_NONE: &str = "All clear. Nothing needs you right now.";
/// Nothing resolved lately.
pub const ALERTS_RESOLVED_NONE: &str = "No alerts in the last 30 days.";
/// An alert's severity and state, as pills.
pub const ALERT_CRITICAL: &str = "Critical";
pub const ALERT_WARNING: &str = "Warning";
pub const ALERT_RESOLVED: &str = "Resolved";
/// Beside an open alert the owner has seen.
pub const ALERT_SEEN: &str = "Seen";
/// An alert's buttons.
pub const ALERT_OPEN: &str = "Open";
pub const MARK_SEEN: &str = "Mark seen";
pub const MARK_ALL_SEEN: &str = "Mark all seen";
/// When marking seen failed.
pub const ALERT_ACK_FAILED: &str = "Could not mark the alert seen";

/// When an open alert started.
pub fn alert_since(ago: &str) -> String {
    format!("started {ago}")
}

/// When a resolved alert ended.
pub fn alert_ended(ago: &str) -> String {
    format!("ended {ago}")
}
