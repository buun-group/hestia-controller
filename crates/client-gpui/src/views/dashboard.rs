//! The Dashboards page: the picker and buttons, what the daemon said about the last save, then the dashboard's widgets
//! on its grid. Each row holds widgets whose spans add up to the dashboard's columns; a widget's width is its share of
//! the row. In the editor the same canvas is changed in place: each widget is chosen with a click and carries tools to
//! move, resize and remove it, an empty slot at the end adds one, and the inspector beside it holds the fields.

use gpui::{AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};
use hestia_proto::{Dashboard, Widget};

use crate::assets::Icon;
use crate::copy;
use crate::dashboards::Editing;
use crate::dashboards::shape::Kind;
use crate::theme::Theme;
use crate::views::connections::problem;
use crate::views::kit::{ICON_SM, button_danger, button_primary, button_quiet, empty_state, icon, icon_button, tip};
use crate::workspace::Workspace;

mod choices;
mod inspector;
mod widgets;

/// The space between widgets.
const GAP: f32 = 16.0;
/// The ring around the chosen widget, and the room kept for it around the others.
const RING: f32 = 2.0;
/// The add slot's height.
const SLOT_HEIGHT: f32 = 96.0;
/// The open add slot's columns of widget types.
const SLOT_COLUMNS: u16 = 3;

/// The page.
pub fn render(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let boards = &workspace.dashboards;
    let mut page = div()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(div().text_2xl().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary).child(copy::DASHBOARDS))
                .child(div().text_color(theme.text_muted).child(copy::DASHBOARDS_LEAD)),
        )
        .child(bar(workspace, theme, cx));
    page = page.children(boards.error.clone().map(|error| problem(theme, error)));
    if let Some(editing) = &boards.editing {
        let canvas = div().flex_1().min_w_0().child(grid(workspace, theme, &editing.draft, Some(editing), cx));
        return page.child(div().flex().items_start().gap(px(20.0)).child(canvas).child(inspector::render(workspace, theme, editing, cx)));
    }
    match boards.shown() {
        Some(dashboard) => page.child(grid(workspace, theme, dashboard, None, cx)),
        None if !boards.loading => page.child(empty_state(theme, Icon::Dashboard, copy::DASHBOARDS_EMPTY)),
        None => page,
    }
}

/// The picker on the left, the buttons on the right.
fn bar(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> Div {
    let boards = &workspace.dashboards;
    let open = boards.open.as_ref().map(|doc| doc.info.id.as_str());
    let hover_ink = theme.text_primary;
    let mut tabs = div().flex().flex_wrap().gap(px(2.0)).p(px(2.0)).rounded(px(7.0)).bg(theme.alpha_6);
    for info in &boards.list {
        let on = Some(info.id.as_str()) == open;
        let id = info.id.clone();
        let name = boards.editing.as_ref().filter(|editing| editing.id == info.id).map_or_else(|| info.name.clone(), |editing| editing.draft.name.clone());
        tabs = tabs.child(
            div()
                .id(SharedString::from(format!("board-{}", info.id)))
                .px(px(12.0))
                .h(px(28.0))
                .flex()
                .items_center()
                .rounded(px(5.0))
                .cursor_pointer()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(if on { theme.text_primary } else { theme.text_muted })
                .when(on, |tab| tab.bg(theme.surface_card).shadow(theme.shadow_card()))
                .when(!on, |tab| tab.hover(move |style| style.text_color(hover_ink)))
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| this.open_dashboard(id.clone(), cx))),
        );
    }
    let editing = boards.editing.is_some();
    let mut buttons = div().flex().flex_wrap().gap(px(8.0));
    if editing {
        buttons =
            buttons.child(button_primary(theme, "board-done", copy::STOP_EDITING).on_click(cx.listener(|this, _, _, cx| this.stop_editing_dashboard(cx))));
    } else {
        buttons = buttons
            .child(button_primary(theme, "board-new", copy::NEW_DASHBOARD).on_click(cx.listener(|this, _, _, cx| this.new_dashboard(cx))))
            .child(button_quiet(theme, "board-paste", copy::PASTE_DASHBOARD).on_click(cx.listener(|this, _, _, cx| this.paste_dashboard(cx))));
        if boards.open.is_some() {
            buttons = buttons.child(button_quiet(theme, "board-edit", copy::EDIT_DASHBOARD).on_click(cx.listener(|this, _, _, cx| this.edit_dashboard(cx))));
        }
    }
    if boards.open.is_some() {
        buttons = buttons.child(button_quiet(theme, "board-copy", copy::COPY_YAML).on_click(cx.listener(|this, _, _, cx| this.copy_dashboard(cx)))).child(
            button_danger(theme, "board-remove", if boards.confirm_remove { copy::REMOVE_DASHBOARD_CONFIRM } else { copy::REMOVE_DASHBOARD })
                .on_click(cx.listener(|this, _, _, cx| this.remove_dashboard(cx))),
        );
    }
    div().flex().flex_wrap().items_center().justify_between().gap(px(12.0)).when(!boards.list.is_empty(), |bar| bar.child(tabs)).child(buttons)
}

/// The widgets in rows of the dashboard's columns; with `editing`, framed for the editor and an add slot after them.
fn grid(workspace: &Workspace, theme: &Theme, dashboard: &Dashboard, editing: Option<&Editing>, cx: &mut Context<Workspace>) -> Div {
    let columns = dashboard.columns.max(1);
    let mut rows = div().flex().flex_col().gap(px(GAP));
    let mut row: Vec<AnyElement> = Vec::new();
    let mut used: u8 = 0;
    let place = |rows: Div, row: &mut Vec<AnyElement>, used: &mut u8, span: u8, element: AnyElement| {
        let mut rows = rows;
        if *used + span > columns {
            rows = rows.child(finish(std::mem::take(row), columns - *used));
            *used = 0;
        }
        row.push(cell(span, element));
        *used += span;
        rows
    };
    for (index, widget) in dashboard.widgets.iter().enumerate() {
        let span = widget.span().unwrap_or(columns).clamp(1, columns);
        let card = widgets::render(workspace, theme, index, widget);
        let element = match editing {
            Some(editing) => frame(theme, index, editing.chosen == Some(index), card, cx),
            None => card,
        };
        rows = place(rows, &mut row, &mut used, span, element);
    }
    if let Some(editing) = editing {
        // Open, the slot takes a whole row to show every type of widget.
        let span = if editing.adding { columns } else { crate::dashboards::shape::scaled(3, columns) };
        rows = place(rows, &mut row, &mut used, span, add_slot(theme, editing.adding, cx));
    }
    if !row.is_empty() {
        rows = rows.child(finish(row, columns - used));
    }
    rows
}

/// A widget in the editor: chosen with a click, then ringed, with its tools (move, resize, remove) in a row under it.
fn frame(theme: &Theme, index: usize, chosen: bool, card: AnyElement, cx: &mut Context<Workspace>) -> AnyElement {
    let tool = |id: &str, glyph: Icon, hint: &'static str| icon_button(theme, SharedString::from(format!("{id}-{index}")), glyph).tooltip(tip(hint));
    let tools = div()
        .flex()
        .flex_wrap()
        .justify_center()
        .gap(px(2.0))
        .p(px(4.0))
        .child(tool("earlier", Icon::CaretLeft, copy::MOVE_EARLIER).on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.shift_widget(index, -1, cx);
        })))
        .child(tool("later", Icon::CaretRight, copy::MOVE_LATER).on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.shift_widget(index, 1, cx);
        })))
        .child(tool("narrower", Icon::Minimise, copy::NARROWER).on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.resize_widget(index, -1, cx);
        })))
        .child(tool("wider", Icon::Add, copy::WIDER).on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.resize_widget(index, 1, cx);
        })))
        .child(tool("remove", Icon::Close, copy::REMOVE_WIDGET).on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.remove_widget(index, cx);
        })));
    div()
        .id(SharedString::from(format!("board-widget-{index}")))
        .relative()
        .cursor_pointer()
        .rounded(px(12.0 + RING))
        .when(chosen, |frame| frame.border(px(RING)).border_color(theme.text_primary))
        .when(!chosen, |frame| frame.p(px(RING)))
        .child(card)
        .when(chosen, |frame| frame.child(tools))
        .on_click(cx.listener(move |this, _, _, cx| this.choose_widget(Some(index), cx)))
        .into_any_element()
}

/// The empty slot at the end of the canvas. Closed, a button; open, every type of widget, each adding itself there.
fn add_slot(theme: &Theme, open: bool, cx: &mut Context<Workspace>) -> AnyElement {
    if open {
        let mut kinds = div().grid().grid_cols(SLOT_COLUMNS).gap(px(4.0));
        for kind in Kind::ALL {
            kinds = kinds.child(inspector::kind_option(theme, kind, cx));
        }
        return div()
            .m(px(RING))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .p(px(12.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(theme.border_faint)
            .bg(theme.surface_card)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary).child(copy::ADD_WHICH))
                    .child(button_quiet(theme, "board-add-cancel", copy::ADD_CANCEL).on_click(cx.listener(|this, _, _, cx| this.toggle_adding(cx)))),
            )
            .child(kinds)
            .into_any_element();
    }
    let hover = theme.alpha_6;
    div()
        .id("board-add")
        .m(px(RING))
        .h(px(SLOT_HEIGHT))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .rounded(px(12.0))
        .border_1()
        .border_color(theme.border_faint)
        .bg(theme.alpha_4)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .text_sm()
        .text_color(theme.text_secondary)
        .child(icon(Icon::Add, ICON_SM, theme.text_muted))
        .child(copy::ADD_WIDGET_SLOT)
        .on_click(cx.listener(|this, _, _, cx| this.toggle_adding(cx)))
        .into_any_element()
}

/// One widget's slot: it grows by its span, from no width, so the row shares out by span.
fn cell(span: u8, widget: AnyElement) -> AnyElement {
    let mut slot = div().flex().flex_col().min_w_0();
    slot.style().flex_grow = Some(f32::from(span));
    slot.style().flex_shrink = Some(1.0);
    slot.style().flex_basis = Some(px(0.0).into());
    slot.child(widget).into_any_element()
}

/// A row, with an empty slot for the columns left over so a short row's widgets keep their width.
fn finish(widgets: Vec<AnyElement>, left: u8) -> Div {
    let mut row = div().flex().items_start().gap(px(GAP)).children(widgets);
    if left > 0 {
        row = row.child(cell(left, div().into_any_element()));
    }
    row
}

/// The heading a widget shows when it has no title of its own.
pub(super) fn default_title(widget: &Widget) -> String {
    match widget {
        Widget::Stat(stat) => stat.metric.clone().unwrap_or_else(|| copy::WIDGET_STAT.to_owned()),
        Widget::Gauge(gauge) => gauge.metric.clone(),
        Widget::Chart(chart) => chart.metric.clone(),
        Widget::Table(_) => copy::WIDGET_TABLE.to_owned(),
        Widget::Health(_) => copy::WIDGET_HEALTH.to_owned(),
        Widget::Alerts(_) => copy::WIDGET_ALERTS.to_owned(),
        Widget::Text(_) => String::new(),
    }
}
