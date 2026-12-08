//! The Dashboards page's state and what it asks the daemon: the list, the open dashboard, making one (from the starter
//! or YAML on the clipboard), and removing one. Changing one happens on the canvas (`dashboards/edit.rs`); the YAML
//! stays the daemon's to keep, for agents and for Copy YAML. Chart widgets' history is fetched here, once a minute.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::{ClipboardItem, Context};
use hestia_core::ResourceId;
use hestia_proto::{Dashboard, DashboardDoc, DashboardInfo, HISTORY_MAX_HOURS, Series, Widget};

use crate::copy;
use crate::updater::Toast;
use crate::workspace::{Selection, Workspace};

pub mod edit;
pub mod eval;
pub mod options;
pub mod shape;

pub use edit::Editing;

/// How old a chart's history may get before it is fetched again.
const HISTORY_REFRESH: Duration = Duration::from_secs(60);
/// A chart's resources when it does not say.
pub const CHART_LIMIT: u8 = 6;
/// The children of a group whose history its overview fetches, and over how many hours.
pub const GROUP_LIMIT: usize = 12;
pub const GROUP_HOURS: u64 = 24;

/// A chart's history: the resource and how many hours back.
pub type HistoryKey = (ResourceId, u64);

/// The Dashboards page.
#[derive(Default)]
pub struct Dashboards {
    /// Every dashboard, by name.
    pub list: Vec<DashboardInfo>,
    /// The one shown.
    pub open: Option<DashboardDoc>,
    /// True while the list or a dashboard loads.
    pub loading: bool,
    /// What went wrong last: a refused save says what to fix.
    pub error: Option<String>,
    /// The open dashboard while it is changed on the canvas.
    pub editing: Option<Editing>,
    /// True after Remove was pressed once; the second press removes.
    pub confirm_remove: bool,
    /// Chart history, and when each was fetched.
    pub history: HashMap<HistoryKey, (Instant, Vec<Series>)>,
}

impl Dashboards {
    /// The dashboard to draw: the one being changed, else the one open.
    #[must_use]
    pub fn shown(&self) -> Option<&Dashboard> {
        self.editing.as_ref().map(|editing| &editing.draft).or_else(|| self.open.as_ref().map(|doc| &doc.dashboard))
    }
}

impl Workspace {
    /// Shows the Dashboards page, loading the list and opening the first, or the one open before.
    pub fn select_dashboards(&mut self, cx: &mut Context<Self>) {
        self.selection = Selection::Dashboards;
        self.notice = None;
        self.load_dashboards(self.dashboards.open.as_ref().map(|doc| doc.info.id.clone()), cx);
        cx.notify();
    }

    /// Loads the list, then opens `open`, or the first.
    fn load_dashboards(&mut self, open: Option<String>, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        self.dashboards.loading = true;
        cx.spawn(async move |this, cx| {
            let listed = cx.background_executor().spawn(async move { api.dashboards() }).await;
            let _ = this.update(cx, |this, cx| {
                this.dashboards.loading = false;
                match listed {
                    Ok(answer) => {
                        let first = open
                            .filter(|id| answer.dashboards.iter().any(|info| &info.id == id))
                            .or_else(|| answer.dashboards.first().map(|info| info.id.clone()));
                        this.dashboards.list = answer.dashboards;
                        match first {
                            Some(id) => this.open_dashboard(id, cx),
                            None => this.dashboards.open = None,
                        }
                    }
                    Err(error) => this.dashboards.error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Shows dashboard `id`, leaving the editor if another was being changed.
    pub fn open_dashboard(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        if self.dashboards.editing.as_ref().is_some_and(|editing| editing.id != id) {
            self.stop_editing_dashboard(cx);
        }
        self.dashboards.confirm_remove = false;
        cx.spawn(async move |this, cx| {
            let read = cx.background_executor().spawn(async move { api.dashboard(&id) }).await;
            let _ = this.update(cx, |this, cx| {
                match read {
                    Ok(doc) => {
                        this.dashboards.error = None;
                        this.dashboards.open = Some(doc);
                        this.refresh_dashboard_history(cx);
                    }
                    Err(error) => this.dashboards.error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Makes a dashboard from the starter and opens it on the canvas to change.
    pub fn new_dashboard(&mut self, cx: &mut Context<Self>) {
        self.make_dashboard(copy::DASHBOARD_STARTER.to_owned(), true, cx);
    }

    /// Makes a dashboard from YAML on the clipboard, such as one an agent wrote.
    pub fn paste_dashboard(&mut self, cx: &mut Context<Self>) {
        match cx.read_from_clipboard().and_then(|item| item.text()) {
            Some(yaml) if !yaml.trim().is_empty() => self.make_dashboard(yaml, false, cx),
            _ => {
                self.dashboards.error = Some(copy::DASHBOARD_CLIPBOARD_EMPTY.to_owned());
                cx.notify();
            }
        }
    }

    fn make_dashboard(&mut self, yaml: String, edit: bool, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        self.stop_editing_dashboard(cx);
        cx.spawn(async move |this, cx| {
            let made = cx.background_executor().spawn(async move { api.create_dashboard(&yaml) }).await;
            let _ = this.update(cx, |this, cx| {
                match made {
                    Ok(doc) => {
                        let id = doc.info.id.clone();
                        this.dashboards.error = None;
                        this.dashboards.open = Some(doc);
                        this.load_dashboards(Some(id), cx);
                        if edit {
                            this.edit_dashboard(cx);
                        }
                    }
                    Err(error) => this.dashboards.error = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Puts the open dashboard's YAML on the clipboard, for an agent or another lab.
    pub fn copy_dashboard(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.dashboards.open.as_ref() else { return };
        cx.write_to_clipboard(ClipboardItem::new_string(doc.source.clone()));
        self.toast(Toast { text: copy::COPIED.to_owned(), detail: Some(copy::DASHBOARD_YAML.to_owned()), ok: true }, cx);
    }

    /// Removes the open dashboard on the second press.
    pub fn remove_dashboard(&mut self, cx: &mut Context<Self>) {
        if !self.dashboards.confirm_remove {
            self.dashboards.confirm_remove = true;
            cx.notify();
            return;
        }
        self.dashboards.confirm_remove = false;
        self.dashboards.editing = None;
        let (Some(api), Some(doc)) = (self.api.clone(), self.dashboards.open.take()) else { return };
        cx.spawn(async move |this, cx| {
            let id = doc.info.id.clone();
            let removed = cx.background_executor().spawn(async move { api.remove_dashboard(&id) }).await;
            let _ = this.update(cx, |this, cx| {
                if let Err(error) = removed {
                    this.dashboards.error = Some(error.to_string());
                }
                this.load_dashboards(None, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Fetches the history the shown dashboard's charts need, where it is missing or a minute old; called on each poll
    /// and after each change.
    pub fn refresh_dashboard_history(&mut self, cx: &mut Context<Self>) {
        if self.selection != Selection::Dashboards {
            return;
        }
        let Some(dashboard) = self.dashboards.shown() else { return };
        let mut wanted: Vec<HistoryKey> = Vec::new();
        for widget in &dashboard.widgets {
            let Widget::Chart(chart) = widget else { continue };
            let hours = chart.hours.unwrap_or(1).clamp(1, HISTORY_MAX_HOURS);
            for picked in eval::pick(&self.snapshot, &chart.select).into_iter().take(usize::from(chart.limit.unwrap_or(CHART_LIMIT))) {
                wanted.push((picked.resource.id.clone(), hours));
            }
        }
        self.fetch_history(wanted, cx);
    }

    /// Fetches the last day of each child of the open resource that has readings, for its group overview.
    pub fn refresh_group_history(&mut self, cx: &mut Context<Self>) {
        let Selection::Resource(id) = &self.selection else { return };
        let Some((provider, _)) = self.find(id) else { return };
        let wanted = provider
            .resources
            .iter()
            .filter(|resource| resource.parent.as_ref() == Some(id))
            .filter(|resource| provider.metrics.iter().any(|metric| metric.resource == resource.id))
            .take(GROUP_LIMIT)
            .map(|resource| (resource.id.clone(), GROUP_HOURS))
            .collect();
        self.fetch_history(wanted, cx);
    }

    /// Fetches each of `wanted` whose history is missing or a minute old, into the shared cache, once at a time.
    pub fn fetch_history(&mut self, wanted: Vec<HistoryKey>, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        let mut asked: Vec<HistoryKey> = Vec::new();
        for key in wanted {
            let stale = self.dashboards.history.get(&key).is_none_or(|(at, _)| at.elapsed() >= HISTORY_REFRESH);
            if !stale || asked.contains(&key) {
                continue;
            }
            asked.push(key.clone());
            // Mark it fetched now, so the next poll does not ask again while this one runs.
            let kept = self.dashboards.history.remove(&key).map(|(_, series)| series).unwrap_or_default();
            self.dashboards.history.insert(key.clone(), (Instant::now(), kept));
            let api = api.clone();
            cx.spawn(async move |this, cx| {
                let (resource, hours) = key.clone();
                let fetched = cx.background_executor().spawn(async move { api.history(&resource, hours) }).await;
                let _ = this.update(cx, |this, cx| {
                    if let Ok(answer) = fetched {
                        this.dashboards.history.insert(key, (Instant::now(), answer.series));
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }
}
