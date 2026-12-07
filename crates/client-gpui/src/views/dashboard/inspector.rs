//! The panel beside the canvas while a dashboard is edited. With no widget chosen: the page's name and the widgets to
//! add. With one chosen: its type, title and width, what it picks (from, kind, name, health), its reading, and the
//! options its type has, each a row of chips built from what the lab has now.

use gpui::{Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};
use hestia_core::Health;
use hestia_proto::Widget;

use crate::assets::Icon;
use crate::copy;
use crate::dashboards::shape::{self, Kind, WIDTHS};
use crate::dashboards::{Editing, eval, options};
use crate::theme::Theme;
use crate::views::connections::field;
use crate::views::kit::{button_quiet, card, icon_button, tile, tip};

use super::choices::{chip, chips, columns, combine, icons, range, severity};
use crate::workspace::Workspace;

/// The panel's width.
pub const WIDTH: f32 = 320.0;
/// The healths a widget can filter on.
const HEALTHS: [Health; 4] = [Health::Healthy, Health::Degraded, Health::Down, Health::Stopped];
/// The panel, or a slim rail with the button that brings it back while it is tucked away.
pub fn render(workspace: &Workspace, theme: &Theme, editing: &Editing, cx: &mut Context<Workspace>) -> Div {
    if editing.tucked {
        return card(theme).flex_none().p(px(6.0)).child(
            icon_button(theme, "panel-show", Icon::CaretLeft).tooltip(tip(copy::SHOW_PANEL)).on_click(cx.listener(|this, _, _, cx| this.toggle_inspector(cx))),
        );
    }
    let panel = card(theme).w(px(WIDTH)).flex_none().gap(px(16.0));
    match editing.chosen.and_then(|at| editing.draft.widgets.get(at)) {
        Some(widget) => chosen(workspace, theme, editing, widget, cx, panel),
        None => page(theme, editing, cx, panel),
    }
}

fn heading(theme: &Theme, text: &'static str) -> Div {
    div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary).child(text)
}

/// The button that tucks the panel away.
fn tuck(theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    icon_button(theme, "panel-hide", Icon::CaretRight).tooltip(tip(copy::HIDE_PANEL)).on_click(cx.listener(|this, _, _, cx| this.toggle_inspector(cx)))
}

/// The page's own settings, while no widget is chosen.
fn page(theme: &Theme, editing: &Editing, cx: &mut Context<Workspace>, panel: Div) -> Div {
    panel
        .child(div().flex().items_center().justify_between().child(heading(theme, copy::DASHBOARD_SETTINGS)).child(tuck(theme, cx)))
        .child(field(theme, copy::DASHBOARD_NAME, editing.name.clone()))
        .child(div().text_xs().text_color(theme.text_muted).child(copy::PAGE_HINT))
}

/// One type of widget to add: its glyph, name and what it shows. Adds it.
pub(super) fn kind_option(theme: &Theme, kind: Kind, cx: &mut Context<Workspace>) -> impl IntoElement {
    let (name, lead, glyph) = describe(kind);
    let hover = theme.alpha_6;
    div()
        .id(SharedString::from(format!("add-{name}")))
        .flex()
        .items_center()
        .gap(px(10.0))
        .p(px(8.0))
        .rounded(px(8.0))
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(tile(theme, glyph, theme.text_secondary))
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(div().text_sm().font_weight(FontWeight::MEDIUM).text_color(theme.text_primary).child(name))
                .child(div().text_xs().text_color(theme.text_muted).child(lead)),
        )
        .on_click(cx.listener(move |this, _, _, cx| this.add_widget(kind, cx)))
}

/// The chosen widget's fields.
fn chosen(workspace: &Workspace, theme: &Theme, editing: &Editing, widget: &Widget, cx: &mut Context<Workspace>, panel: Div) -> Div {
    let kind = Kind::of(widget);
    let mut panel = panel
        .child(
            div().flex().items_center().justify_between().child(heading(theme, describe(kind).0)).child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(button_quiet(theme, "inspector-done", copy::WIDGET_DONE).on_click(cx.listener(|this, _, _, cx| this.choose_widget(None, cx))))
                    .child(tuck(theme, cx)),
            ),
        )
        .child(field(
            theme,
            copy::FIELD_TYPE,
            chips(Kind::ALL.iter().map(|&each| {
                let (name, _, glyph) = describe(each);
                chip(theme, format!("type-{name}"), name, each == kind, Some(glyph)).on_click(cx.listener(move |this, _, _, cx| this.retype_widget(each, cx)))
            })),
        ));
    if kind == Kind::Text {
        panel = panel.child(field(theme, copy::FIELD_TEXT, editing.words.clone()));
    }
    panel = panel.child(field(theme, copy::FIELD_TITLE, editing.title.clone())).child(icons(theme, widget.icon(), cx)).child(width(theme, editing, widget, cx));
    if let Some(select) = shape::select(widget) {
        panel = panel.child(picking(workspace, theme, editing, select, cx));
        let picked = eval::pick(&workspace.snapshot, select);
        if matches!(kind, Kind::Stat | Kind::Gauge | Kind::Chart) {
            panel = panel.child(reading(theme, widget, &picked, cx));
        }
        if kind == Kind::Table {
            panel = panel.child(columns(theme, widget, &picked, cx));
        }
    }
    match widget {
        Widget::Stat(stat) if stat.metric.is_some() => panel.child(combine(theme, stat.reduce, cx)),
        Widget::Chart(chart) => panel.child(range(theme, chart.hours, cx)),
        Widget::Alerts(list) => panel.child(severity(theme, list.severity, cx)),
        _ => panel,
    }
}

fn width(theme: &Theme, editing: &Editing, widget: &Widget, cx: &mut Context<Workspace>) -> Div {
    let columns = editing.draft.columns;
    let span = widget.span().unwrap_or(columns);
    let labels = [copy::WIDTH_QUARTER, copy::WIDTH_THIRD, copy::WIDTH_HALF, copy::WIDTH_TWO_THIRDS, copy::WIDTH_FULL];
    field(
        theme,
        copy::FIELD_WIDTH,
        chips(WIDTHS.iter().zip(labels).map(|(&twelfths, label)| {
            let wanted = shape::scaled(twelfths, columns);
            chip(theme, format!("width-{twelfths}"), label, wanted == span, None)
                .on_click(cx.listener(move |this, _, _, cx| this.change_widget(move |widget| *shape::span_mut(widget) = Some(wanted), cx)))
        })),
    )
}

/// From, kind, name and health, and how many resources that picks.
fn picking(workspace: &Workspace, theme: &Theme, editing: &Editing, select: &hestia_proto::Select, cx: &mut Context<Workspace>) -> Div {
    let providers = workspace.snapshot.providers.iter().map(|provider| (provider.info.id.clone(), provider.info.label.clone()));
    let from = std::iter::once((None, copy::ANY.to_owned())).chain(providers.map(|(id, label)| (Some(id), label)));
    let from = chips(from.enumerate().map(|(nth, (id, label))| {
        let on = match (&id, &select.provider) {
            (None, None) => true,
            (Some(id), Some(wanted)) => id.eq_ignore_ascii_case(wanted) || label.eq_ignore_ascii_case(wanted),
            _ => false,
        };
        chip(theme, format!("from-{nth}"), label, on, None).on_click(cx.listener(move |this, _, _, cx| {
            let id = id.clone();
            this.change_widget(move |widget| set_select(widget, |select| select.provider = id), cx);
        }))
    }));
    let kinds = std::iter::once(None).chain(options::kinds(&workspace.snapshot, select).into_iter().map(Some));
    let kinds = chips(kinds.map(|kind| {
        let label = kind.map_or(copy::ANY, copy::resource_kind);
        chip(theme, format!("kind-{label}"), label, kind == select.kind, None)
            .on_click(cx.listener(move |this, _, _, cx| this.change_widget(move |widget| set_select(widget, |select| select.kind = kind), cx)))
    }));
    let healths = chips(std::iter::once(None).chain(HEALTHS.into_iter().map(Some)).map(|health| {
        let label = health.map_or(copy::ANY, copy::health);
        chip(theme, format!("health-{label}"), label, health == select.health, None)
            .on_click(cx.listener(move |this, _, _, cx| this.change_widget(move |widget| set_select(widget, |select| select.health = health), cx)))
    }));
    let count = eval::pick(&workspace.snapshot, select).len();
    div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(field(theme, copy::FIELD_FROM, from))
        .child(field(theme, copy::FIELD_KIND, kinds))
        .child(field(theme, copy::FIELD_MATCHES, editing.filter.clone()))
        .child(field(theme, copy::FIELD_HEALTH, healths))
        .child(div().text_xs().text_color(theme.text_muted).child(copy::picks(count)))
}

/// The readings the picked resources carry; a number may count them instead.
fn reading(theme: &Theme, widget: &Widget, picked: &[eval::Picked<'_>], cx: &mut Context<Workspace>) -> Div {
    let current = shape::metric(widget);
    let mut offered: Vec<(Option<String>, String)> = options::readings(picked).into_iter().map(|(key, label)| (Some(key), label)).collect();
    if matches!(widget, Widget::Stat(_)) {
        offered.insert(0, (None, copy::COUNT_THEM.to_owned()));
    }
    if let Some(current) = current
        && !offered.iter().any(|(key, _)| key.as_deref() == Some(current))
    {
        offered.push((Some(current.to_owned()), current.to_owned()));
    }
    if offered.is_empty() {
        return field(theme, copy::FIELD_READING, div().text_xs().text_color(theme.text_muted).child(copy::NO_READINGS));
    }
    field(
        theme,
        copy::FIELD_READING,
        chips(offered.into_iter().enumerate().map(|(nth, (key, label))| {
            let on = key.as_deref() == current;
            chip(theme, format!("reading-{nth}"), label, on, None).on_click(cx.listener(move |this, _, _, cx| {
                let key = key.clone();
                this.change_widget(move |widget| shape::set_metric(widget, key), cx);
            }))
        })),
    )
}

/// Changes what `widget` picks, for the types that pick.
fn set_select(widget: &mut Widget, change: impl FnOnce(&mut hestia_proto::Select)) {
    if let Some(select) = shape::select_mut(widget) {
        change(select);
    }
}

/// A type's name, what it shows, and its glyph.
pub(super) fn describe(kind: Kind) -> (&'static str, &'static str, Icon) {
    match kind {
        Kind::Stat => (copy::KIND_STAT, copy::KIND_STAT_LEAD, Icon::Stat),
        Kind::Gauge => (copy::KIND_GAUGE, copy::KIND_GAUGE_LEAD, Icon::Gauge),
        Kind::Chart => (copy::KIND_CHART, copy::KIND_CHART_LEAD, Icon::LineChart),
        Kind::Table => (copy::KIND_TABLE, copy::KIND_TABLE_LEAD, Icon::Table),
        Kind::Health => (copy::KIND_HEALTH, copy::KIND_HEALTH_LEAD, Icon::HealthGrid),
        Kind::Alerts => (copy::KIND_ALERTS, copy::KIND_ALERTS_LEAD, Icon::Bell),
        Kind::Text => (copy::KIND_TEXT, copy::KIND_TEXT_LEAD, Icon::Words),
    }
}
