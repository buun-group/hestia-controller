//! The sidebar's pages, in categories under headings with icons: Monitoring (dashboards, alerts, active jobs),
//! Automation (AI agents, sessions), Setup (connections, credentials), then the open terminals. Collapsed to the rail,
//! a heading is a thin rule and each row its icon.

use gpui::{Context, Div, FontWeight, ParentElement, SharedString, Stateful, Styled, div, prelude::*, px};

use super::row;
use crate::assets::Icon;
use crate::copy;
use crate::theme::Theme;
use crate::views::kit::{ICON_SM, ICON_XS, dot, icon, tip};
use crate::views::saved::chosen_mark;
use crate::workspace::{Selection, Workspace};

/// A category's heading: its icon and name; on the rail, a rule.
pub fn heading(theme: &Theme, rail: bool, glyph: Icon, words: &str) -> Div {
    if rail {
        return div().my(px(8.0)).mx(px(8.0)).h(px(1.0)).bg(theme.border_faint);
    }
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .mt(px(16.0))
        .mb(px(4.0))
        .px(px(8.0))
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text_muted)
        .child(icon(glyph, ICON_XS, theme.text_muted))
        .child(words.to_uppercase())
}

/// A page's row: its icon and name, a count when there is one (a dot on the rail), opening the page on click.
fn page(
    theme: &Theme,
    rail: bool,
    id: &'static str,
    (glyph, words): (Icon, &'static str),
    selected: bool,
    count: Option<(usize, gpui::Hsla)>,
) -> Stateful<Div> {
    row(theme, id, selected, rail)
        .relative()
        .when(rail, |row| row.tooltip(tip(words)))
        .child(icon(glyph, ICON_SM, if selected { theme.text_primary } else { theme.text_muted }))
        .when(!rail, |row| row.child(div().flex_1().child(words)))
        .when_some(count.filter(|(count, _)| *count > 0), |row, (count, ink)| {
            if rail {
                row.child(dot(ink).absolute().top(px(6.0)).right(px(8.0)))
            } else {
                row.child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(ink).child(count.to_string()))
            }
        })
}

/// The overview and the pages, by category.
pub fn pages(workspace: &Workspace, theme: &Theme, rail: bool, list: Stateful<Div>, cx: &mut Context<Workspace>) -> Stateful<Div> {
    let at = |selection: Selection| workspace.selection == selection;
    let critical = workspace.snapshot.alerts.iter().any(|alert| !alert.acknowledged && alert.severity == hestia_proto::Severity::Critical);
    let alarm = if critical { theme.danger } else { theme.warning };
    list.child(
        page(theme, rail, "overview", (Icon::Home, copy::OVERVIEW), at(Selection::Overview), None)
            .on_click(cx.listener(|this, _, _, cx| this.select_overview(cx))),
    )
    .child(heading(theme, rail, Icon::Bell, copy::NAV_MONITORING))
    .child(
        page(theme, rail, "dashboards", (Icon::Dashboard, copy::DASHBOARDS), at(Selection::Dashboards), None)
            .on_click(cx.listener(|this, _, _, cx| this.select_dashboards(cx))),
    )
    .child(
        page(theme, rail, "alerts", (Icon::Warning, copy::ALERTS), at(Selection::Alerts), Some((workspace.unseen_alerts(), alarm)))
            .on_click(cx.listener(|this, _, _, cx| this.select_alerts(cx))),
    )
    .child(
        page(theme, rail, "jobs", (Icon::Runner, copy::JOBS), at(Selection::Jobs), Some((workspace.jobs_running(), theme.success)))
            .on_click(cx.listener(|this, _, _, cx| this.select_jobs(cx))),
    )
    .child(heading(theme, rail, Icon::Action, copy::NAV_AUTOMATION))
    .child(
        page(theme, rail, "agents", (Icon::Agent, copy::AGENTS), at(Selection::Agents), Some((workspace.agents.pending().count(), theme.warning)))
            .on_click(cx.listener(|this, _, _, cx| this.select_agents(cx))),
    )
    .child(
        page(theme, rail, "sessions", (Icon::Code, copy::SESSIONS), at(Selection::Sessions), Some((workspace.sessions_running(), theme.success)))
            .on_click(cx.listener(|this, _, window, cx| this.select_sessions(window, cx))),
    )
    .child(heading(theme, rail, Icon::Settings, copy::NAV_SETUP))
    .child(
        page(theme, rail, "connections", (Icon::Connection, copy::CONNECTIONS), at(Selection::Connections), None)
            .on_click(cx.listener(|this, _, _, cx| this.select_connections(cx))),
    )
    .child(
        page(theme, rail, "credentials", (Icon::Key, copy::CREDENTIALS_PAGE), at(Selection::Credentials), None)
            .on_click(cx.listener(|this, _, _, cx| this.select_credentials(cx))),
    )
}

/// The open terminals, under their own heading, when there are any.
pub fn terminals(workspace: &Workspace, theme: &Theme, rail: bool, mut list: Stateful<Div>, cx: &mut Context<Workspace>) -> Stateful<Div> {
    let sessions = &workspace.terminals.sessions;
    if sessions.is_empty() {
        return list;
    }
    list = list.child(heading(theme, rail, Icon::Terminal, copy::TERMINALS));
    for session in sessions {
        let id = session.id;
        let selected = workspace.selection == Selection::Terminal(id) || workspace.terminals.docked == Some(id);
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
