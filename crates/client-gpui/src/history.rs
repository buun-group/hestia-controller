//! The open resource's readings over time: loaded when its page opens or the range changes, and again every
//! [`REFRESH`] while it stays open, so the charts keep moving.

use std::time::{Duration, Instant};

use gpui::Context;
use hestia_core::ResourceId;
use hestia_proto::Series;

use crate::workspace::{Selection, Workspace};

/// How often an open chart reloads.
const REFRESH: Duration = Duration::from_secs(30);

/// The ranges a chart offers, in hours: an hour, a day, a week.
pub const RANGES: [u64; 3] = [1, 24, 168];

/// The charts' state for the open resource.
pub struct History {
    /// The resource the series are for.
    pub resource: Option<ResourceId>,
    /// The range shown, in hours.
    pub hours: u64,
    /// One series for each reading.
    pub series: Vec<Series>,
    /// Why the last load failed.
    pub problem: Option<String>,
    loaded_at: Option<Instant>,
    /// True while a load is out.
    pub loading: bool,
}

impl Default for History {
    fn default() -> Self {
        Self { resource: None, hours: RANGES[0], series: Vec::new(), problem: None, loaded_at: None, loading: false }
    }
}

impl Workspace {
    /// Loads the charts for `resource`, dropping another resource's.
    pub fn load_history(&mut self, resource: ResourceId, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        if self.history.resource.as_ref() != Some(&resource) {
            self.history.series.clear();
            self.history.problem = None;
        }
        self.history.resource = Some(resource.clone());
        self.history.loading = true;
        self.history.loaded_at = Some(Instant::now());
        let hours = self.history.hours;
        cx.spawn(async move |this, cx| {
            let wanted = resource.clone();
            let fetched = cx.background_executor().spawn(async move { api.history(&resource, hours) }).await;
            let _ = this.update(cx, |this, cx| {
                this.history.loading = false;
                if this.history.resource.as_ref() != Some(&wanted) || this.history.hours != hours {
                    return;
                }
                match fetched {
                    Ok(answer) => {
                        this.history.series = answer.series;
                        this.history.problem = None;
                    }
                    Err(error) => this.history.problem = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Shows another range and loads it.
    pub fn set_history_range(&mut self, hours: u64, cx: &mut Context<Self>) {
        if self.history.hours == hours {
            return;
        }
        self.history.hours = hours;
        self.history.series.clear();
        if let Some(resource) = self.history.resource.clone() {
            self.load_history(resource, cx);
        }
        cx.notify();
    }

    /// Reloads the open resource's charts once [`REFRESH`] has passed; called on each poll.
    pub fn refresh_history_when_due(&mut self, cx: &mut Context<Self>) {
        let Selection::Resource(resource) = &self.selection else { return };
        if !self.history.loading && self.history.loaded_at.is_none_or(|at| at.elapsed() >= REFRESH) {
            self.load_history(resource.clone(), cx);
        }
    }
}
