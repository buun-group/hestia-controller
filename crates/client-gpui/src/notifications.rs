//! Notifications. Desktop: when an alert opens, or a critical one resolves, while the window is in the background or
//! minimised, the operating system shows it (notify-rust: the notification centre on macOS, toasts on Windows, the
//! desktop's notification daemon on Linux). Channels: the settings section lists the daemon's notification channels
//! (ntfy, Discord, Slack, webhook), adds one after a test, and removes one. A channel's URL goes to the daemon once
//! and the field is emptied; the window never keeps it.

use gpui::{AppContext, Context, Entity};
use hestia_proto::{Alert, ChannelInfo, ChannelKind, ChannelRequest, ChannelTestRequest, Level, Severity};

use crate::copy;
use crate::input::TextInput;
use crate::updater::Toast;
use crate::workspace::Workspace;

/// The name desktop notifications carry.
const APP_NAME: &str = "Hestia";
/// The icon desktop notifications show on Linux: the one the installers put in the icon theme.
const LINUX_ICON: &str = "hestia";

/// Notification state for this session.
#[derive(Default)]
pub struct Notifications {
    /// The daemon's channels, once loaded.
    pub channels: Vec<ChannelInfo>,
    /// Why the last load, add or remove failed.
    pub problem: Option<String>,
    /// The add form, while open.
    pub form: Option<ChannelForm>,
    /// What the last test said: whether it went out, and the words.
    pub tested: Option<(bool, String)>,
    /// True while the daemon tests or adds a channel.
    pub busy: bool,
}

/// The add form.
pub struct ChannelForm {
    /// What it sends to.
    pub kind: ChannelKind,
    /// Its name.
    pub label: Entity<TextInput>,
    /// The topic or webhook URL.
    pub url: Entity<TextInput>,
    /// Which alerts it hears about.
    pub level: Level,
    /// True to send resolved alerts too.
    pub resolved: bool,
}

impl Workspace {
    /// Loads the daemon's channels.
    pub fn load_channels(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        cx.spawn(async move |this, cx| {
            let fetched = cx.background_executor().spawn(async move { api.channels() }).await;
            let _ = this.update(cx, |this, cx| {
                match fetched {
                    Ok(channels) => {
                        this.notifications.channels = channels;
                        this.notifications.problem = None;
                    }
                    Err(error) => this.notifications.problem = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Opens the add form, or closes it.
    pub fn toggle_channel_form(&mut self, cx: &mut Context<Self>) {
        self.notifications.tested = None;
        self.notifications.form = match self.notifications.form.take() {
            Some(_) => None,
            None => Some(ChannelForm {
                kind: ChannelKind::Ntfy,
                label: cx.new(|cx| TextInput::new(copy::CHANNEL_NAME_PLACEHOLDER, false, cx)),
                url: cx.new(|cx| TextInput::new(copy::channel_url_placeholder(ChannelKind::Ntfy), true, cx)),
                level: Level::All,
                resolved: true,
            }),
        };
        cx.notify();
    }

    /// Chooses what the new channel sends to.
    pub fn set_channel_kind(&mut self, kind: ChannelKind, cx: &mut Context<Self>) {
        if let Some(form) = &mut self.notifications.form {
            form.kind = kind;
            form.url = cx.new(|cx| TextInput::new(copy::channel_url_placeholder(kind), true, cx));
            self.notifications.tested = None;
        }
        cx.notify();
    }

    /// Chooses which alerts the new channel hears about.
    pub fn set_channel_level(&mut self, level: Level, cx: &mut Context<Self>) {
        if let Some(form) = &mut self.notifications.form {
            form.level = level;
        }
        cx.notify();
    }

    /// Turns resolved messages on or off for the new channel.
    pub fn toggle_channel_resolved(&mut self, cx: &mut Context<Self>) {
        if let Some(form) = &mut self.notifications.form {
            form.resolved = !form.resolved;
        }
        cx.notify();
    }

    /// The form as a request, or None while the URL is empty.
    fn channel_request(&self, cx: &Context<Self>) -> Option<ChannelRequest> {
        let form = self.notifications.form.as_ref()?;
        let url = form.url.read(cx).text().trim().to_owned();
        if url.is_empty() {
            return None;
        }
        let label = form.label.read(cx).text().trim().to_owned();
        let label = if label.is_empty() { copy::channel_kind(form.kind).to_owned() } else { label };
        Some(ChannelRequest { kind: form.kind, label, url, level: form.level, resolved: form.resolved })
    }

    /// Sends a test message through the form's channel, or a kept one by id.
    pub fn test_channel(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        let request = if let Some(id) = id {
            ChannelTestRequest { id: Some(id), channel: None }
        } else {
            let Some(channel) = self.channel_request(cx) else {
                self.notifications.tested = Some((false, copy::CHANNEL_URL_NEEDED.to_owned()));
                cx.notify();
                return;
            };
            ChannelTestRequest { id: None, channel: Some(channel) }
        };
        let kept = request.id.is_some();
        self.notifications.busy = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let answer = cx.background_executor().spawn(async move { api.test_channel(&request) }).await;
            let _ = this.update(cx, |this, cx| {
                this.notifications.busy = false;
                let (ok, words) = match answer {
                    Ok(answer) => (answer.ok, answer.message),
                    Err(error) => (false, error.to_string()),
                };
                if kept {
                    this.toast(Toast { text: if ok { copy::TEST_SENT } else { copy::TEST_FAILED }.to_owned(), detail: Some(words), ok }, cx);
                    this.load_channels(cx);
                } else {
                    this.notifications.tested = Some((ok, words));
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Adds the form's channel, then empties and closes the form.
    pub fn add_channel(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        let Some(request) = self.channel_request(cx) else {
            self.notifications.tested = Some((false, copy::CHANNEL_URL_NEEDED.to_owned()));
            cx.notify();
            return;
        };
        if let Some(form) = &self.notifications.form {
            form.url.update(cx, TextInput::clear);
        }
        self.notifications.busy = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let added = cx.background_executor().spawn(async move { api.add_channel(&request) }).await;
            let _ = this.update(cx, |this, cx| {
                this.notifications.busy = false;
                match added {
                    Ok(channel) => {
                        this.notifications.channels.push(channel);
                        this.notifications.form = None;
                        this.notifications.tested = None;
                    }
                    Err(error) => this.notifications.tested = Some((false, error.to_string())),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Removes a channel.
    pub fn remove_channel(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        self.notifications.channels.retain(|channel| channel.id != id);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let removed = cx.background_executor().spawn(async move { api.remove_channel(&id) }).await;
            let _ = this.update(cx, |this, cx| {
                if let Err(error) = removed {
                    this.notifications.problem = Some(error.to_string());
                    this.load_channels(cx);
                }
            });
        })
        .detach();
    }

    /// Turns desktop notifications on or off.
    pub fn toggle_desktop_notifications(&mut self, cx: &mut Context<Self>) {
        self.chrome.prefs.quiet_desktop = !self.chrome.prefs.quiet_desktop;
        self.save_prefs(cx);
    }

    /// Shows a desktop notification for each alert that opened, and each critical alert that resolved, since the
    /// last snapshot, when they are on and the window is not in front.
    pub(crate) fn notify_desktop(&self, opened: &[Alert], resolved: &[Alert], cx: &mut Context<Self>) {
        if self.chrome.prefs.quiet_desktop || self.chrome.active {
            return;
        }
        let mut shown: Vec<(String, String)> = opened.iter().map(|alert| (alert.title.clone(), alert.detail.clone())).collect();
        shown.extend(
            resolved.iter().filter(|alert| alert.severity == Severity::Critical).map(|alert| (copy::alert_resolved(&alert.title), alert.detail.clone())),
        );
        if shown.is_empty() {
            return;
        }
        cx.background_executor()
            .spawn(async move {
                for (title, body) in shown {
                    show(&title, &body);
                }
            })
            .detach();
    }
}

/// Asks the operating system to show one notification. A failure (no notification daemon, say) is only logged.
fn show(title: &str, body: &str) {
    let mut notification = notify_rust::Notification::new();
    notification.appname(APP_NAME).summary(title).body(body);
    if cfg!(all(unix, not(target_os = "macos"))) {
        notification.icon(LINUX_ICON);
    }
    if let Err(error) = notification.show() {
        eprintln!("hestia: cannot show a desktop notification: {error}");
    }
}
