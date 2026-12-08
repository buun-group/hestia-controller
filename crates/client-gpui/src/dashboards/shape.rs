//! What the dashboard editor does to widgets, apart from the window: a new widget of each type, turning one type into
//! another and keeping what carries over, the fields every type shares, moving one along the page and stepping its
//! width. Pure, so it is tested without a window.

use hestia_core::ResourceKind;
use hestia_proto::{AlertList, Chart, DEFAULT_COLUMNS, Gauge, HealthGrid, Note, Select, Stat, Table, Widget, WidgetIcon};

use crate::copy;

/// The reading a new gauge or chart starts on.
const FIRST_METRIC: &str = "cpu";
/// The hours a new chart shows.
const FIRST_HOURS: u64 = 24;
/// Widths offered, as twelfths of the row: a quarter, a third, a half, two thirds, the whole row.
pub const WIDTHS: [u8; 5] = [3, 4, 6, 8, 12];

/// A widget's type, as the editor offers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// [`Widget::Stat`].
    Stat,
    /// [`Widget::Gauge`].
    Gauge,
    /// [`Widget::Chart`].
    Chart,
    /// [`Widget::Table`].
    Table,
    /// [`Widget::Health`].
    Health,
    /// [`Widget::Alerts`].
    Alerts,
    /// [`Widget::Text`].
    Text,
}

impl Kind {
    /// Every type, in the order the editor lists them.
    pub const ALL: [Self; 7] = [Self::Stat, Self::Gauge, Self::Chart, Self::Table, Self::Health, Self::Alerts, Self::Text];

    /// The type of `widget`.
    #[must_use]
    pub fn of(widget: &Widget) -> Self {
        match widget {
            Widget::Stat(_) => Self::Stat,
            Widget::Gauge(_) => Self::Gauge,
            Widget::Chart(_) => Self::Chart,
            Widget::Table(_) => Self::Table,
            Widget::Health(_) => Self::Health,
            Widget::Alerts(_) => Self::Alerts,
            Widget::Text(_) => Self::Text,
        }
    }
}

/// The parts every type may share, so a change of type keeps them.
struct Common {
    title: Option<String>,
    span: Option<u8>,
    icon: Option<WidgetIcon>,
    select: Select,
    metric: Option<String>,
}

/// A new widget of type `kind`, `span` columns wide, looking at the machines.
#[must_use]
pub fn blank(kind: Kind, span: u8) -> Widget {
    let hosts = Select { kind: Some(ResourceKind::Host), ..Select::default() };
    build(kind, Common { title: None, span: Some(span), icon: None, select: hosts, metric: None })
}

/// `widget` as type `kind`, keeping its title, width, what it picks and its reading where the new type has them.
#[must_use]
pub fn convert(widget: &Widget, kind: Kind) -> Widget {
    if Kind::of(widget) == kind {
        return widget.clone();
    }
    let common = Common {
        title: title(widget).cloned(),
        span: widget.span(),
        icon: widget.icon(),
        select: select(widget).cloned().unwrap_or_else(|| Select { kind: Some(ResourceKind::Host), ..Select::default() }),
        metric: metric(widget).map(str::to_owned),
    };
    build(kind, common)
}

fn build(kind: Kind, common: Common) -> Widget {
    let Common { title, span, icon, select, metric } = common;
    let reading = || metric.clone().unwrap_or_else(|| FIRST_METRIC.to_owned());
    match kind {
        Kind::Stat => Widget::Stat(Stat { title, span, icon, select, metric: metric.clone(), reduce: None }),
        Kind::Gauge => Widget::Gauge(Gauge { title, span, icon, select, metric: reading(), warn: None, critical: None }),
        Kind::Chart => Widget::Chart(Chart { title, span, icon, select, metric: reading(), hours: Some(FIRST_HOURS), limit: None }),
        Kind::Table => Widget::Table(Table { title, span, icon, select, columns: Vec::new(), limit: None }),
        Kind::Health => Widget::Health(HealthGrid { title, span, icon, select }),
        Kind::Alerts => Widget::Alerts(AlertList { title, span, icon, severity: None, limit: None }),
        Kind::Text => Widget::Text(Note { title, span, icon, text: copy::FIELD_TEXT_PLACEHOLDER.to_owned() }),
    }
}

/// Its own title, when it has one.
#[must_use]
pub fn title(widget: &Widget) -> Option<&String> {
    match widget {
        Widget::Stat(Stat { title, .. })
        | Widget::Gauge(Gauge { title, .. })
        | Widget::Chart(Chart { title, .. })
        | Widget::Table(Table { title, .. })
        | Widget::Health(HealthGrid { title, .. })
        | Widget::Alerts(AlertList { title, .. })
        | Widget::Text(Note { title, .. }) => title.as_ref(),
    }
}

/// Its title, to change.
pub fn title_mut(widget: &mut Widget) -> &mut Option<String> {
    match widget {
        Widget::Stat(Stat { title, .. })
        | Widget::Gauge(Gauge { title, .. })
        | Widget::Chart(Chart { title, .. })
        | Widget::Table(Table { title, .. })
        | Widget::Health(HealthGrid { title, .. })
        | Widget::Alerts(AlertList { title, .. })
        | Widget::Text(Note { title, .. }) => title,
    }
}

/// Its width, to change.
pub fn span_mut(widget: &mut Widget) -> &mut Option<u8> {
    match widget {
        Widget::Stat(Stat { span, .. })
        | Widget::Gauge(Gauge { span, .. })
        | Widget::Chart(Chart { span, .. })
        | Widget::Table(Table { span, .. })
        | Widget::Health(HealthGrid { span, .. })
        | Widget::Alerts(AlertList { span, .. })
        | Widget::Text(Note { span, .. }) => span,
    }
}

/// Its glyph, to change.
pub fn icon_mut(widget: &mut Widget) -> &mut Option<WidgetIcon> {
    match widget {
        Widget::Stat(Stat { icon, .. })
        | Widget::Gauge(Gauge { icon, .. })
        | Widget::Chart(Chart { icon, .. })
        | Widget::Table(Table { icon, .. })
        | Widget::Health(HealthGrid { icon, .. })
        | Widget::Alerts(AlertList { icon, .. })
        | Widget::Text(Note { icon, .. }) => icon,
    }
}

/// What it picks, for the types that pick resources.
#[must_use]
pub fn select(widget: &Widget) -> Option<&Select> {
    match widget {
        Widget::Stat(Stat { select, .. })
        | Widget::Gauge(Gauge { select, .. })
        | Widget::Chart(Chart { select, .. })
        | Widget::Table(Table { select, .. })
        | Widget::Health(HealthGrid { select, .. }) => Some(select),
        Widget::Alerts(_) | Widget::Text(_) => None,
    }
}

/// What it picks, to change.
pub fn select_mut(widget: &mut Widget) -> Option<&mut Select> {
    match widget {
        Widget::Stat(Stat { select, .. })
        | Widget::Gauge(Gauge { select, .. })
        | Widget::Chart(Chart { select, .. })
        | Widget::Table(Table { select, .. })
        | Widget::Health(HealthGrid { select, .. }) => Some(select),
        Widget::Alerts(_) | Widget::Text(_) => None,
    }
}

/// The reading it shows, for the types that show one.
#[must_use]
pub fn metric(widget: &Widget) -> Option<&str> {
    match widget {
        Widget::Stat(stat) => stat.metric.as_deref(),
        Widget::Gauge(gauge) => Some(&gauge.metric),
        Widget::Chart(chart) => Some(&chart.metric),
        Widget::Table(_) | Widget::Health(_) | Widget::Alerts(_) | Widget::Text(_) => None,
    }
}

/// Sets the reading it shows; `None` makes a number count its resources, and leaves the other types as they are.
pub fn set_metric(widget: &mut Widget, key: Option<String>) {
    match (widget, key) {
        (Widget::Stat(stat), key) => {
            if key.is_none() {
                stat.reduce = None;
            }
            stat.metric = key;
        }
        (Widget::Gauge(Gauge { metric, .. }) | Widget::Chart(Chart { metric, .. }), Some(key)) => *metric = key,
        _ => {}
    }
}

/// Moves widget `index` by `step` places, and says where it went; `None` when it is already at that end.
pub fn shift(widgets: &mut [Widget], index: usize, step: isize) -> Option<usize> {
    let to = index.checked_add_signed(step).filter(|to| *to < widgets.len())?;
    if index >= widgets.len() {
        return None;
    }
    widgets.swap(index, to);
    Some(to)
}

/// The width one step narrower (`step` below 0) or wider than `span`, in a grid of `columns`.
#[must_use]
pub fn step_width(span: u8, columns: u8, step: i8) -> u8 {
    let widths: Vec<u8> = WIDTHS.iter().map(|twelfths| scaled(*twelfths, columns)).collect();
    let next = if step < 0 { widths.iter().rev().find(|width| **width < span) } else { widths.iter().find(|width| **width > span) };
    next.copied().unwrap_or(span)
}

/// `twelfths` of a row of `columns`, at least one column.
#[must_use]
pub fn scaled(twelfths: u8, columns: u8) -> u8 {
    let columns = u16::from(columns.max(1));
    let width = (u16::from(twelfths) * columns).div_ceil(u16::from(DEFAULT_COLUMNS));
    u8::try_from(width.clamp(1, columns)).unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_type_keeps_what_carries_over() {
        let mut chart = blank(Kind::Chart, 6);
        *title_mut(&mut chart) = Some("Disk use".to_owned());
        set_metric(&mut chart, Some("used".to_owned()));
        let gauge = convert(&chart, Kind::Gauge);
        assert_eq!((title(&gauge).map(String::as_str), gauge.span(), metric(&gauge)), (Some("Disk use"), Some(6), Some("used")));
        let alerts = convert(&gauge, Kind::Alerts);
        assert_eq!((select(&alerts), alerts.span()), (None, Some(6)));
        let health = convert(&alerts, Kind::Health);
        assert_eq!(select(&health).and_then(|select| select.kind), Some(ResourceKind::Host));
    }

    #[test]
    fn a_number_without_a_reading_counts() {
        let mut stat = blank(Kind::Stat, 3);
        set_metric(&mut stat, Some("cpu".to_owned()));
        if let Widget::Stat(inner) = &mut stat {
            inner.reduce = Some(hestia_proto::Reduce::Max);
        }
        set_metric(&mut stat, None);
        assert!(matches!(&stat, Widget::Stat(inner) if inner.metric.is_none() && inner.reduce.is_none()));
    }

    #[test]
    fn widgets_move_within_the_page() {
        let mut widgets = vec![blank(Kind::Stat, 3), blank(Kind::Chart, 6), blank(Kind::Text, 12)];
        assert_eq!(shift(&mut widgets, 0, 1), Some(1));
        assert_eq!(Kind::of(&widgets[1]), Kind::Stat);
        assert_eq!(shift(&mut widgets, 0, -1), None);
        assert_eq!(shift(&mut widgets, 2, 1), None);
    }

    #[test]
    fn widths_step_through_the_shares() {
        assert_eq!(step_width(3, 12, 1), 4);
        assert_eq!(step_width(6, 12, -1), 4);
        assert_eq!(step_width(12, 12, 1), 12);
        assert_eq!(step_width(3, 12, -1), 3);
        assert_eq!(step_width(5, 12, 1), 6);
        assert_eq!(scaled(6, 24), 12);
        assert_eq!(scaled(3, 4), 1);
    }
}
