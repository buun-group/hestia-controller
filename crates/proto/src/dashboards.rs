//! Dashboards: pages the owner (or an agent) writes in YAML, made of widgets that point at the data Hestia already
//! has: resources picked by a selector, their readings, and the alerts. A dashboard holds no data and no secret, only
//! where to look, so one written for one lab works on another. `docs/dashboards.md` is the reference.
//!
//! The daemon parses and checks the YAML and keeps it as written; every answer carries both the text and the parsed
//! [`Dashboard`], so a client draws it without a YAML parser of its own.

use hestia_core::{Health, ResourceKind};
use serde::{Deserialize, Serialize};

mod icon;
pub use icon::WidgetIcon;

/// Grid columns when a dashboard does not say.
pub const DEFAULT_COLUMNS: u8 = 12;
/// The most columns a dashboard may have.
pub const MAX_COLUMNS: u8 = 24;
/// The most widgets on one dashboard.
pub const MAX_WIDGETS: usize = 100;
/// The longest YAML the daemon keeps, in bytes.
pub const MAX_SOURCE: usize = 64 * 1024;
/// The longest a dashboard's name may be.
pub const MAX_NAME: usize = 60;

/// One dashboard, as its YAML says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dashboard {
    /// Its name, as the picker shows it.
    pub name: String,
    /// How many columns the grid has; each widget spans some of them. [`DEFAULT_COLUMNS`] when left out.
    #[serde(default = "default_columns")]
    pub columns: u8,
    /// The widgets, left to right, wrapping onto a new row when a row is full.
    #[serde(default)]
    pub widgets: Vec<Widget>,
}

fn default_columns() -> u8 {
    DEFAULT_COLUMNS
}

/// Which resources a widget looks at. Every field given must match; none given matches every resource.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Select {
    /// One resource, by its full id, such as `sacha-desktop:host`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Only this provider's resources: its id or its name, ignoring case.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// Only this kind, such as `host`, `vm`, `pod`, `disk`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<ResourceKind>,
    /// Only names matching this, ignoring case; `*` stands for any run of characters, as in `*-listener`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Only resources in this health, such as `down`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub health: Option<Health>,
}

/// How a stat folds many readings, or resources, into one number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reduce {
    /// How many resources match.
    Count,
    /// The readings added up.
    Sum,
    /// Their average.
    Avg,
    /// The lowest.
    Min,
    /// The highest.
    Max,
}

/// One tile on the grid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Widget {
    /// One number: a count of resources, or one reading folded across them.
    Stat(Stat),
    /// One reading of one resource against its limit, as a bar.
    Gauge(Gauge),
    /// One reading over time, a line for each resource.
    Chart(Chart),
    /// The resources as rows, with the columns asked for.
    Table(Table),
    /// A dot for each resource, coloured by its health.
    Health(HealthGrid),
    /// The open alerts.
    Alerts(AlertList),
    /// Words of the owner's own, such as a heading or a note.
    Text(Note),
}

impl Widget {
    /// The glyph beside its title, when it has one.
    #[must_use]
    pub fn icon(&self) -> Option<WidgetIcon> {
        match self {
            Self::Stat(widget) => widget.icon,
            Self::Gauge(widget) => widget.icon,
            Self::Chart(widget) => widget.icon,
            Self::Table(widget) => widget.icon,
            Self::Health(widget) => widget.icon,
            Self::Alerts(widget) => widget.icon,
            Self::Text(widget) => widget.icon,
        }
    }

    /// How many columns it spans, when it says.
    #[must_use]
    pub fn span(&self) -> Option<u8> {
        match self {
            Self::Stat(widget) => widget.span,
            Self::Gauge(widget) => widget.span,
            Self::Chart(widget) => widget.span,
            Self::Table(widget) => widget.span,
            Self::Health(widget) => widget.span,
            Self::Alerts(widget) => widget.span,
            Self::Text(widget) => widget.span,
        }
    }
}

/// A [`Widget::Stat`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stat {
    /// Its heading.
    #[serde(default)]
    pub title: Option<String>,
    /// Columns it spans.
    #[serde(default)]
    pub span: Option<u8>,
    /// A glyph beside its title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<WidgetIcon>,
    /// The resources it counts or reads.
    #[serde(default)]
    pub select: Select,
    /// The reading to fold, such as `cpu`. Left out, the stat counts the resources.
    #[serde(default)]
    pub metric: Option<String>,
    /// How to fold: `count` when there is no metric, else `avg` unless it says.
    #[serde(default)]
    pub reduce: Option<Reduce>,
}

/// A [`Widget::Gauge`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gauge {
    /// Its heading; the resource and reading when left out.
    #[serde(default)]
    pub title: Option<String>,
    /// Columns it spans.
    #[serde(default)]
    pub span: Option<u8>,
    /// A glyph beside its title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<WidgetIcon>,
    /// The resource; the first match when several do.
    #[serde(default)]
    pub select: Select,
    /// The reading, such as `used` on a disk or `memory` on a host.
    pub metric: String,
    /// The share of its limit, in percent, at which the bar turns amber. 80 when left out.
    #[serde(default)]
    pub warn: Option<f64>,
    /// The share at which it turns red. 90 when left out.
    #[serde(default)]
    pub critical: Option<f64>,
}

/// A [`Widget::Chart`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chart {
    /// Its heading.
    #[serde(default)]
    pub title: Option<String>,
    /// Columns it spans.
    #[serde(default)]
    pub span: Option<u8>,
    /// A glyph beside its title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<WidgetIcon>,
    /// The resources, one line each.
    #[serde(default)]
    pub select: Select,
    /// The reading, such as `cpu`.
    pub metric: String,
    /// How far back, in hours, up to [`crate::HISTORY_MAX_HOURS`]. 1 when left out.
    #[serde(default)]
    pub hours: Option<u64>,
    /// The most resources drawn. 6 when left out.
    #[serde(default)]
    pub limit: Option<u8>,
}

/// A [`Widget::Table`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    /// Its heading.
    #[serde(default)]
    pub title: Option<String>,
    /// Columns it spans.
    #[serde(default)]
    pub span: Option<u8>,
    /// A glyph beside its title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<WidgetIcon>,
    /// The resources, one row each.
    #[serde(default)]
    pub select: Select,
    /// What each column shows: `name`, `health`, `kind` or `provider`; else a reading's key, such as `cpu`; else a
    /// fact's name, such as `Phase`. `name` and `health` when left out.
    #[serde(default)]
    pub columns: Vec<String>,
    /// The most rows. 50 when left out.
    #[serde(default)]
    pub limit: Option<u16>,
}

/// A [`Widget::Health`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HealthGrid {
    /// Its heading.
    #[serde(default)]
    pub title: Option<String>,
    /// Columns it spans.
    #[serde(default)]
    pub span: Option<u8>,
    /// A glyph beside its title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<WidgetIcon>,
    /// The resources, a dot each.
    #[serde(default)]
    pub select: Select,
}

/// A [`Widget::Alerts`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AlertList {
    /// Its heading.
    #[serde(default)]
    pub title: Option<String>,
    /// Columns it spans.
    #[serde(default)]
    pub span: Option<u8>,
    /// A glyph beside its title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<WidgetIcon>,
    /// Only this severity or worse: `warning` (every alert) or `critical`.
    #[serde(default)]
    pub severity: Option<crate::Severity>,
    /// The most alerts. 10 when left out.
    #[serde(default)]
    pub limit: Option<u16>,
}

/// A [`Widget::Text`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Note {
    /// Its heading.
    #[serde(default)]
    pub title: Option<String>,
    /// Columns it spans.
    #[serde(default)]
    pub span: Option<u8>,
    /// A glyph beside its title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<WidgetIcon>,
    /// The words. A blank line starts a new paragraph.
    pub text: String,
}

/// A dashboard in the list: enough for the picker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DashboardInfo {
    /// Its id, from its name when it was made; stays when it is renamed.
    pub id: String,
    /// Its name.
    pub name: String,
    /// When it last changed, in Unix milliseconds.
    pub updated_at: u64,
}

/// The answer to `GET /v1/dashboards`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DashboardsResponse {
    /// Every dashboard, by name.
    pub dashboards: Vec<DashboardInfo>,
}

/// One dashboard: its YAML as written, and what it parses to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DashboardDoc {
    /// Its id, name and when it changed.
    #[serde(flatten)]
    pub info: DashboardInfo,
    /// The YAML, as written.
    pub source: String,
    /// What the YAML says.
    pub dashboard: Dashboard,
}

/// The body that makes, changes or checks a dashboard: the YAML, as an agent or a paste gives it, or the dashboard
/// itself, as the app's editor builds it, which the daemon writes out as YAML.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DashboardSource {
    /// The YAML. Ignored when `dashboard` is given.
    #[serde(default)]
    pub source: String,
    /// The dashboard, built in the app's editor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dashboard: Option<Dashboard>,
}
