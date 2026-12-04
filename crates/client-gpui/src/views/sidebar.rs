//! The sidebar: the overview, then every provider grouped by family (network, storage, compute), each with its
//! resources as a tree that folds. Collapsed, it is a rail of icons; pointing at it slides it open over the main pane,
//! and it folds back when the pointer leaves, as buun-mail's. It draws whatever the daemon reports; a new adapter needs
//! nothing here.

use gpui::{
    Animation, AnimationExt, AnyElement, Context, Div, IntoElement, MouseButton, MouseDownEvent, ParentElement, SharedString, Stateful, Styled, Window,
    deferred, div, ease_out_quint, prelude::*, px,
};
use hestia_core::ProviderKind;
use hestia_proto::ProviderSnapshot;

use crate::copy;
use crate::theme::Theme;
use crate::views::devices::{family_icon, provider_rows};
use crate::views::footer;
use crate::views::frame::Corners;
use crate::views::kit::{DURATION_NORMAL, tip};
use crate::workspace::Workspace;

mod nav;

/// The rail's width: one icon row.
pub const RAIL_WIDTH: f32 = 52.0;
/// Families in the order the sidebar shows them.
const FAMILIES: [ProviderKind; 5] = [ProviderKind::Services, ProviderKind::Network, ProviderKind::Storage, ProviderKind::Compute, ProviderKind::Provisioning];
/// Paints the peeking sidebar over the main pane, under dialogs and popovers.
const PEEK_PRIORITY: usize = 1;
/// The grab strip on the open sidebar's edge.
const EDGE_WIDTH: f32 = 6.0;

/// The sidebar. Open, it takes its place in the row; collapsed, it keeps a rail-wide slot and draws over the main pane
/// when it peeks, so nothing beside it moves.
pub fn render(workspace: &Workspace, theme: &Theme, window: &Window, cx: &mut Context<Workspace>) -> AnyElement {
    let collapsed = workspace.chrome.collapsed(window);
    let rail = workspace.chrome.rail(window);
    let peek = workspace.chrome.peek;
    let width = workspace.sidebar_width();
    let (from, to) = if rail { (width, RAIL_WIDTH) } else { (RAIL_WIDTH, width) };
    let animation_id = SharedString::from(format!("sidebar-{collapsed}-{peek}"));

    let panel = Corners::of(window)
        .round(div(), Corners::BOTTOM_LEFT)
        .id("sidebar")
        .relative()
        .flex()
        .flex_col()
        .h_full()
        .overflow_hidden()
        .bg(theme.surface_sunken)
        .border_r_1()
        .border_color(theme.border_faint)
        .when(collapsed && peek, |panel| panel.shadow(theme.shadow_dialog()))
        .when(collapsed, |panel| panel.on_hover(cx.listener(|this, hovered: &bool, _, cx| this.set_peek(*hovered, cx))))
        .child(list(workspace, theme, rail, cx))
        .child(footer::render(theme, rail, (!rail).then(|| footer::tools(workspace, theme, window, cx))))
        .when(!collapsed, |panel| panel.child(edge(workspace, theme, cx)))
        .with_animation(animation_id, Animation::new(DURATION_NORMAL).with_easing(ease_out_quint()), move |panel, delta| {
            panel.w(px(from + (to - from) * delta))
        });

    if collapsed {
        div()
            .relative()
            .flex_none()
            .w(px(RAIL_WIDTH))
            .h_full()
            .child(deferred(div().absolute().top_0().left_0().h_full().child(panel)).with_priority(PEEK_PRIORITY))
            .into_any_element()
    } else {
        div().flex_none().h_full().child(panel).into_any_element()
    }
}

/// The open sidebar's edge: drag it to resize, double click it for the default width.
fn edge(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let grab = theme.alpha_8;
    div()
        .id("sidebar-edge")
        .absolute()
        .top_0()
        .right_0()
        .h_full()
        .w(px(EDGE_WIDTH))
        .cursor_col_resize()
        .when(workspace.chrome.resizing.is_some(), |strip| strip.bg(grab))
        .hover(move |style| style.bg(grab))
        .tooltip(tip(copy::RESIZE_SIDEBAR))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, event: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                if event.click_count > 1 {
                    this.reset_sidebar_width(cx);
                } else {
                    this.start_resize(f32::from(event.position.x), cx);
                }
            }),
        )
}

/// The pages by category, the open terminals, then each family's providers under its heading.
fn list(workspace: &Workspace, theme: &Theme, rail: bool, cx: &mut Context<Workspace>) -> impl IntoElement {
    let mut list = div().id("sidebar-list").flex().flex_col().gap(px(1.0)).flex_1().overflow_y_scroll().px(px(8.0)).pt(px(8.0)).pb(px(16.0));
    list = nav::pages(workspace, theme, rail, list, cx);
    list = nav::terminals(workspace, theme, rail, list, cx);
    for family in FAMILIES {
        let providers: Vec<&ProviderSnapshot> = workspace.snapshot.providers.iter().filter(|provider| provider.info.kind == family).collect();
        if providers.is_empty() {
            continue;
        }
        list = list.child(nav::heading(theme, rail, family_icon(family), copy::provider_kind(family)));
        for provider in providers {
            list = list.child(provider_rows(workspace, theme, provider, rail, cx));
        }
    }
    list
}

/// A sidebar row: 30px tall, rounded, washed when selected or hovered. On the rail its icon sits centred.
pub(super) fn row(theme: &Theme, id: impl Into<gpui::ElementId>, selected: bool, rail: bool) -> Stateful<Div> {
    let hover = theme.alpha_4;
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.0))
        .h(px(30.0))
        .px(px(8.0))
        .rounded(px(6.0))
        .cursor_pointer()
        .text_sm()
        .text_color(if selected { theme.text_primary } else { theme.text_secondary })
        .when(rail, |row| row.justify_center().px_0())
        .when(selected, |row| row.bg(theme.alpha_8))
        .when(!selected, |row| row.hover(move |style| style.bg(hover)))
}

/// Where a family sits in the sidebar's order, for anything listing providers.
pub fn family_rank(kind: ProviderKind) -> usize {
    FAMILIES.iter().position(|family| *family == kind).unwrap_or(FAMILIES.len())
}
