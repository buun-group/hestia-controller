//! The sidebar: the overview, then every provider grouped by family (network, storage, compute), each with its
//! resources as a tree that folds. Collapsed, it is a rail of icons; pointing at it slides it open over the main pane,
//! and it folds back when the pointer leaves, as buun-mail's. It draws whatever the daemon reports; a new adapter needs
//! nothing here.

use gpui::{
    Animation, AnimationExt, AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Stateful, Styled, Window, deferred, div,
    ease_out_quint, prelude::*, px,
};
use hestia_core::{Health, ProviderKind};
use hestia_proto::ProviderSnapshot;

use crate::assets::Icon;
use crate::copy;
use crate::theme::Theme;
use crate::views::footer;
use crate::views::frame::Corners;
use crate::views::kit::{DURATION_FAST, DURATION_NORMAL, ICON_SM, brand_mark, caret, dot, health_colors, icon, kind_icon, tip};
use crate::views::saved::chosen_mark;
use crate::views::tree::{Row, rows};
use crate::workspace::{Selection, Workspace};

/// The open sidebar's width, as `--sidebar-width`.
pub const SIDEBAR_WIDTH: f32 = 256.0;
/// The rail's width: one icon row.
pub const RAIL_WIDTH: f32 = 52.0;
/// Families in the order the sidebar shows them.
const FAMILIES: [ProviderKind; 5] = [ProviderKind::Services, ProviderKind::Network, ProviderKind::Storage, ProviderKind::Compute, ProviderKind::Provisioning];
/// How far each level of the tree steps in.
const INDENT: f32 = 14.0;
/// Where a resource row's icon starts, before indenting.
const ROW_INSET: f32 = 12.0;
/// Paints the peeking sidebar over the main pane, under dialogs and popovers.
const PEEK_PRIORITY: usize = 1;

/// The sidebar. Open, it takes its place in the row; collapsed, it keeps a rail-wide slot and draws over the main pane
/// when it peeks, so nothing beside it moves.
pub fn render(workspace: &Workspace, theme: &Theme, window: &Window, cx: &mut Context<Workspace>) -> AnyElement {
    let collapsed = workspace.chrome.collapsed(window);
    let rail = workspace.chrome.rail(window);
    let peek = workspace.chrome.peek;
    let (from, to) = if rail { (SIDEBAR_WIDTH, RAIL_WIDTH) } else { (RAIL_WIDTH, SIDEBAR_WIDTH) };
    let animation_id = SharedString::from(format!("sidebar-{collapsed}-{peek}"));

    let panel = Corners::of(window)
        .round(div(), Corners::BOTTOM_LEFT)
        .id("sidebar")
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
        .child(footer::render(theme, rail))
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

/// One provider: its header, then its resources unless folded. On the rail, the header alone.
fn provider_rows(workspace: &Workspace, theme: &Theme, provider: &ProviderSnapshot, rail: bool, cx: &mut Context<Workspace>) -> Div {
    let id = provider.info.id.clone();
    let folded = workspace.is_folded(&id);
    let group_name = SharedString::from(format!("provider-{id}"));
    let header = row(theme, group_name.clone(), false, rail)
        .group(group_name.clone())
        .relative()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text_primary)
        .child(brand_mark(theme, provider.info.brand.as_deref(), family_icon(provider.info.kind), ICON_SM, theme.text_secondary))
        .children(attention(theme, provider.health).map(|mark| if rail { mark.absolute().top(px(6.0)).right(px(8.0)) } else { mark }));

    let header = if rail {
        let target = provider.resources.first().map(|resource| resource.id.clone());
        header.tooltip(tip(provider.info.label.clone())).on_click(cx.listener(move |this, _, _, cx| match &target {
            Some(target) => this.select(target.clone(), cx),
            None => this.select_overview(cx),
        }))
    } else {
        let fold_id = id.clone();
        header
            .child(div().flex_1().truncate().child(provider.info.label.clone()))
            .child(fold_mark(theme, &group_name, &id, folded))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_fold(&fold_id, cx)))
    };

    let group = div().flex().flex_col().gap(px(1.0)).child(header);
    if rail || folded {
        return group;
    }
    let mut resources = div().flex().flex_col().gap(px(1.0));
    for tree_row in rows(&provider.resources, |resource| workspace.is_folded(resource.as_str())) {
        resources = resources.child(resource_row(workspace, theme, &tree_row, cx));
    }
    group.child(resources.with_animation(
        SharedString::from(format!("unfold-{id}")),
        Animation::new(DURATION_FAST).with_easing(ease_out_quint()),
        |rows, delta| rows.opacity(delta).mt(px(-4.0 * (1.0 - delta))),
    ))
}

fn resource_row(workspace: &Workspace, theme: &Theme, tree_row: &Row<'_>, cx: &mut Context<Workspace>) -> impl IntoElement {
    let resource = tree_row.resource;
    let selected = workspace.selection == Selection::Resource(resource.id.clone());
    let group_name = SharedString::from(format!("row-{}", resource.id));
    let target = resource.id.clone();
    row(theme, group_name.clone(), selected, false)
        .group(group_name.clone())
        .pl(px(ROW_INSET + f32::from(tree_row.depth) * INDENT))
        .child(brand_mark(theme, resource.brand.as_deref(), kind_icon(resource.kind), ICON_SM, if selected { theme.text_primary } else { theme.text_muted }))
        .child(div().flex_1().truncate().child(resource.name.clone()))
        .children(attention(theme, resource.health))
        .when(tree_row.has_children, |row| {
            let id = resource.id.to_string();
            let fold_id = id.clone();
            let fold_hover = theme.alpha_8;
            row.child(
                div()
                    .id(SharedString::from(format!("fold-{id}")))
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(18.0))
                    .rounded(px(4.0))
                    .hover(move |style| style.bg(fold_hover))
                    .child(fold_mark(theme, &group_name, &id, workspace.is_folded(&id)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_fold(&fold_id, cx);
                    })),
            )
        })
        .on_click(cx.listener(move |this, _, _, cx| this.select(target.clone(), cx)))
}

/// The fold caret: hidden until the row is hovered, and always shown while folded, as buun-mail's.
fn fold_mark(theme: &Theme, group_name: &SharedString, id: &str, folded: bool) -> impl IntoElement {
    div().flex().when(!folded, |mark| mark.opacity(0.0).group_hover(group_name.clone(), |style| style.opacity(1.0))).child(caret(
        SharedString::from(format!("caret-{id}-{folded}")),
        folded,
        theme.text_muted,
    ))
}

/// A dot for anything that needs a look. Healthy rows carry none, so the ones that do stand out.
fn attention(theme: &Theme, health: Health) -> Option<Div> {
    (health != Health::Healthy).then(|| dot(health_colors(theme, health).0))
}

/// A sidebar row: 30px tall, rounded, washed when selected or hovered. On the rail its icon sits centred.
fn row(theme: &Theme, id: impl Into<gpui::ElementId>, selected: bool, rail: bool) -> Stateful<Div> {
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

/// The icon for a family of providers.
fn family_icon(kind: ProviderKind) -> Icon {
    match kind {
        ProviderKind::Network => Icon::Gateway,
        ProviderKind::Storage => Icon::Nas,
        ProviderKind::Compute => Icon::Host,
        ProviderKind::Provisioning => Icon::Template,
        ProviderKind::Services => Icon::Cluster,
    }
}

/// Where a family sits in the sidebar's order, for anything listing providers.
pub fn family_rank(kind: ProviderKind) -> usize {
    FAMILIES.iter().position(|family| *family == kind).unwrap_or(FAMILIES.len())
}
