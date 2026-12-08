//! One dashboard widget as a card: its heading, then what `dashboards/eval.rs` worked out from the snapshot, drawn as
//! a number, a bar, small charts, a table, health dots, the alerts or words.

use gpui::{AnyElement, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px, relative};
use hestia_core::Health;
use hestia_proto::{AlertList, Chart, Gauge, HISTORY_MAX_HOURS, HealthGrid, Note, Severity, Stat, Table, Widget};

use crate::copy;
use crate::dashboards::CHART_LIMIT;
use crate::dashboards::eval::{self, Cell, DEFAULT_COLUMNS, Level};
use crate::format;
use crate::theme::Theme;
use crate::views::chart::chart;
use crate::views::kit::{ICON_SM, card, dot, health_colors, icon, mono};

use super::choices::glyph;
use crate::workspace::Workspace;

/// A gauge bar's height.
const BAR: f32 = 8.0;
/// The fewest samples worth a chart.
const MIN_SAMPLES: usize = 2;
/// A table's rows when it does not say, and an alert list's.
const TABLE_ROWS: u16 = 50;
const ALERT_ROWS: u16 = 10;

/// Widget number `index` of the open dashboard.
pub fn render(workspace: &Workspace, theme: &Theme, index: usize, widget: &Widget) -> AnyElement {
    let title = match widget {
        Widget::Stat(Stat { title, .. })
        | Widget::Gauge(Gauge { title, .. })
        | Widget::Chart(Chart { title, .. })
        | Widget::Table(Table { title, .. })
        | Widget::Health(HealthGrid { title, .. })
        | Widget::Alerts(AlertList { title, .. })
        | Widget::Text(Note { title, .. }) => title.clone().unwrap_or_else(|| super::default_title(widget)),
    };
    let body = match widget {
        Widget::Stat(stat) => stat_body(workspace, theme, stat),
        Widget::Gauge(gauge) => gauge_body(workspace, theme, gauge),
        Widget::Chart(chart) => chart_body(workspace, theme, index, chart),
        Widget::Table(table) => table_body(workspace, theme, table),
        Widget::Health(grid) => health_body(workspace, theme, grid),
        Widget::Alerts(list) => alerts_body(workspace, theme, list),
        Widget::Text(note) => text_body(theme, note),
    };
    card(theme)
        .min_w_0()
        .when(!title.is_empty() || widget.icon().is_some(), |card| {
            card.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .min_w_0()
                    .children(widget.icon().map(|chosen| icon(glyph(chosen), ICON_SM, theme.text_secondary)))
                    .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_muted).truncate().child(title.to_uppercase())),
            )
        })
        .child(body)
        .into_any_element()
}

fn nothing(theme: &Theme) -> Div {
    div().text_sm().text_color(theme.text_muted).child(copy::WIDGET_EMPTY)
}

fn stat_body(workspace: &Workspace, theme: &Theme, stat: &Stat) -> Div {
    match eval::stat(&workspace.snapshot, stat) {
        Some((value, unit)) => mono(format::metric(value, unit)).text_3xl().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary),
        None => nothing(theme),
    }
}

fn gauge_body(workspace: &Workspace, theme: &Theme, gauge: &Gauge) -> Div {
    let Some(read) = eval::gauge(&workspace.snapshot, gauge) else { return nothing(theme) };
    let ink = match eval::level(gauge, read.share) {
        Level::Fine => theme.text_primary,
        Level::Warn => theme.warning,
        Level::Critical => theme.danger,
    };
    let limit = read.metric.max.map(|max| format::metric(max, read.metric.unit));
    let value = match limit {
        Some(limit) => format!("{} of {limit}", format::metric(read.metric.value, read.metric.unit)),
        None => format::metric(read.metric.value, read.metric.unit),
    };
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .justify_between()
                .gap(px(12.0))
                .text_sm()
                .child(div().truncate().text_color(theme.text_secondary).child(read.picked.resource.name.clone()))
                .child(mono(value).text_color(theme.text_primary)),
        )
        .child(
            #[expect(clippy::cast_possible_truncation, reason = "a share of a bar")]
            div()
                .h(px(BAR))
                .w_full()
                .rounded(px(BAR / 2.0))
                .bg(theme.alpha_8)
                .child(div().h_full().rounded(px(BAR / 2.0)).bg(ink).w(relative((read.share / 100.0) as f32))),
        )
}

fn chart_body(workspace: &Workspace, theme: &Theme, index: usize, widget: &Chart) -> Div {
    let hours = widget.hours.unwrap_or(1).clamp(1, HISTORY_MAX_HOURS);
    let picked = eval::pick(&workspace.snapshot, &widget.select);
    let mut charts = div().flex().flex_wrap().gap(px(20.0));
    let mut drawn = 0;
    for (nth, picked) in picked.iter().take(usize::from(widget.limit.unwrap_or(CHART_LIMIT))).enumerate() {
        let Some(metric) = picked.metric(&widget.metric) else { continue };
        let history = workspace.dashboards.history.get(&(picked.resource.id.clone(), hours));
        let Some(series) = history.and_then(|(_, series)| series.iter().find(|series| series.key == widget.metric)) else { continue };
        if series.samples.len() < MIN_SAMPLES {
            continue;
        }
        drawn += 1;
        let label = div().truncate().text_color(theme.text_secondary).child(format!("{} \u{b7} {}", picked.provider.info.label, picked.resource.name));
        charts = charts.child(chart(theme, SharedString::from(format!("board-chart-{index}-{nth}")), label, metric, series, hours));
    }
    if drawn == 0 { nothing(theme) } else { charts }
}

fn table_body(workspace: &Workspace, theme: &Theme, table: &Table) -> Div {
    let picked = eval::pick(&workspace.snapshot, &table.select);
    if picked.is_empty() {
        return nothing(theme);
    }
    let columns: Vec<String> = if table.columns.is_empty() { DEFAULT_COLUMNS.map(str::to_owned).to_vec() } else { table.columns.clone() };
    let header = columns.iter().fold(div().flex().gap(px(12.0)).pb(px(6.0)), |row, column| {
        row.child(div().flex_1().min_w_0().truncate().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_muted).child(column.to_uppercase()))
    });
    let mut rows = div().flex().flex_col().text_sm().child(header);
    for picked in picked.iter().take(usize::from(table.limit.unwrap_or(TABLE_ROWS))) {
        let row = columns.iter().fold(div().flex().items_center().gap(px(12.0)).py(px(6.0)).border_t_1().border_color(theme.border_faint), |row, column| {
            let shown = match eval::cell(picked, column) {
                Cell::Text(text) => div().truncate().text_color(theme.text_primary).child(text),
                Cell::Health(health) => health_word(theme, health),
                Cell::Reading(metric) => mono(format::metric(metric.value, metric.unit)).text_color(theme.text_primary),
                Cell::Empty => div().text_color(theme.text_muted).child("\u{2013}"),
            };
            row.child(div().flex_1().min_w_0().child(shown))
        });
        rows = rows.child(row);
    }
    rows
}

fn health_body(workspace: &Workspace, theme: &Theme, grid: &HealthGrid) -> Div {
    let picked = eval::pick(&workspace.snapshot, &grid.select);
    if picked.is_empty() {
        return nothing(theme);
    }
    picked.iter().fold(div().flex().flex_wrap().gap(px(8.0)), |chips, picked| {
        chips.child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .px(px(8.0))
                .h(px(26.0))
                .rounded(px(6.0))
                .bg(theme.alpha_6)
                .text_sm()
                .text_color(theme.text_primary)
                .child(dot(health_colors(theme, picked.resource.health).0))
                .child(picked.resource.name.clone()),
        )
    })
}

fn alerts_body(workspace: &Workspace, theme: &Theme, list: &AlertList) -> Div {
    let floor = list.severity.unwrap_or(Severity::Warning);
    let alerts: Vec<_> = workspace.snapshot.alerts.iter().filter(|alert| alert.severity >= floor).take(usize::from(list.limit.unwrap_or(ALERT_ROWS))).collect();
    if alerts.is_empty() {
        return div().text_sm().text_color(theme.text_muted).child(copy::WIDGET_NO_ALERTS);
    }
    alerts.into_iter().fold(div().flex().flex_col().text_sm(), |rows, alert| {
        let ink = if alert.severity == Severity::Critical { theme.danger } else { theme.warning };
        rows.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .py(px(6.0))
                .border_t_1()
                .border_color(theme.border_faint)
                .child(dot(ink))
                .child(div().flex_1().min_w_0().truncate().text_color(theme.text_primary).child(alert.title.clone()))
                .child(div().flex_none().text_xs().text_color(theme.text_muted).child(alert.detail.clone())),
        )
    })
}

fn text_body(theme: &Theme, note: &Note) -> Div {
    note.text.split("\n\n").fold(div().flex().flex_col().gap(px(8.0)).text_sm().text_color(theme.text_secondary), |body, paragraph| {
        body.child(div().child(paragraph.trim().replace('\n', " ")))
    })
}

fn health_word(theme: &Theme, health: Health) -> Div {
    div().flex().items_center().gap(px(6.0)).child(dot(health_colors(theme, health).0)).child(div().text_color(theme.text_primary).child(copy::health(health)))
}
