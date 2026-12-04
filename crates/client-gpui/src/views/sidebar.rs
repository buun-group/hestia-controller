//! The sidebar: the overview, then every provider grouped by family (network, storage, compute), each with its
//! resources as a tree that folds. Collapsed, it is a rail of icons; pointing at it slides it open over the main pane,
//! and it folds back when the pointer leaves, as buun-mail's. It draws whatever the daemon reports; a new adapter needs
//! nothing here.

use gpui::{
    Animation, AnimationExt, AnyElement, Context, Div, FontWeight, IntoElement, MouseButton, MouseDownEvent, ParentElement, SharedString, Stateful, Styled,
    Window, deferred, div, ease_out_quint, prelude::*, px,
};
use hestia_core::ProviderKind;
use hestia_proto::ProviderSnapshot;

use crate::assets::Icon;
use crate::copy;
use crate::theme::Theme;
use crate::views::devices::provider_rows;
use crate::views::footer;
use crate::views::frame::Corners;
use crate::views::kit::{DURATION_NORMAL, ICON_SM, dot, icon, tip};
use crate::views::saved::chosen_mark;
use crate::workspace::{Selection, Workspace};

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

/// The overview, then each family's providers.
fn list(workspace: &Workspace, theme: &Theme, rail: bool, cx: &mut Context<Workspace>) -> impl IntoElement {
    let overview_selected = workspace.selection == Selection::Overview;
    let mut list = div().id("sidebar-list").flex().flex_col().gap(px(1.0)).flex_1().overflow_y_scroll().px(px(8.0)).pt(px(8.0)).pb(px(16.0)).child(
        row(theme, "overview", overview_selected, rail)
            .when(rail, |row| row.tooltip(tip(copy::OVERVIEW)))
            .child(icon(Icon::Home, ICON_SM, if overview_selected { theme.text_primary } else { theme.text_muted }))
            .when(!rail, |row| row.child(div().flex_1().child(copy::OVERVIEW)))
            .on_click(cx.listener(|this, _, _, cx| this.select_overview(cx))),
    );
    let agents_selected = workspace.selection == Selection::Agents;
    let waiting = workspace.agents.pending().count();
    list = list.child(
        row(theme, "agents", agents_selected, rail)
            .relative()
            .when(rail, |row| row.tooltip(tip(copy::AGENTS)))
            .child(icon(Icon::Agent, ICON_SM, if agents_selected { theme.text_primary } else { theme.text_muted }))
            .when(!rail, |row| row.child(div().flex_1().child(copy::AGENTS)))
            .when(waiting > 0, |row| {
                if rail {
                    row.child(dot(theme.warning).absolute().top(px(6.0)).right(px(8.0)))
                } else {
                    row.child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(theme.warning).child(waiting.to_string()))
                }
            })
            .on_click(cx.listener(|this, _, _, cx| this.select_agents(cx))),
    );
    let connections_selected = workspace.selection == Selection::Connections;
    list = list.child(
        row(theme, "connections", connections_selected, rail)
            .when(rail, |row| row.tooltip(tip(copy::CONNECTIONS)))
            .child(icon(Icon::Connection, ICON_SM, if connections_selected { theme.text_primary } else { theme.text_muted }))
            .when(!rail, |row| row.child(div().flex_1().child(copy::CONNECTIONS)))
            .on_click(cx.listener(|this, _, _, cx| this.select_connections(cx))),
    );
    list = credentials(workspace, theme, rail, list, cx);
    let alerts_selected = workspace.selection == Selection::Alerts;
    let unseen = workspace.unseen_alerts();
    let critical = workspace.snapshot.alerts.iter().any(|alert| !alert.acknowledged && alert.severity == hestia_proto::Severity::Critical);
    let alarm = if critical { theme.danger } else { theme.warning };
    list = list.child(
        row(theme, "alerts", alerts_selected, rail)
            .relative()
            .when(rail, |row| row.tooltip(tip(copy::ALERTS)))
            .child(icon(Icon::Bell, ICON_SM, if alerts_selected { theme.text_primary } else { theme.text_muted }))
            .when(!rail, |row| row.child(div().flex_1().child(copy::ALERTS)))
            .when(unseen > 0, |row| {
                if rail {
                    row.child(dot(alarm).absolute().top(px(6.0)).right(px(8.0)))
                } else {
                    row.child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(alarm).child(unseen.to_string()))
                }
            })
            .on_click(cx.listener(|this, _, _, cx| this.select_alerts(cx))),
    );
    let jobs_selected = workspace.selection == Selection::Jobs;
    let running = workspace.jobs_running();
    list = list.child(
        row(theme, "jobs", jobs_selected, rail)
            .relative()
            .when(rail, |row| row.tooltip(tip(copy::JOBS)))
            .child(icon(Icon::Runner, ICON_SM, if jobs_selected { theme.text_primary } else { theme.text_muted }))
            .when(!rail, |row| row.child(div().flex_1().child(copy::JOBS)))
            .when(running > 0, |row| {
                if rail {
                    row.child(dot(theme.success).absolute().top(px(6.0)).right(px(8.0)))
                } else {
                    row.child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(theme.success).child(running.to_string()))
                }
            })
            .on_click(cx.listener(|this, _, _, cx| this.select_jobs(cx))),
    );
    list = sessions(workspace, theme, rail, list, cx);
    list = terminals(workspace, theme, rail, list, cx);

    for family in FAMILIES {
        let providers: Vec<&ProviderSnapshot> = workspace.snapshot.providers.iter().filter(|provider| provider.info.kind == family).collect();
        if providers.is_empty() {
            continue;
        }
        list = list.child(if rail {
            div().my(px(8.0)).mx(px(8.0)).h(px(1.0)).bg(theme.border_faint)
        } else {
            div()
                .mt(px(16.0))
                .mb(px(4.0))
                .px(px(8.0))
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_muted)
                .child(copy::provider_kind(family).to_uppercase())
        });
        for provider in providers {
            list = list.child(provider_rows(workspace, theme, provider, rail, cx));
        }
    }
    list
}

/// The Credentials row.
fn credentials(workspace: &Workspace, theme: &Theme, rail: bool, list: Stateful<Div>, cx: &mut Context<Workspace>) -> Stateful<Div> {
    let selected = workspace.selection == Selection::Credentials;
    list.child(
        row(theme, "credentials", selected, rail)
            .when(rail, |row| row.tooltip(tip(copy::CREDENTIALS_PAGE)))
            .child(icon(Icon::Key, ICON_SM, if selected { theme.text_primary } else { theme.text_muted }))
            .when(!rail, |row| row.child(div().flex_1().child(copy::CREDENTIALS_PAGE)))
            .on_click(cx.listener(|this, _, _, cx| this.select_credentials(cx))),
    )
}

/// The Sessions row, with how many are running.
fn sessions(workspace: &Workspace, theme: &Theme, rail: bool, list: Stateful<Div>, cx: &mut Context<Workspace>) -> Stateful<Div> {
    let sessions_selected = workspace.selection == Selection::Sessions;
    let live = workspace.sessions_running();
    list.child(
        row(theme, "sessions", sessions_selected, rail)
            .relative()
            .when(rail, |row| row.tooltip(tip(copy::SESSIONS)))
            .child(icon(Icon::Terminal, ICON_SM, if sessions_selected { theme.text_primary } else { theme.text_muted }))
            .when(!rail, |row| row.child(div().flex_1().child(copy::SESSIONS)))
            .when(live > 0, |row| {
                if rail {
                    row.child(dot(theme.success).absolute().top(px(6.0)).right(px(8.0)))
                } else {
                    row.child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(theme.success).child(live.to_string()))
                }
            })
            .on_click(cx.listener(|this, _, window, cx| this.select_sessions(window, cx))),
    )
}

/// The open terminals, under their own heading, when there are any.
fn terminals(workspace: &Workspace, theme: &Theme, rail: bool, mut list: Stateful<Div>, cx: &mut Context<Workspace>) -> Stateful<Div> {
    let sessions = &workspace.terminals.sessions;
    if sessions.is_empty() {
        return list;
    }
    list = list.child(if rail {
        div().my(px(8.0)).mx(px(8.0)).h(px(1.0)).bg(theme.border_faint)
    } else {
        div()
            .mt(px(16.0))
            .mb(px(4.0))
            .px(px(8.0))
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.text_muted)
            .child(copy::TERMINALS.to_uppercase())
    });
    for session in sessions {
        let id = session.id;
        let selected = workspace.selection == Selection::Terminal(id);
        let live = !matches!(session.stage, crate::terminal::Stage::Ended(_));
        let name = session.shell.label.clone();
        list = list.child(
            row(theme, SharedString::from(format!("terminal-{id}")), selected, rail)
                .when(rail, |row| row.tooltip(tip(name.clone())))
                .child(chosen_mark(
                    theme,
                    session.shell.icon.as_deref(),
                    None,
                    Icon::Terminal,
                    ICON_SM,
                    if selected { theme.text_primary } else { theme.text_muted },
                ))
                .when(!rail, |row| row.child(div().flex_1().min_w_0().truncate().child(name.clone())))
                .when(!rail, |row| row.child(dot(if live { theme.success } else { theme.text_muted })))
                .on_click(cx.listener(move |this, _, window, cx| this.show_terminal(id, window, cx))),
        );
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
