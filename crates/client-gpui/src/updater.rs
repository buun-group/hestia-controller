//! Updates, as buun-mail does them: the window asks the daemon for the newest release on the person's channel (stable,
//! or betas too) once it connects and every twelve hours after, and whenever the person presses Check now. A newer one
//! shows a pop-up until it is installed or dismissed (once per version). Install has the daemon download this
//! machine's installer and check it against the release's checksums, then opens it here. Results show as a toast.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui::Context;
use hestia_proto::{Release, UpdateDownload, UpdateStatus};
use serde::{Deserialize, Serialize};

use crate::copy;
use crate::workspace::Workspace;

/// How often a running window checks again.
const EVERY: Duration = Duration::from_hours(12);
/// How long a toast stays.
const TOAST_FOR: Duration = Duration::from_secs(6);

/// The releases the person wants to hear about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    /// Stable releases only.
    #[default]
    Stable,
    /// Betas as well.
    Beta,
}

impl Channel {
    /// Both, in the order settings shows them.
    pub const ALL: [Self; 2] = [Self::Stable, Self::Beta];
}

/// A short message in the window's corner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    /// What happened.
    pub text: String,
    /// More, such as why it failed.
    pub detail: Option<String>,
    /// False for a failure.
    pub ok: bool,
}

/// Update state for this session.
#[derive(Default)]
pub struct Updates {
    /// What the last check found.
    pub status: Option<UpdateStatus>,
    /// Why the last check failed.
    pub problem: Option<String>,
    /// True while a check runs.
    pub checking: bool,
    /// True while the installer downloads.
    pub installing: bool,
    /// The toast on screen.
    pub toast: Option<Toast>,
    checked_at: Option<Instant>,
    toasts: u64,
}

impl Workspace {
    /// Checks when none has run for [`EVERY`]; called on each poll that reached the daemon.
    pub fn check_updates_when_due(&mut self, cx: &mut Context<Self>) {
        if !self.updates.checking && self.updates.checked_at.is_none_or(|at| at.elapsed() >= EVERY) {
            self.check_updates(false, cx);
        }
    }

    /// Checks now. `told`: the person asked, so the answer shows as a toast too.
    pub fn check_updates(&mut self, told: bool, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        let beta = self.chrome.prefs.update_channel == Channel::Beta;
        self.updates.checking = true;
        self.updates.checked_at = Some(Instant::now());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let found = cx.background_executor().spawn(async move { api.check_updates(beta) }).await;
            let _ = this.update(cx, |this, cx| {
                this.updates.checking = false;
                match found {
                    Ok(status) => {
                        if told && !status.newer {
                            this.toast(Toast { text: copy::update_current(&status.current), detail: None, ok: true }, cx);
                        }
                        this.updates.status = Some(status);
                        this.updates.problem = None;
                    }
                    Err(error) => {
                        if told {
                            this.toast(Toast { text: copy::UPDATE_CHECK_FAILED.to_owned(), detail: Some(error.to_string()), ok: false }, cx);
                        }
                        this.updates.problem = Some(error.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Chooses the channel and checks on it at once.
    pub fn set_channel(&mut self, channel: Channel, cx: &mut Context<Self>) {
        if self.chrome.prefs.update_channel != channel {
            self.chrome.prefs.update_channel = channel;
            self.save_prefs(cx);
            self.check_updates(false, cx);
        }
    }

    /// The newer release found, if any: this session's check, else the daemon's own stable check.
    pub fn newer_release(&self) -> Option<Release> {
        match &self.updates.status {
            Some(status) => status.latest.clone().filter(|_| status.newer),
            None => self.snapshot.update.clone(),
        }
    }

    /// The release the pop-up offers: newer, and not dismissed.
    pub fn offered_release(&self) -> Option<Release> {
        self.newer_release().filter(|release| self.chrome.prefs.dismissed_update.as_deref() != Some(release.version.as_str()))
    }

    /// The version this window runs, as the daemon that came with it reports.
    pub fn running_version(&self) -> String {
        self.updates.status.as_ref().map_or_else(|| env!("CARGO_PKG_VERSION").to_owned(), |status| status.current.clone())
    }

    /// Hides the pop-up until a later version.
    pub fn dismiss_update(&mut self, cx: &mut Context<Self>) {
        if let Some(release) = self.newer_release() {
            self.chrome.prefs.dismissed_update = Some(release.version);
            self.save_prefs(cx);
        }
    }

    /// Downloads the newer release's installer through the daemon and opens it.
    pub fn install_update(&mut self, cx: &mut Context<Self>) {
        let (Some(api), Some(release)) = (self.api.clone(), self.newer_release()) else { return };
        if self.updates.installing {
            return;
        }
        self.updates.installing = true;
        cx.notify();
        let version = release.version.clone();
        cx.spawn(async move |this, cx| {
            let wanted = version.clone();
            let saved = cx.background_executor().spawn(async move { api.download_update(&wanted) }).await;
            let _ = this.update(cx, |this, cx| {
                this.updates.installing = false;
                match saved {
                    Ok(UpdateDownload { path, opens }) => {
                        let path = PathBuf::from(path);
                        if opens && crate::launch::install_quietly(&path) {
                            // The setup closes this window anyway; going first lets it copy at once.
                            this.chrome.prefs.dismissed_update = Some(version.clone());
                            this.save_prefs(cx);
                            cx.quit();
                            return;
                        }
                        let text = if opens {
                            cx.open_with_system(&path);
                            copy::update_opened(&version)
                        } else {
                            cx.reveal_path(&path);
                            copy::update_saved(&version)
                        };
                        this.chrome.prefs.dismissed_update = Some(version.clone());
                        this.save_prefs(cx);
                        this.toast(Toast { text, detail: Some(path.display().to_string()), ok: true }, cx);
                    }
                    Err(error) => this.toast(Toast { text: copy::update_failed(&version), detail: Some(error.to_string()), ok: false }, cx),
                }
            });
        })
        .detach();
    }

    /// Shows a toast, hidden after [`TOAST_FOR`] unless a newer one replaced it.
    pub fn toast(&mut self, toast: Toast, cx: &mut Context<Self>) {
        self.updates.toasts += 1;
        let shown = self.updates.toasts;
        self.updates.toast = Some(toast);
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TOAST_FOR).await;
            let _ = this.update(cx, |this, cx| {
                if this.updates.toasts == shown {
                    this.updates.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Hides the toast now.
    pub fn close_toast(&mut self, cx: &mut Context<Self>) {
        self.updates.toast = None;
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_channel_is_saved_by_name() -> Result<(), serde_json::Error> {
        assert_eq!(serde_json::to_string(&Channel::Beta)?, r#""beta""#);
        assert_eq!(serde_json::from_str::<Channel>(r#""stable""#)?, Channel::Stable);
        Ok(())
    }
}
