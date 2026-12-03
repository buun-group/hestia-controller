//! Notifications: desktop pop-ups and the daemon's notification channels, in the settings dialog.

use hestia_proto::{ChannelKind, Level};

/// The settings section.
pub const SECTION_NOTIFICATIONS: &str = "Notifications";
/// The desktop switch.
pub const DESKTOP_NOTIFICATIONS: &str = "Desktop notifications";
pub const DESKTOP_NOTIFICATIONS_HINT: &str = "Show new alerts on this computer while Hestia is in the background.";
/// The channels list.
pub const CHANNELS: &str = "Channels";
pub const CHANNELS_HINT: &str = "The daemon sends alerts here even when the window is closed. Its URL stays sealed on the daemon.";
/// No channel yet.
pub const CHANNELS_NONE: &str = "No channels yet. Add ntfy to get alerts on your phone.";
/// The form's fields and choices.
pub const ADD_CHANNEL: &str = "Add channel";
pub const CHANNEL_KIND: &str = "Send to";
pub const CHANNEL_NAME: &str = "Name";
pub const CHANNEL_NAME_PLACEHOLDER: &str = "My phone";
pub const CHANNEL_URL: &str = "URL";
pub const CHANNEL_LEVEL: &str = "Alerts";
pub const CHANNEL_RESOLVED: &str = "When resolved";
pub const CHANNEL_RESOLVED_HINT: &str = "Send a message when an alert ends too.";
/// The form's buttons.
pub const SEND_TEST: &str = "Send test";
pub const SAVE_CHANNEL: &str = "Add";
pub const SENDING: &str = "Sending";
/// When the URL is empty.
pub const CHANNEL_URL_NEEDED: &str = "Paste the topic or webhook URL first.";
/// A kept channel's test, as a toast.
pub const TEST_SENT: &str = "Test sent";
pub const TEST_FAILED: &str = "Test did not go out";
/// A kept channel's state.
pub const CHANNEL_NEVER: &str = "Nothing sent yet";
pub const CHANNEL_FAILING: &str = "Failing";

/// The name of a channel kind.
#[must_use]
pub fn channel_kind(kind: ChannelKind) -> &'static str {
    match kind {
        ChannelKind::Ntfy => "ntfy",
        ChannelKind::Discord => "Discord",
        ChannelKind::Slack => "Slack",
        ChannelKind::Webhook => "Webhook",
    }
}

/// What the URL field shows while empty.
#[must_use]
pub fn channel_url_placeholder(kind: ChannelKind) -> &'static str {
    match kind {
        ChannelKind::Ntfy => "https://ntfy.sh/your-secret-topic",
        ChannelKind::Discord => "https://discord.com/api/webhooks/",
        ChannelKind::Slack => "https://hooks.slack.com/services/",
        ChannelKind::Webhook => "https://example.com/hestia-alerts",
    }
}

/// How to get the URL, under the field.
#[must_use]
pub fn channel_url_hint(kind: ChannelKind) -> &'static str {
    match kind {
        ChannelKind::Ntfy => "Install the ntfy app, subscribe to a hard-to-guess topic, and paste its URL. Anyone who knows the topic can read it.",
        ChannelKind::Discord => "In Discord: channel settings, Integrations, Webhooks, New Webhook, Copy Webhook URL.",
        ChannelKind::Slack => "In Slack: create an app with Incoming Webhooks on, add one to a channel, and copy its URL.",
        ChannelKind::Webhook => "Hestia POSTs each alert as JSON: title, message and the alert.",
    }
}

/// The words for which alerts a channel hears about.
#[must_use]
pub fn channel_level(level: Level) -> &'static str {
    match level {
        Level::All => "All",
        Level::Critical => "Critical only",
    }
}

/// The bell's foot.
pub const VIEW_ALL_ALERTS: &str = "View all alerts";
/// The bell's count past nine.
pub const BADGE_MANY: &str = "9+";

/// Under the bell's list, when more are open than it shows.
#[must_use]
pub fn alerts_more(count: usize) -> String {
    format!("and {count} more on the alerts page")
}

/// When a channel last sent.
#[must_use]
pub fn channel_sent(ago: &str) -> String {
    format!("last sent {ago}")
}

/// A desktop notification for an alert that ended.
#[must_use]
pub fn alert_resolved(title: &str) -> String {
    format!("Resolved: {title}")
}
