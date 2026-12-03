//! Alerts in the window: the open ones come with every snapshot, for the bell's count; a new one shows a toast; the
//! alerts page loads the latest resolved ones too, and marks alerts seen.

use std::collections::BTreeSet;

use gpui::Context;
use hestia_proto::Alert;

use crate::copy;
use crate::updater::Toast;
use crate::workspace::{Selection, Workspace};

/// Alerts state for this session.
#[derive(Default)]
pub struct Alerts {
    /// Open alerts then the latest resolved, as the alerts page last loaded them.
    pub log: Vec<Alert>,
    /// Why the last load failed.
    pub problem: Option<String>,
    /// The open alerts already known, so only a new one shows a toast.
    known: BTreeSet<i64>,
    /// True while the bell's panel is open.
    pub bell_open: bool,
    /// The open alerts at the last snapshot, to tell which resolved.
    last: Vec<Alert>,
    /// False until the first snapshot, so alerts open before the window started do not each pop up.
    primed: bool,
}

impl Workspace {
    /// Shows the alerts page and loads it.
    pub fn select_alerts(&mut self, cx: &mut Context<Self>) {
        self.selection = Selection::Alerts;
        self.notice = None;
        self.load_alerts(cx);
        cx.notify();
    }

    /// Loads the open and recently resolved alerts.
    pub fn load_alerts(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        cx.spawn(async move |this, cx| {
            let fetched = cx.background_executor().spawn(async move { api.alerts() }).await;
            let _ = this.update(cx, |this, cx| {
                match fetched {
                    Ok(log) => {
                        this.alerts.log = log;
                        this.alerts.problem = None;
                    }
                    Err(error) => this.alerts.problem = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Marks alert `id` seen, or every open one when None.
    pub fn ack_alerts(&mut self, id: Option<i64>, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        for alert in self.snapshot.alerts.iter_mut().chain(self.alerts.log.iter_mut()) {
            if id.is_none_or(|id| id == alert.id) && alert.resolved_at.is_none() {
                alert.acknowledged = true;
            }
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            let done = cx.background_executor().spawn(async move { api.ack_alerts(id) }).await;
            let _ = this.update(cx, |this, cx| {
                if let Err(error) = done {
                    this.toast(Toast { text: copy::ALERT_ACK_FAILED.to_owned(), detail: Some(error.to_string()), ok: false }, cx);
                }
            });
        })
        .detach();
    }

    /// Opens the bell's panel, or closes it.
    pub fn toggle_bell(&mut self, cx: &mut Context<Self>) {
        self.alerts.bell_open = !self.alerts.bell_open;
        cx.notify();
    }

    /// Closes the bell's panel.
    pub fn close_bell(&mut self, cx: &mut Context<Self>) {
        if self.alerts.bell_open {
            self.alerts.bell_open = false;
            cx.notify();
        }
    }

    /// Open alerts not yet marked seen, for the bell.
    pub fn unseen_alerts(&self) -> usize {
        self.snapshot.alerts.iter().filter(|alert| !alert.acknowledged).count()
    }

    /// Called with each snapshot: toasts an alert that is new since the last one, and reloads the alerts page when it
    /// is open and something changed.
    pub fn notice_alerts(&mut self, cx: &mut Context<Self>) {
        let now: BTreeSet<i64> = self.snapshot.alerts.iter().map(|alert| alert.id).collect();
        let last = std::mem::replace(&mut self.alerts.last, self.snapshot.alerts.clone());
        if self.alerts.primed {
            let opened: Vec<Alert> =
                self.snapshot.alerts.iter().filter(|alert| !alert.acknowledged && !self.alerts.known.contains(&alert.id)).cloned().collect();
            let resolved: Vec<Alert> = last.into_iter().filter(|alert| !now.contains(&alert.id)).collect();
            if let Some(fresh) = opened.first() {
                let toast = Toast { text: fresh.title.clone(), detail: Some(fresh.detail.clone()), ok: false };
                self.toast(toast, cx);
            }
            self.notify_desktop(&opened, &resolved, cx);
        }
        let changed = now != self.alerts.known;
        self.alerts.known = now;
        self.alerts.primed = true;
        if changed && self.selection == Selection::Alerts {
            self.load_alerts(cx);
        }
    }
}
