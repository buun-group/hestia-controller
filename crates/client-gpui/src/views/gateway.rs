//! Settings, Remote access: on the daemon's machine, the gateway link's state, a one-time pairing code made with the
//! reveal code, and the paired computers with Unpair; with no gateway yet, the form that sets one up. On a computer that works through a gateway, which gateway, and
//! the button that forgets it.

use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{Context, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*, px};

use crate::assets::Icon;
use crate::copy;
use crate::theme::Theme;
use crate::views::connections::{field, problem};
use crate::views::kit::{ICON_SM, button_primary, button_quiet, icon, mono, pill};
use crate::views::settings::divider;
use crate::workspace::Workspace;

/// The section's widest column.
const COLUMN: f32 = 460.0;

/// The section.
pub fn render(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let mut section = div().flex().flex_col().gap(px(20.0)).max_w(px(COLUMN)).child(div().text_sm().text_color(theme.text_secondary).child(copy::REMOTE_LEAD));
    if let Some(url) = crate::gateway::url() {
        section = section.child(through(theme, url, cx)).child(divider(theme));
    }
    section
        .child(link(workspace, theme, cx))
        .children(workspace.gateway.status.as_ref().filter(|status| status.url.is_some()).map(|_| {
            div()
                .flex()
                .flex_col()
                .gap(px(20.0))
                .child(divider(theme))
                .child(pairing(workspace, theme, cx))
                .child(divider(theme))
                .child(devices(workspace, theme, cx))
        }))
        .children(workspace.gateway.error.clone().map(|error| problem(theme, error)))
}

/// This window works through a gateway: which one, and the button that forgets it.
fn through(theme: &Theme, url: String, cx: &mut Context<Workspace>) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(div().text_sm().text_color(theme.text_secondary).child(copy::THROUGH_GATEWAY))
        .child(mono(url).text_xs().text_color(theme.text_primary))
        .child(div().flex().child(button_quiet(theme, "gateway-forget", copy::FORGET_GATEWAY).on_click(cx.listener(|this, _, _, cx| this.forget_gateway(cx)))))
}

/// The daemon's link to its gateway.
fn link(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let status = workspace.gateway.status.as_ref();
    let (state, ink, wash) = match status {
        Some(status) if status.connected => (copy::GATEWAY_CONNECTED, theme.success, theme.success_bg),
        Some(status) if status.url.is_some() => (copy::GATEWAY_DISCONNECTED, theme.warning, theme.alpha_6),
        _ => (copy::GATEWAY_OFF, theme.text_muted, theme.alpha_6),
    };
    let mut block = div().flex().flex_col().gap(px(8.0)).child(
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(icon(Icon::Cloud, ICON_SM, theme.text_secondary))
            .child(div().flex_1().font_weight(FontWeight::MEDIUM).text_color(theme.text_primary).child(copy::GATEWAY))
            .child(pill(state, ink, wash)),
    );
    match status {
        Some(status) if status.url.is_some() => {
            block = block.children(status.url.clone().map(|url| mono(url).text_xs().text_color(theme.text_muted)));
            block = block.children(status.error.clone().map(|error| div().text_xs().text_color(theme.text_secondary).child(error)));
            if !status.reporters {
                block = block.child(div().text_xs().text_color(theme.text_muted).child(copy::GATEWAY_NO_REPORTERS));
            }
            block =
                if status.from_config {
                    block.child(div().text_xs().text_color(theme.text_muted).child(copy::GATEWAY_FROM_CONFIG))
                } else {
                    block.child(div().flex().child(
                        button_quiet(theme, "gateway-turn-off", copy::GATEWAY_TURN_OFF).on_click(cx.listener(|this, _, _, cx| this.turn_off_gateway(cx))),
                    ))
                };
        }
        Some(_) => block = block.child(setup(workspace, theme, cx)),
        None => {}
    }
    block
}

/// The set up form: the three values `pnpm run setup` in `infra/gateway` prints.
fn setup(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let mut form = div().flex().flex_col().gap(px(10.0)).child(div().text_xs().text_color(theme.text_muted).child(copy::GATEWAY_SETUP_HINT));
    if let Some((url, token, client)) = &workspace.gateway.setup {
        let label = if workspace.gateway.busy { copy::GATEWAY_CHECKING } else { copy::GATEWAY_CONNECT };
        form = form
            .child(field(theme, copy::GATEWAY_URL, url.clone()))
            .child(field(theme, copy::GATEWAY_DAEMON_TOKEN, token.clone()))
            .child(field(theme, copy::GATEWAY_CLIENT_TOKEN_OPTIONAL, client.clone()))
            .child(div().flex().child(button_primary(theme, "gateway-set-up", label).on_click(cx.listener(|this, _, _, cx| this.set_up_gateway(cx)))));
    }
    form
}

/// Making a pairing code, and the code just made.
fn pairing(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let gateway = &workspace.gateway;
    let set = workspace.reveal.status.as_ref().is_some_and(|status| status.set);
    let mut block = div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(div().font_weight(FontWeight::MEDIUM).text_color(theme.text_primary).child(copy::PAIR_DEVICE))
        .child(div().text_xs().text_color(theme.text_muted).child(copy::PAIR_DEVICE_LEAD));
    if !set {
        return block.child(div().text_sm().text_color(theme.text_secondary).child(copy::SET_CODE_FIRST));
    }
    if let Some(code) = &gateway.code_field {
        let label = if gateway.busy { copy::PAIRING } else { copy::MAKE_PAIR_CODE };
        block = block.child(
            div()
                .flex()
                .items_end()
                .gap(px(8.0))
                .child(div().flex_1().child(field(theme, copy::ENTER_CODE, code.clone())))
                .child(button_primary(theme, "gateway-make-code", label).on_click(cx.listener(|this, _, _, cx| this.make_pair_code(cx)))),
        );
    }
    if let Some(made) = &gateway.made {
        let copied = made.code.clone();
        block = block.child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .p(px(14.0))
                .rounded(px(10.0))
                .bg(theme.alpha_6)
                .child(div().text_xs().text_color(theme.text_muted).child(copy::PAIR_CODE_READY))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(mono(made.code.clone()).text_xl().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary))
                        .child(
                            button_quiet(theme, "gateway-copy-code", copy::COPY)
                                .on_click(cx.listener(move |this, _, _, cx| this.copy_text(copied.clone(), cx))),
                        ),
                )
                .child(div().text_xs().text_color(theme.text_secondary).child(copy::PAIR_CODE_STEPS)),
        );
    }
    block
}

/// The paired computers, each with Unpair.
fn devices(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| u64::try_from(since.as_millis()).unwrap_or(u64::MAX));
    let devices = workspace.gateway.status.as_ref().map(|status| status.devices.clone()).unwrap_or_default();
    let mut list = div().flex().flex_col().gap(px(8.0)).child(div().font_weight(FontWeight::MEDIUM).text_color(theme.text_primary).child(copy::PAIRED_DEVICES));
    if devices.is_empty() {
        return list.child(div().text_sm().text_color(theme.text_muted).child(copy::NO_PAIRED_DEVICES));
    }
    for device in devices {
        let key = device.key.clone();
        list = list.child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .py(px(6.0))
                .child(icon(Icon::Desktop, ICON_SM, theme.text_secondary))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_sm().text_color(theme.text_primary).child(device.name.clone()))
                        .child(div().text_xs().text_color(theme.text_muted).child(crate::format::ago(device.created_at, now))),
                )
                .child(
                    button_quiet(theme, format!("gateway-unpair-{}", device.key), copy::UNPAIR)
                        .on_click(cx.listener(move |this, _, _, cx| this.unpair_device(key.clone(), cx))),
                ),
        );
    }
    list
}
