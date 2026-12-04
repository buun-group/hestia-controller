//! The alerts page: what is wrong now, worst first, each with when it started, the resource to open and Mark seen;
//! then what was wrong lately and when it ended.

use gpui::{Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};
use hestia_proto::{Alert, Severity};

use crate::assets::Icon;
use crate::copy;
use crate::format;
use crate::theme::Theme;
use crate::views::kit::{ICON_MD, ICON_SM, button_quiet, card, card_title, empty_state, icon, pill};
use crate::workspace::Workspace;

/// The alerts page.
pub fn render(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let now = workspace.snapshot.polled_at;
    let open = &workspace.snapshot.alerts;
    let unseen = workspace.unseen_alerts();
    let header = div()
        .flex()
        .items_end()
        .gap(px(16.0))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .gap(px(4.0))
                .child(div().text_2xl().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary).child(copy::ALERTS))
                .child(div().text_color(theme.text_muted).child(copy::ALERTS_LEAD)),
        )
        .when(unseen > 0, |row| {
            row.child(button_quiet(theme, "ack-all", copy::MARK_ALL_SEEN).on_click(cx.listener(|this, _, _, cx| this.ack_alerts(None, cx))))
        });

    let mut now_card = card(theme).child(card_title(theme, Icon::Warning, copy::ALERTS_OPEN));
    if open.is_empty() {
        now_card = now_card.child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .py(px(6.0))
                .child(icon(Icon::CheckCircle, ICON_MD, theme.success))
                .child(div().text_color(theme.text_secondary).child(copy::ALERTS_NONE)),
        );
    }
    for alert in open {
        now_card = now_card.child(row(theme, alert, now, cx));
    }

    let resolved: Vec<&Alert> = workspace.alerts.log.iter().filter(|alert| alert.resolved_at.is_some()).collect();
    let mut past = card(theme).child(card_title(theme, Icon::CheckCircle, copy::ALERTS_RESOLVED));
    if let Some(problem) = &workspace.alerts.problem {
        past = past.child(div().text_sm().text_color(theme.danger).child(problem.clone()));
    } else if resolved.is_empty() {
        past = past.child(empty_state(theme, Icon::CheckCircle, copy::ALERTS_RESOLVED_NONE));
    }
    for alert in resolved {
        past = past.child(row(theme, alert, now, cx));
    }
    div().flex().flex_col().gap(px(20.0)).child(header).child(now_card).child(past)
}

/// One alert: its severity, title and detail, when, and its buttons.
fn row(theme: &Theme, alert: &Alert, now: u64, cx: &mut Context<Workspace>) -> impl IntoElement {
    let resolved = alert.resolved_at.is_some();
    let (ink, wash, words) = match (resolved, alert.severity) {
        (true, _) => (theme.text_muted, theme.alpha_6, copy::ALERT_RESOLVED),
        (false, Severity::Critical) => (theme.danger, theme.danger_bg, copy::ALERT_CRITICAL),
        (false, Severity::Warning) => (theme.warning, theme.warning_bg, copy::ALERT_WARNING),
    };
    let when = alert.resolved_at.map_or_else(|| copy::alert_since(&format::ago(alert.opened_at, now)), |at| copy::alert_ended(&format::ago(at, now)));
    let id = alert.id;
    let mut buttons = div().flex().gap(px(6.0)).flex_none();
    if let Some(resource) = alert.resource.clone() {
        buttons = buttons.child(
            button_quiet(theme, SharedString::from(format!("alert-open-{id}")), copy::ALERT_OPEN)
                .on_click(cx.listener(move |this, _, _, cx| this.select(resource.clone(), cx))),
        );
    }
    if !resolved && !alert.acknowledged {
        buttons = buttons.child(
            button_quiet(theme, SharedString::from(format!("alert-ack-{id}")), copy::MARK_SEEN)
                .on_click(cx.listener(move |this, _, _, cx| this.ack_alerts(Some(id), cx))),
        );
    }
    div()
        .flex()
        .items_center()
        .gap(px(14.0))
        .py(px(10.0))
        .border_t_1()
        .border_color(theme.border_faint)
        .child(icon(if resolved { Icon::CheckCircle } else { Icon::Warning }, ICON_SM, ink))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(2.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if resolved { theme.text_secondary } else { theme.text_primary })
                                .child(alert.title.clone()),
                        )
                        .child(pill(words, ink, wash))
                        .when(alert.acknowledged && !resolved, |line| line.child(div().text_xs().text_color(theme.text_muted).child(copy::ALERT_SEEN))),
                )
                .child(div().text_xs().text_color(theme.text_muted).truncate().child(format!("{}  {when}", alert.detail))),
        )
        .child(buttons)
}
