//! The settings dialog's Notifications section: the desktop switch, then the daemon's channels (ntfy, Discord, Slack,
//! webhook), each with its last result, Send test and Remove, and the form that adds one after a test.

use gpui::{Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};
use hestia_proto::{ChannelInfo, ChannelKind, Level};

use crate::assets::Icon;
use crate::copy;
use crate::format;
use crate::notifications::ChannelForm;
use crate::theme::Theme;
use crate::views::connections::{field, problem};
use crate::views::kit::{ICON_SM, button_primary, button_quiet, icon, pill, switch};
use crate::views::settings::{divider, row, segmented};
use crate::workspace::Workspace;

/// The kind choice's width, for four options.
const KINDS_WIDTH: f32 = 360.0;
/// The level choice's width.
const LEVEL_WIDTH: f32 = 240.0;

/// The section.
pub fn render(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let state = &workspace.notifications;
    let now = workspace.snapshot.polled_at;
    let mut list = div().flex().flex_col();
    if state.channels.is_empty() && state.form.is_none() {
        list = list.child(div().py(px(6.0)).text_sm().text_color(theme.text_muted).child(copy::CHANNELS_NONE));
    }
    for channel in &state.channels {
        list = list.child(channel_row(theme, channel, now, cx));
    }
    let head = row(theme, copy::CHANNELS, copy::CHANNELS_HINT).when(state.form.is_none(), |head| {
        head.child(button_quiet(theme, "channel-add", copy::ADD_CHANNEL).on_click(cx.listener(|this, _, _, cx| this.toggle_channel_form(cx))))
    });
    div()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(
            row(theme, copy::DESKTOP_NOTIFICATIONS, copy::DESKTOP_NOTIFICATIONS_HINT)
                .id("desktop-notifications")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.toggle_desktop_notifications(cx)))
                .child(switch(!workspace.chrome.prefs.quiet_desktop, theme)),
        )
        .child(divider(theme))
        .child(div().flex().flex_col().gap(px(12.0)).child(head).children(state.problem.clone().map(|error| problem(theme, error))).child(list))
        .children(state.form.as_ref().map(|form| form_card(workspace, form, theme, cx)))
}

/// One kept channel: its kind and name, where it sends, how its last send went, and its buttons.
fn channel_row(theme: &Theme, channel: &ChannelInfo, now: u64, cx: &mut Context<Workspace>) -> impl IntoElement {
    let (state, ink) = match (&channel.last_error, channel.last_sent_at) {
        (Some(error), _) => (format!("{}: {error}", copy::CHANNEL_FAILING), theme.danger),
        (None, Some(at)) => (copy::channel_sent(&format::ago(at, now)), theme.text_muted),
        (None, None) => (copy::CHANNEL_NEVER.to_owned(), theme.text_muted),
    };
    let level = copy::channel_level(channel.level);
    let (test_id, remove_id) = (channel.id.clone(), channel.id.clone());
    div()
        .flex()
        .items_center()
        .gap(px(12.0))
        .py(px(10.0))
        .border_t_1()
        .border_color(theme.border_faint)
        .child(icon(Icon::Bell, ICON_SM, theme.text_secondary))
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
                        .child(div().font_weight(FontWeight::MEDIUM).text_color(theme.text_primary).child(channel.label.clone()))
                        .child(pill(copy::channel_kind(channel.kind), theme.text_secondary, theme.alpha_6)),
                )
                .child(div().text_xs().text_color(theme.text_muted).truncate().child(format!("{}  {level}", channel.host)))
                .child(div().text_xs().text_color(ink).truncate().child(state)),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .gap(px(6.0))
                .child(
                    button_quiet(theme, SharedString::from(format!("channel-test-{}", channel.id)), copy::SEND_TEST)
                        .on_click(cx.listener(move |this, _, _, cx| this.test_channel(Some(test_id.clone()), cx))),
                )
                .child(
                    button_quiet(theme, SharedString::from(format!("channel-remove-{}", channel.id)), copy::REMOVE)
                        .on_click(cx.listener(move |this, _, _, cx| this.remove_channel(remove_id.clone(), cx))),
                ),
        )
}

/// The add form: kind, name, URL with how to get one, which alerts, resolved too, then Send test and Add.
fn form_card(workspace: &Workspace, form: &ChannelForm, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let state = &workspace.notifications;
    let kinds = ChannelKind::ALL.map(|kind| (kind, copy::channel_kind(kind), None));
    let levels = Level::ALL.map(|level| (level, copy::channel_level(level), None));
    let busy = state.busy;
    let buttons = div()
        .flex()
        .gap(px(8.0))
        .child(
            button_quiet(theme, "channel-test", if busy { copy::SENDING } else { copy::SEND_TEST })
                .when(busy, |button| button.opacity(0.6))
                .on_click(cx.listener(|this, _, _, cx| this.test_channel(None, cx))),
        )
        .child(
            button_primary(theme, "channel-save", copy::SAVE_CHANNEL)
                .when(busy, |button| button.opacity(0.6))
                .on_click(cx.listener(|this, _, _, cx| this.add_channel(cx))),
        )
        .child(button_quiet(theme, "channel-cancel", copy::CANCEL).on_click(cx.listener(|this, _, _, cx| this.toggle_channel_form(cx))));
    let tested = state.tested.clone().map(|(ok, words)| {
        if ok {
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_sm()
                .text_color(theme.success)
                .child(icon(Icon::CheckCircle, ICON_SM, theme.success))
                .child(words)
                .into_any_element()
        } else {
            problem(theme, words).text_sm().into_any_element()
        }
    });
    div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .p(px(16.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(theme.border_faint)
        .bg(theme.surface_sunken)
        .child(div().font_weight(FontWeight::MEDIUM).text_color(theme.text_primary).child(copy::ADD_CHANNEL))
        .child(field(theme, copy::CHANNEL_KIND, segmented("channel-kind", KINDS_WIDTH, &kinds, form.kind, theme, cx, Workspace::set_channel_kind)))
        .child(field(theme, copy::CHANNEL_NAME, form.label.clone()))
        .child(field(theme, copy::CHANNEL_URL, form.url.clone()).child(div().text_xs().text_color(theme.text_muted).child(copy::channel_url_hint(form.kind))))
        .child(field(theme, copy::CHANNEL_LEVEL, segmented("channel-level", LEVEL_WIDTH, &levels, form.level, theme, cx, Workspace::set_channel_level)))
        .child(
            row(theme, copy::CHANNEL_RESOLVED, copy::CHANNEL_RESOLVED_HINT)
                .id("channel-resolved")
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.toggle_channel_resolved(cx)))
                .child(switch(form.resolved, theme)),
        )
        .children(tested)
        .child(buttons)
}
