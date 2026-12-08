//! The inspector's choices for the options some widget types have (a table's columns, how a number combines, a chart's
//! range, which alerts show), the widget's icon, and the chips every choice is drawn with.

use gpui::{Context, Div, ParentElement, SharedString, Stateful, Styled, div, prelude::*, px};
use hestia_proto::{Reduce, Severity, Widget, WidgetIcon};

use crate::assets::Icon;
use crate::copy;
use crate::dashboards::{eval, options, shape};
use crate::theme::Theme;
use crate::views::connections::field;
use crate::views::kit::{ICON_SM, icon};
use crate::workspace::Workspace;

/// An icon choice's size.
const ICON_CHIP: f32 = 28.0;
/// Chart ranges offered, in hours.
const RANGES: [(u64, &str); 5] = [(1, copy::RANGE_HOUR), (6, copy::RANGE_SIX), (24, copy::RANGE_DAY), (72, copy::RANGE_THREE_DAYS), (168, copy::RANGE_WEEK)];
/// Table columns that are not readings or facts.
const BUILT_IN: [(&str, &str); 4] =
    [("name", copy::COLUMN_NAME), ("health", copy::COLUMN_HEALTH), ("kind", copy::COLUMN_KIND), ("provider", copy::COLUMN_PROVIDER)];

/// The table's columns: built-ins, readings and facts, each on or off, kept in the order turned on.
pub(super) fn columns(theme: &Theme, widget: &Widget, picked: &[eval::Picked<'_>], cx: &mut Context<Workspace>) -> Div {
    let Widget::Table(table) = widget else { return div() };
    let shown: Vec<String> = if table.columns.is_empty() { eval::DEFAULT_COLUMNS.map(str::to_owned).to_vec() } else { table.columns.clone() };
    let mut offered: Vec<(String, String)> = BUILT_IN.iter().map(|(key, label)| ((*key).to_owned(), (*label).to_owned())).collect();
    offered.extend(options::readings(picked));
    offered.extend(options::facts(picked).into_iter().map(|fact| (fact.clone(), fact)));
    field(
        theme,
        copy::FIELD_COLUMNS,
        chips(offered.into_iter().enumerate().map(|(nth, (key, label))| {
            let on = shown.iter().any(|column| column.eq_ignore_ascii_case(&key));
            let base = shown.clone();
            chip(theme, format!("column-{nth}"), label, on, None).on_click(cx.listener(move |this, _, _, cx| {
                let mut next = base.clone();
                if on {
                    next.retain(|column| !column.eq_ignore_ascii_case(&key));
                } else {
                    next.push(key.clone());
                }
                this.change_widget(
                    move |widget| {
                        if let Widget::Table(table) = widget {
                            table.columns = next;
                        }
                    },
                    cx,
                );
            }))
        })),
    )
}

pub(super) fn combine(theme: &Theme, reduce: Option<Reduce>, cx: &mut Context<Workspace>) -> Div {
    let current = reduce.unwrap_or(Reduce::Avg);
    let offered = [(Reduce::Sum, copy::COMBINE_SUM), (Reduce::Avg, copy::COMBINE_AVG), (Reduce::Min, copy::COMBINE_MIN), (Reduce::Max, copy::COMBINE_MAX)];
    field(
        theme,
        copy::FIELD_COMBINE,
        chips(offered.into_iter().map(|(each, label)| {
            chip(theme, format!("combine-{label}"), label, each == current, None).on_click(cx.listener(move |this, _, _, cx| {
                this.change_widget(
                    move |widget| {
                        if let Widget::Stat(stat) = widget {
                            stat.reduce = Some(each);
                        }
                    },
                    cx,
                );
            }))
        })),
    )
}

pub(super) fn range(theme: &Theme, hours: Option<u64>, cx: &mut Context<Workspace>) -> Div {
    let current = hours.unwrap_or(1);
    field(
        theme,
        copy::FIELD_RANGE,
        chips(RANGES.into_iter().map(|(each, label)| {
            chip(theme, format!("range-{each}"), label, each == current, None).on_click(cx.listener(move |this, _, _, cx| {
                this.change_widget(
                    move |widget| {
                        if let Widget::Chart(chart) = widget {
                            chart.hours = Some(each);
                        }
                    },
                    cx,
                );
            }))
        })),
    )
}

pub(super) fn severity(theme: &Theme, severity: Option<Severity>, cx: &mut Context<Workspace>) -> Div {
    let current = severity.unwrap_or(Severity::Warning);
    let offered = [(Severity::Warning, copy::SEVERITY_WARNING), (Severity::Critical, copy::SEVERITY_CRITICAL)];
    field(
        theme,
        copy::FIELD_SEVERITY,
        chips(offered.into_iter().map(|(each, label)| {
            chip(theme, format!("severity-{label}"), label, each == current, None).on_click(cx.listener(move |this, _, _, cx| {
                this.change_widget(
                    move |widget| {
                        if let Widget::Alerts(list) = widget {
                            list.severity = Some(each);
                        }
                    },
                    cx,
                );
            }))
        })),
    )
}

/// The glyph to draw for a widget's icon.
pub(super) fn glyph(chosen: WidgetIcon) -> Icon {
    match chosen {
        WidgetIcon::Server => Icon::Host,
        WidgetIcon::Desktop => Icon::Desktop,
        WidgetIcon::Cpu => Icon::Cpu,
        WidgetIcon::Memory => Icon::Memory,
        WidgetIcon::Disk => Icon::Disk,
        WidgetIcon::Gpu => Icon::Gpu,
        WidgetIcon::Temperature => Icon::Temperature,
        WidgetIcon::Network => Icon::Network,
        WidgetIcon::Cluster => Icon::Cluster,
        WidgetIcon::Pod => Icon::Pod,
        WidgetIcon::Workload => Icon::Workload,
        WidgetIcon::Container => Icon::Container,
        WidgetIcon::Runner => Icon::Runner,
        WidgetIcon::Pool => Icon::Pool,
        WidgetIcon::Cloud => Icon::Cloud,
        WidgetIcon::Warning => Icon::Warning,
        WidgetIcon::Bell => Icon::Bell,
        WidgetIcon::Check => Icon::CheckCircle,
        WidgetIcon::Timer => Icon::Timer,
        WidgetIcon::Lightning => Icon::Action,
        WidgetIcon::Shield => Icon::Approval,
        WidgetIcon::Globe => Icon::Gateway,
    }
}

/// The widget's icon: a square for each glyph, the chosen one on; choosing it again takes it away.
pub(super) fn icons(theme: &Theme, current: Option<WidgetIcon>, cx: &mut Context<Workspace>) -> Div {
    let hover = theme.alpha_6;
    field(
        theme,
        copy::FIELD_ICON,
        chips(WidgetIcon::ALL.into_iter().enumerate().map(|(nth, each)| {
            let on = current == Some(each);
            let ink = if on { theme.action_primary_text } else { theme.text_secondary };
            div()
                .id(SharedString::from(format!("icon-{nth}")))
                .flex()
                .items_center()
                .justify_center()
                .size(px(ICON_CHIP))
                .rounded(px(6.0))
                .cursor_pointer()
                .when(on, |square| square.bg(theme.action_primary))
                .when(!on, |square| square.border_1().border_color(theme.border_faint).hover(move |style| style.bg(hover)))
                .child(icon(glyph(each), ICON_SM, ink))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change_widget(move |widget| *shape::icon_mut(widget) = if on { None } else { Some(each) }, cx);
                }))
        })),
    )
}

/// Chips in a wrapping row.
pub(super) fn chips(items: impl IntoIterator<Item = Stateful<Div>>) -> Div {
    div().flex().flex_wrap().gap(px(6.0)).children(items)
}

/// One choice: the dark plate when on, a quiet outline when off.
pub(super) fn chip(theme: &Theme, id: String, label: impl Into<SharedString>, on: bool, glyph: Option<Icon>) -> Stateful<Div> {
    let (ink, hover) = (if on { theme.action_primary_text } else { theme.text_secondary }, theme.alpha_6);
    div()
        .id(SharedString::from(id))
        .flex()
        .items_center()
        .gap(px(6.0))
        .h(px(28.0))
        .px(px(10.0))
        .rounded(px(6.0))
        .cursor_pointer()
        .text_sm()
        .text_color(ink)
        .when(on, |chip| chip.bg(theme.action_primary))
        .when(!on, |chip| chip.border_1().border_color(theme.border_faint).hover(move |style| style.bg(hover)))
        .children(glyph.map(|glyph| icon(glyph, ICON_SM, ink)))
        .child(label.into())
}
