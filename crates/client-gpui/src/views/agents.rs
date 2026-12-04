//! The AI agents page: connect Claude Code, Claude Desktop or any MCP client in one click, copy its setup (the token
//! shows once), see and revoke the agents allowed in, and look back at what was approved or denied.

use gpui::{Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};
use hestia_proto::{Approval, ApprovalStatus};

use crate::agents::{Issued, Kind};
use crate::assets::Icon;
use crate::copy;
use crate::format;
use crate::theme::Theme;
use crate::views::kit::{
    ICON_SM, brand_mark, button_danger, button_primary, button_quiet, card, card_heading, card_title, empty_state, icon, mono, pill, skeleton_rows,
};
use crate::workspace::Workspace;

/// A kind's logo on its connect button.
const AGENT_LOGO: f32 = 18.0;

/// The page.
pub fn render(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let agents = &workspace.agents;
    div()
        .flex()
        .flex_col()
        .w_full()
        .min_w_0()
        .gap(px(24.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(div().text_2xl().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary).child(copy::AGENTS_TITLE))
                .child(div().text_color(theme.text_muted).child(copy::AGENTS_LEAD))
                .when(!agents.endpoint.is_empty(), |header| {
                    header.child(
                        div()
                            .flex()
                            .gap(px(8.0))
                            .pt(px(8.0))
                            .text_xs()
                            .child(div().text_color(theme.text_muted).child(copy::AGENTS_ENDPOINT))
                            .child(mono(agents.endpoint.clone()).text_color(theme.text_secondary)),
                    )
                }),
        )
        .children(
            agents
                .error
                .clone()
                .map(|error| div().flex().items_center().gap(px(8.0)).text_color(theme.danger).child(icon(Icon::Warning, ICON_SM, theme.danger)).child(error)),
        )
        .child(match &agents.issued {
            Some(issued) => setup(theme, issued, cx).into_any_element(),
            None => connect(theme, cx).into_any_element(),
        })
        .child(connected(workspace, theme, cx))
        .child(decided(workspace, theme))
}

/// One button per kind of agent.
fn connect(theme: &Theme, cx: &mut Context<Workspace>) -> Div {
    let mut choices = div().flex().gap(px(12.0));
    for kind in Kind::ALL {
        let hover = theme.alpha_4;
        choices = choices.child(
            div()
                .id(SharedString::from(format!("connect-{kind:?}")))
                .flex_1()
                .flex_basis(px(0.0))
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .p(px(14.0))
                .rounded(px(10.0))
                .border_1()
                .border_color(theme.border_faint)
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .child(brand_mark(theme, Some(kind.brand()), Icon::Agent, AGENT_LOGO, theme.text_secondary))
                        .child(copy::agent_kind(kind)),
                )
                .child(div().text_xs().text_color(theme.text_muted).child(copy::agent_kind_hint(kind)))
                .on_click(cx.listener(move |this, _, _, cx| this.connect_agent(kind, cx))),
        );
    }
    card(theme).child(card_title(theme, Icon::Agent, copy::CONNECT_AGENT)).child(choices)
}

/// The setup for the agent just made, with its token, shown this once.
fn setup(theme: &Theme, issued: &Issued, cx: &mut Context<Workspace>) -> Div {
    let snippet = crate::agents::snippet(issued.kind, &issued.made.endpoint, &issued.made.token);
    let (copy_icon, copy_label) = if issued.copied { (Icon::Check, copy::COPIED) } else { (Icon::Copy, copy::COPY_SETUP) };
    card(theme)
        .child(card_title(theme, Icon::Key, copy::TOKEN_TITLE))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.text_primary)
                .child(brand_mark(theme, Some(issued.kind.brand()), Icon::Agent, ICON_SM, theme.text_secondary))
                .child(issued.made.agent.name.clone()),
        )
        .child(div().text_color(theme.text_secondary).child(copy::agent_kind_hint(issued.kind)))
        .child(mono(snippet).text_xs().text_color(theme.text_primary).p(px(12.0)).rounded(px(8.0)).bg(theme.alpha_4).shadow(theme.shadow_well()))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_xs()
                .text_color(theme.warning)
                .child(icon(Icon::Warning, ICON_SM, theme.warning))
                .child(copy::TOKEN_ONCE),
        )
        .child(
            div()
                .flex()
                .justify_end()
                .gap(px(8.0))
                .child(button_quiet(theme, "issued-done", copy::DONE).on_click(cx.listener(|this, _, _, cx| this.dismiss_issued(cx))))
                .child(
                    button_primary(theme, "issued-copy", copy_label)
                        .child(icon(copy_icon, ICON_SM, theme.action_primary_text))
                        .on_click(cx.listener(|this, _, _, cx| this.copy_snippet(cx))),
                ),
        )
}

/// The agents allowed in, each with Revoke.
fn connected(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> Div {
    let mut list = card(theme).child(card_title(theme, Icon::Agent, copy::CONNECTED_AGENTS));
    if !workspace.agents.loaded {
        return list.child(skeleton_rows(theme, "agents-wait", 2, workspace.chrome.prefs.reduce_motion));
    }
    if workspace.agents.list.is_empty() {
        return list.child(empty_state(theme, Icon::Agent, copy::AGENTS_EMPTY));
    }
    let now = workspace.snapshot.polled_at;
    for agent in &workspace.agents.list {
        let id = agent.id;
        let armed = workspace.agents.arming == Some(id);
        let used =
            if agent.last_used_at == 0 { copy::NEVER_USED.to_owned() } else { copy::last_used(&format::ago(agent.last_used_at, now.max(agent.last_used_at))) };
        list = list.child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .pt(px(10.0))
                .border_t_1()
                .border_color(theme.border_faint)
                .child(brand_mark(theme, Some(Kind::brand_of(&agent.name)), Icon::Agent, ICON_SM, theme.text_muted))
                .child(div().flex_1().truncate().text_color(theme.text_primary).child(agent.name.clone()))
                .child(div().text_xs().text_color(theme.text_muted).child(used))
                .child(
                    button_danger(theme, SharedString::from(format!("revoke-{id}")), if armed { copy::REVOKE_CONFIRM } else { copy::REVOKE })
                        .on_click(cx.listener(move |this, _, _, cx| this.revoke_agent(id, cx))),
                ),
        );
    }
    list
}

/// What was decided lately, newest first.
fn decided(workspace: &Workspace, theme: &Theme) -> Div {
    let done: Vec<&Approval> = workspace.agents.approvals.iter().filter(|approval| approval.status != ApprovalStatus::Pending).collect();
    let mut list = card(theme)
        .child(div().flex().items_center().gap(px(8.0)).child(icon(Icon::History, ICON_SM, theme.text_muted)).child(card_heading(theme, copy::DECIDED)));
    if done.is_empty() {
        return list.child(empty_state(theme, Icon::History, copy::ACTIVITY_EMPTY));
    }
    let now = workspace.snapshot.polled_at;
    for approval in done {
        let (ink, wash) = match (approval.status, approval.ok) {
            (ApprovalStatus::Approved, Some(false)) => (theme.danger, theme.danger_bg),
            (ApprovalStatus::Approved, _) => (theme.success, theme.success_bg),
            _ => (theme.text_muted, theme.alpha_6),
        };
        list = list.child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .pt(px(10.0))
                .border_t_1()
                .border_color(theme.border_faint)
                .child(pill(copy::approval_status(approval.status, approval.ok), ink, wash))
                .child(div().flex_1().truncate().text_color(theme.text_secondary).child(copy::approval_title(
                    &approval.agent,
                    &approval.label,
                    &approval.resource_name,
                )))
                .child(mono(format::ago(approval.requested_at, now.max(approval.requested_at))).text_xs().text_color(theme.text_muted)),
        );
    }
    list
}
