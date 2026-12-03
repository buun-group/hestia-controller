//! Notification channels: where the daemon sends alerts when they open or resolve, so the owner hears about a problem
//! with the window closed. A channel's URL (an ntfy topic, a Discord or Slack webhook) works as a password, so it goes
//! to the daemon once and is kept sealed; answers carry only its host.

use serde::{Deserialize, Serialize};

/// What a channel sends to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChannelKind {
    /// An ntfy topic, such as `https://ntfy.sh/my-lab`: phone push without an account.
    Ntfy,
    /// A Discord channel's webhook.
    Discord,
    /// A Slack incoming webhook.
    Slack,
    /// Any URL, sent the alert as JSON.
    Webhook,
}

impl ChannelKind {
    /// Every kind, in the order the app offers them.
    pub const ALL: [Self; 4] = [Self::Ntfy, Self::Discord, Self::Slack, Self::Webhook];
}

/// Which alerts a channel hears about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// Warnings and critical alerts.
    #[default]
    All,
    /// Critical alerts only.
    Critical,
}

impl Level {
    /// Both, in the order the app offers them.
    pub const ALL: [Self; 2] = [Self::All, Self::Critical];
}

/// One channel, as the daemon describes it: never its URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelInfo {
    /// Its id.
    pub id: String,
    /// What it sends to.
    pub kind: ChannelKind,
    /// The owner's name for it.
    pub label: String,
    /// The URL's host, to tell channels apart.
    pub host: String,
    /// Which alerts it hears about.
    pub level: Level,
    /// True to send a message when an alert resolves too.
    pub resolved: bool,
    /// When it last sent, in Unix milliseconds.
    pub last_sent_at: Option<u64>,
    /// Why its last send failed, when it did.
    pub last_error: Option<String>,
}

/// The answer to [`crate::routes::CHANNELS`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ChannelsResponse {
    /// Every channel, oldest first.
    pub channels: Vec<ChannelInfo>,
}

/// A channel to add, or to test before adding. Carries the URL: the one request that does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelRequest {
    /// What it sends to.
    pub kind: ChannelKind,
    /// The owner's name for it.
    pub label: String,
    /// The topic or webhook URL.
    pub url: String,
    /// Which alerts it hears about.
    pub level: Level,
    /// True to send a message when an alert resolves too.
    pub resolved: bool,
}

/// The body of [`crate::routes::CHANNEL_TEST`]: a kept channel by id, or a new one before it is added.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelTestRequest {
    /// A kept channel.
    pub id: Option<String>,
    /// A channel not kept yet.
    pub channel: Option<ChannelRequest>,
}

/// The answer to [`crate::routes::CHANNEL_TEST`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelTestResponse {
    /// True when the test message went out.
    pub ok: bool,
    /// What happened, in words for the owner.
    pub message: String,
}
