//! The bell in the title bar: a count of unseen alerts (red when one is critical), and under it a panel of what is
//! wrong now, newest worst first. A row opens its resource; the foot opens the alerts page or the notification
//! settings. A click outside the panel, or Escape, closes it.

use gpui::{Context, FontWeight, IntoElement, ParentElement, SharedString, Stateful, Styled, Window, div, prelude::*, px};
use hestia_proto::{Alert, Severity};

use crate::assets::Icon;
use crate::chrome::Section;
use crate::copy;
use crate::format;
use crate::theme::Theme;
use crate::views::frame::Corners;
use crate::views::kit::{ICON_MD, ICON_SM, button_quiet, icon, tip};
use crate::views::titlebar::TITLEBAR_HEIGHT;
use crate::workspace::Workspace;

/// The panel's width.
const WIDTH: f32 = 380.0;
/// The most alerts the panel lists; the rest wait on the alerts page.
const MAX_ROWS: usize = 6;
/// The panel's gap below the title bar, and from the window's right edge.
const GAP: f32 = 6.0;
const RIGHT: f32 = 12.0;
/// The count's least width and height, so one digit makes a circle.
const BADGE: f32 = 16.0;
/// The most the count shows before it says 9+.
const BADGE_MAX: usize = 9;

/// The bell button, with its count.
pub fn button(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> Stateful<gpui::Div> {
    let unseen = workspace.unseen_alerts();
    let critical = workspace.snapshot.alerts.iter().any(|alert| !alert.acknowledged && alert.severity == Severity::Critical);
    let open = workspace.alerts.bell_open;
    let (hover, ink) = (theme.alpha_6, theme.text_primary);
    let count = if unseen > BADGE_MAX { copy::BADGE_MANY.to_owned() } else { unseen.to_string() };
    div()
        .id("bell-button")
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .size(px(32.0))
        .rounded(px(8.0))
        .cursor_pointer()
        .hover(move |style| style.bg(hover).text_color(ink))
        .when(open, |button| button.bg(theme.alpha_8))
        .when(!open, |button| button.tooltip(tip(copy::ALERTS)))
        .child(icon(Icon::Bell, ICON_MD, if unseen > 0 { theme.text_primary } else { theme.text_muted }))
        .when(unseen > 0, |button| {
            button.child(
                div()
                    .absolute()
                    .top(px(2.0))
                    .right(px(1.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .min_w(px(BADGE))
                    .h(px(BADGE))
                    .px(px(4.0))
                    .rounded_full()
                    .bg(if critical { theme.danger } else { theme.warning })
                    .border_2()
                    .border_color(theme.surface_body)
                    .text_size(px(10.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(Theme::on_alarm())
                    .child(count),
            )
        })
        .on_click(cx.listener(|this, _, _, cx| this.toggle_bell(cx)))
}

/// The panel under the bell, when open.
pub fn render(workspace: &Workspace, theme: &Theme, window: &Window, cx: &mut Context<Workspace>) -> Option<impl IntoElement> {
    if !workspace.alerts.bell_open {
        return None;
    }
    let now = workspace.snapshot.polled_at;
    let open = &workspace.snapshot.alerts;
    let unseen = workspace.unseen_alerts();
    let mut head = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(16.0))
        .py(px(12.0))
        .border_b_1()
        .border_color(theme.border_faint)
        .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary).child(copy::ALERTS));
    if unseen > 0 {
        head = head.child(button_quiet(theme, "bell-ack-all", copy::MARK_ALL_SEEN).on_click(cx.listener(|this, _, _, cx| this.ack_alerts(None, cx))));
    }
    let mut list = div().flex().flex_col().py(px(4.0));
    if open.is_empty() {
        list = list.child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.0))
                .py(px(24.0))
                .child(icon(Icon::CheckCircle, ICON_MD, theme.success))
                .child(div().text_sm().text_color(theme.text_secondary).child(copy::ALERTS_NONE)),
        );
    }
    for alert in open.iter().take(MAX_ROWS) {
        list = list.child(row(theme, alert, now, cx));
    }
    if open.len() > MAX_ROWS {
        list = list.child(div().px(px(16.0)).py(px(6.0)).text_xs().text_color(theme.text_muted).child(copy::alerts_more(open.len() - MAX_ROWS)));
    }
    let foot = div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .px(px(8.0))
        .py(px(8.0))
        .border_t_1()
        .border_color(theme.border_faint)
        .child(button_quiet(theme, "bell-view-all", copy::VIEW_ALL_ALERTS).on_click(cx.listener(|this, _, _, cx| {
            this.close_bell(cx);
            this.select_alerts(cx);
        })))
        .child(div().flex_1())
        .child(button_quiet(theme, "bell-settings", copy::SECTION_NOTIFICATIONS).on_click(cx.listener(|this, _, _, cx| {
            this.close_bell(cx);
            this.open_settings(Section::Notifications, cx);
        })));
    let panel = div()
        .id("bell-panel")
        .occlude()
        .absolute()
        .top(px(TITLEBAR_HEIGHT + GAP))
        .right(px(RIGHT))
        .w(px(WIDTH))
        .flex()
        .flex_col()
        .rounded(px(12.0))
        .bg(theme.surface_card)
        .border_1()
        .border_color(theme.border_faint)
        .shadow(theme.shadow_dialog())
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(head)
        .child(list)
        .child(foot);
    Some(
        Corners::of(window)
            .round(div(), Corners::ALL)
            .id("bell-backdrop")
            .absolute()
            .inset_0()
            .on_click(cx.listener(|this, _, _, cx| this.close_bell(cx)))
            .child(panel),
    )
}

/// One open alert: its severity mark, title, detail and age. A click opens its resource, or the alerts page.
fn row(theme: &Theme, alert: &Alert, now: u64, cx: &mut Context<Workspace>) -> impl IntoElement {
    let ink = if alert.severity == Severity::Critical { theme.danger } else { theme.warning };
    let wash = if alert.severity == Severity::Critical { theme.danger_bg } else { theme.warning_bg };
    let hover = theme.alpha_4;
    let resource = alert.resource.clone();
    div()
        .id(SharedString::from(format!("bell-alert-{}", alert.id)))
        .flex()
        .items_start()
        .gap(px(12.0))
        .mx(px(6.0))
        .px(px(10.0))
        .py(px(8.0))
        .rounded(px(8.0))
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(div().flex().flex_none().items_center().justify_center().size(px(28.0)).rounded(px(8.0)).bg(wash).child(icon(Icon::Warning, ICON_SM, ink)))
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
                        .gap(px(6.0))
                        .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::MEDIUM).text_color(theme.text_primary).child(alert.title.clone()))
                        .when(!alert.acknowledged, |line| line.child(div().flex_none().size(px(6.0)).rounded_full().bg(ink))),
                )
                .child(div().text_xs().text_color(theme.text_muted).truncate().child(format!("{}  {}", alert.detail, format::ago(alert.opened_at, now)))),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.close_bell(cx);
            match resource.clone() {
                Some(resource) => this.select(resource, cx),
                None => this.select_alerts(cx),
            }
        }))
}
