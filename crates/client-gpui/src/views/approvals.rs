//! Approvals waiting for the person: a destructive action an AI agent asked for. Shown at the top of every pane, so
//! nothing an agent asks for waits unseen. Each shows what it would really do, as the daemon read it from the content
//! it would run. Approving is the person's confirmation and takes the reveal code, which no agent has: the daemon runs
//! it at once and records both names in the audit log.

use gpui::{Context, Div, FontWeight, ParentElement, SharedString, Styled, div, prelude::*, px};
use hestia_core::Unit;
use hestia_proto::Approval;

use crate::assets::Icon;
use crate::copy;
use crate::format;
use crate::theme::Theme;
use crate::views::connections::{field, problem};
use crate::views::effects;
use crate::views::kit::{ICON_SM, button_primary, button_quiet, card, card_heading, icon, mono};
use crate::workspace::Workspace;

/// Milliseconds in a second.
const SECOND_MS: u64 = 1000;

/// The pending approvals, or nothing when none wait.
pub fn render(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> Option<Div> {
    let pending: Vec<&Approval> = workspace.agents.pending().collect();
    if pending.is_empty() {
        return None;
    }
    let mut list = card(theme)
        .mb(px(24.0))
        .border_1()
        .border_color(theme.warning)
        .child(div().flex().items_center().gap(px(8.0)).child(icon(Icon::Approval, ICON_SM, theme.warning)).child(card_heading(theme, copy::APPROVALS)));
    let now = workspace.snapshot.polled_at;
    for approval in pending {
        list = list.child(request(workspace, theme, approval, now, cx));
    }
    let state = &workspace.agents;
    list = list.children(state.code.clone().map(|code| div().pt(px(10.0)).child(field(theme, copy::APPROVE_CODE, code))));
    Some(list.children(state.refused.clone().map(|why| problem(theme, why))))
}

/// One request: who asks what, why, and the two answers.
fn request(workspace: &Workspace, theme: &Theme, approval: &Approval, now: u64, cx: &mut Context<Workspace>) -> Div {
    let id = approval.id;
    let busy = workspace.agents.deciding.contains(&id);
    #[expect(clippy::cast_precision_loss, reason = "a countdown in seconds needs no more precision")]
    let left = approval.expires_at.saturating_sub(now) as f64 / SECOND_MS as f64;
    let reason = if approval.reason.is_empty() { copy::NO_REASON.to_owned() } else { approval.reason.clone() };

    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .pt(px(10.0))
        .border_t_1()
        .border_color(theme.border_faint)
        .child(div().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary).child(copy::approval_title(
            &approval.agent,
            &approval.label,
            &approval.resource_name,
        )))
        .child(div().text_color(theme.text_secondary).child(reason))
        .child(div().text_xs().text_color(theme.text_muted).child(approval.description.clone()))
        .when(!approval.effects.is_empty(), |body| body.child(effects::lines(theme, &approval.effects)))
        .children(approval.content.as_ref().map(|content| {
            let open = workspace.agents.reading == Some(id);
            let label = if open { copy::HIDE_CONTENT } else { copy::SHOW_CONTENT };
            let toggle =
                button_quiet(theme, SharedString::from(format!("read-{id}")), label).on_click(cx.listener(move |this, _, _, cx| this.read_approval(id, cx)));
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(div().flex().child(toggle))
                .when(open, |block| block.child(effects::content(theme, format!("content-{id}"), content)))
        }))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .pt(px(4.0))
                .child(mono(copy::lapses_in(&format::metric(left, Unit::Seconds))).flex_1().text_xs().text_color(theme.text_muted))
                .child(
                    button_quiet(theme, SharedString::from(format!("deny-{id}")), copy::DENY)
                        .when(busy, |button| button.opacity(0.5))
                        .on_click(cx.listener(move |this, _, _, cx| this.decide(id, false, cx))),
                )
                .child(
                    button_primary(theme, SharedString::from(format!("approve-{id}")), copy::APPROVE)
                        .when(busy, |button| button.opacity(0.5))
                        .on_click(cx.listener(move |this, _, _, cx| this.decide(id, true, cx))),
                ),
        )
}
