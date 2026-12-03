//! Sends alerts to the owner's notification channels: an ntfy topic (phone push), a Discord or Slack webhook, or any
//! URL as JSON. After each poll the daemon hands the alerts that opened, turned critical or resolved to [`deliver`],
//! which sends each to every channel that wants it and records how it went.

use hestia_net::NetError;
use hestia_proto::{ChannelInfo, ChannelKind, Level, Severity};
use serde_json::{Value, json};

use crate::alerts::{Change, Event};
use crate::channels;
use crate::error::DaemonError;
use crate::secrets::Secrets;
use crate::store::Store;

/// The name messages go out under.
const SENDER: &str = "Hestia";
/// ntfy's priorities: urgent for critical, high for a warning, default for good news.
const NTFY_URGENT: u8 = 5;
const NTFY_HIGH: u8 = 4;
const NTFY_DEFAULT: u8 = 3;
/// Discord embed colours: red, amber, green.
const DISCORD_CRITICAL: u32 = 0x00DC_2626;
const DISCORD_WARNING: u32 = 0x00D9_7706;
const DISCORD_RESOLVED: u32 = 0x0016_A34A;

/// How a message reads and how loud it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Something is badly wrong.
    Critical,
    /// Something needs a look.
    Warning,
    /// Something got better, or a test.
    Good,
}

/// One message, in words, before it is shaped for a channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// One line.
    pub title: String,
    /// More.
    pub body: String,
    /// How loud.
    pub tone: Tone,
    /// The alert's JSON, for a plain webhook.
    pub alert: Option<Value>,
}

impl Message {
    /// The message a channel's test sends.
    pub fn test() -> Self {
        Self { title: "Hestia is connected".to_owned(), body: "Alerts from your lab will arrive here.".to_owned(), tone: Tone::Good, alert: None }
    }

    /// The message for an alert event.
    pub fn of(event: &Event) -> Self {
        let alert = &event.alert;
        let (title, tone) = match (event.change, alert.severity) {
            (Change::Resolved, _) => (format!("Resolved: {}", alert.title), Tone::Good),
            (Change::Opened | Change::Worse, Severity::Critical) => (alert.title.clone(), Tone::Critical),
            (Change::Opened | Change::Worse, Severity::Warning) => (alert.title.clone(), Tone::Warning),
        };
        let change = match event.change {
            Change::Opened => "opened",
            Change::Worse => "critical",
            Change::Resolved => "resolved",
        };
        let detail = serde_json::to_value(alert).unwrap_or(Value::Null);
        Self { title, body: alert.detail.clone(), tone, alert: Some(json!({ "change": change, "alert": detail })) }
    }
}

/// True when `channel` wants to hear about `event`.
pub fn wants(channel: &ChannelInfo, event: &Event) -> bool {
    let loud_enough = channel.level == Level::All || event.alert.severity == Severity::Critical;
    let kind_wanted = event.change != Change::Resolved || channel.resolved;
    loud_enough && kind_wanted
}

/// Sends `message` to the channel at `url`. Blocks: call it off the async threads.
///
/// # Errors
/// A sentence for the owner when the message did not go out.
pub fn send(kind: ChannelKind, url: &str, message: &Message) -> Result<(), String> {
    let (base, path, body) = match kind {
        ChannelKind::Ntfy => {
            let url = url.trim().trim_end_matches('/');
            let (base, topic) = url.rsplit_once('/').ok_or_else(|| "write the ntfy topic's full URL, like https://ntfy.sh/my-lab.".to_owned())?;
            if topic.is_empty() || base.ends_with(':') || base.ends_with('/') {
                return Err("write the ntfy topic's full URL, like https://ntfy.sh/my-lab.".to_owned());
            }
            let (priority, tag) = match message.tone {
                Tone::Critical => (NTFY_URGENT, "rotating_light"),
                Tone::Warning => (NTFY_HIGH, "warning"),
                Tone::Good => (NTFY_DEFAULT, "white_check_mark"),
            };
            let body = json!({ "topic": topic, "title": message.title, "message": message.body, "priority": priority, "tags": [tag] });
            (base.to_owned(), "/", body)
        }
        ChannelKind::Discord => {
            let color = match message.tone {
                Tone::Critical => DISCORD_CRITICAL,
                Tone::Warning => DISCORD_WARNING,
                Tone::Good => DISCORD_RESOLVED,
            };
            let body = json!({ "username": SENDER, "embeds": [{ "title": message.title, "description": message.body, "color": color }] });
            (url.to_owned(), "", body)
        }
        ChannelKind::Slack => {
            let mark = match message.tone {
                Tone::Critical => ":rotating_light:",
                Tone::Warning => ":warning:",
                Tone::Good => ":white_check_mark:",
            };
            (url.to_owned(), "", json!({ "text": format!("{mark} *{}*\n{}", message.title, message.body) }))
        }
        ChannelKind::Webhook => {
            let body = json!({ "title": message.title, "message": message.body, "event": message.alert });
            (url.to_owned(), "", body)
        }
    };
    let client = channels::client(&base)?;
    match client.post_json(path, &body) {
        // Slack answers "ok" and many webhooks answer plain text: a 2xx is enough.
        Ok(_) | Err(NetError::Unreadable(_)) => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

/// Sends each of `events` to every channel that wants it, and records each channel's result. Blocks.
///
/// # Errors
/// When the channels cannot be read or a result cannot be recorded.
pub fn deliver(store: &Store, secrets: &Secrets, events: &[Event], at: u64) -> Result<(), DaemonError> {
    if events.is_empty() {
        return Ok(());
    }
    for channel in channels::list(store)? {
        let Some(url) = secrets.get(&channels::secret_id(&channel.id)) else { continue };
        let mut failure = None;
        let mut sent_any = false;
        for event in events.iter().filter(|event| wants(&channel, event)) {
            sent_any = true;
            if let Err(error) = send(channel.kind, &url, &Message::of(event)) {
                tracing::warn!(channel = %channel.label, %error, "notification not sent");
                failure = Some(error);
            }
        }
        if sent_any {
            channels::record(store, &channel.id, at, failure.as_deref())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use hestia_proto::Alert;

    use super::*;

    fn event(severity: Severity, change: Change) -> Event {
        let alert = Alert {
            id: 1,
            subject: "health:x".to_owned(),
            resource: None,
            severity,
            title: "k3s-01 is down".to_owned(),
            detail: "Proxmox".to_owned(),
            opened_at: 1,
            resolved_at: None,
            acknowledged: false,
        };
        Event { alert, change }
    }

    fn channel(level: Level, resolved: bool) -> ChannelInfo {
        ChannelInfo {
            id: "ntfy-1".to_owned(),
            kind: ChannelKind::Ntfy,
            label: "Phone".to_owned(),
            host: "ntfy.sh".to_owned(),
            level,
            resolved,
            last_sent_at: None,
            last_error: None,
        }
    }

    #[test]
    fn a_critical_only_channel_skips_warnings() {
        assert!(!wants(&channel(Level::Critical, true), &event(Severity::Warning, Change::Opened)));
        assert!(wants(&channel(Level::Critical, true), &event(Severity::Critical, Change::Opened)));
        assert!(wants(&channel(Level::All, false), &event(Severity::Warning, Change::Opened)));
    }

    #[test]
    fn resolved_messages_go_only_where_asked() {
        assert!(!wants(&channel(Level::All, false), &event(Severity::Critical, Change::Resolved)));
        assert!(wants(&channel(Level::All, true), &event(Severity::Critical, Change::Resolved)));
    }

    #[test]
    fn a_resolved_alert_reads_as_good_news() {
        let message = Message::of(&event(Severity::Critical, Change::Resolved));
        assert_eq!((message.title.as_str(), message.tone), ("Resolved: k3s-01 is down", Tone::Good));
    }

    #[test]
    fn an_ntfy_url_needs_a_topic() {
        assert!(send(ChannelKind::Ntfy, "https://ntfy.sh/", &Message::test()).is_err());
    }
}
