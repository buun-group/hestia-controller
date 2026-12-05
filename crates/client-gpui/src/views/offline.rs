//! What the main pane shows when the daemon has never answered: why, and what to do. A refused key gets its own card,
//! since the fix (another controllerd on the port) is not what the plain error suggests.

use gpui::{Context, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*, px};

use crate::api::ClientError;
use crate::assets::Icon;
use crate::copy;
use crate::gateway::Gateway;
use crate::theme::Theme;
use crate::views::connections::{field, problem};
use crate::views::kit::{button_primary, button_primary_busy, button_quiet, card, icon, mono};
use crate::workspace::Workspace;

/// The card's width.
const CARD_WIDTH: f32 = 520.0;
/// The warning glyph at the card's head.
const GLYPH_SIZE: f32 = 28.0;
/// The step numbers' round.
const STEP_BADGE: f32 = 20.0;

/// The offline card for `error`, with the address the window tried, and the way to reach a daemon elsewhere: the
/// gateway connect form, or, when this window already works through a gateway, the button that forgets it.
pub fn render(theme: &Theme, url: String, error: &ClientError, gateway: &Gateway, cx: &mut Context<Workspace>) -> impl IntoElement {
    let body = if matches!(error, ClientError::Unauthorized) {
        refused(theme, url, cx).into_any_element()
    } else {
        plain(theme, url, &error.to_string()).into_any_element()
    };
    let other = if crate::gateway::active() {
        div()
            .flex()
            .justify_center()
            .child(button_quiet(theme, "gateway-forget", copy::FORGET_GATEWAY).on_click(cx.listener(|this, _, _, cx| this.forget_gateway(cx))))
            .into_any_element()
    } else {
        connect(theme, gateway, cx).into_any_element()
    };
    div().flex().flex_col().items_center().gap(px(16.0)).pt(px(80.0)).pb(px(40.0)).child(body).child(other)
}

/// Connecting through a gateway: folded to a button until asked, then the address, client token and pairing code.
fn connect(theme: &Theme, gateway: &Gateway, cx: &mut Context<Workspace>) -> impl IntoElement {
    let Some((url, token, code)) = gateway.form.clone() else {
        return div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.0))
            .w(px(CARD_WIDTH))
            .child(div().text_xs().text_center().text_color(theme.text_muted).child(copy::CONNECT_GATEWAY_LEAD))
            .child(button_quiet(theme, "gateway-open", copy::CONNECT_GATEWAY).on_click(cx.listener(|this, _, _, cx| this.open_gateway_form(cx))));
    };
    let label = if gateway.busy { copy::PAIRING } else { copy::PAIR };
    let button = if gateway.busy {
        button_primary_busy(theme, "gateway-pair", label)
    } else {
        button_primary(theme, "gateway-pair", label).on_click(cx.listener(|this, _, _, cx| this.submit_gateway_pair(cx)))
    };
    card(theme)
        .w(px(CARD_WIDTH))
        .p(px(24.0))
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(icon(Icon::Cloud, STEP_BADGE, theme.text_secondary))
                .child(div().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary).child(copy::CONNECT_GATEWAY)),
        )
        .child(div().text_xs().text_color(theme.text_muted).child(copy::CONNECT_GATEWAY_LEAD))
        .child(field(theme, copy::GATEWAY_URL, url))
        .child(field(theme, copy::GATEWAY_TOKEN, token))
        .child(field(theme, copy::PAIR_CODE, code))
        .children(gateway.error.clone().map(|error| problem(theme, error)))
        .child(div().flex().justify_end().child(button))
}

/// The daemon did not answer, or no key was found: the error says what to do.
fn plain(theme: &Theme, url: String, reason: &str) -> impl IntoElement {
    card(theme)
        .w(px(CARD_WIDTH))
        .items_center()
        .p(px(32.0))
        .child(icon(Icon::Warning, GLYPH_SIZE, theme.warning))
        .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary).child(copy::OFFLINE_TITLE))
        .child(div().text_center().text_color(theme.text_secondary).child(reason.to_owned()))
        .child(mono(url).text_xs().text_color(theme.text_muted))
}

/// Something answered but refused the key: the likely cause, the steps, and buttons to try again or copy the address.
fn refused(theme: &Theme, url: String, cx: &mut Context<Workspace>) -> impl IntoElement {
    let mut steps = div().flex().flex_col().gap(px(10.0)).w_full().mt(px(8.0));
    for (number, step) in (1..).zip(copy::REFUSED_STEPS) {
        steps = steps.child(
            div()
                .flex()
                .items_start()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(STEP_BADGE))
                        .rounded_full()
                        .bg(theme.alpha_8)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(number.to_string()),
                )
                .child(div().flex_1().min_w_0().text_color(theme.text_secondary).child(step)),
        );
    }
    let copied = url.clone();
    card(theme)
        .w(px(CARD_WIDTH))
        .items_center()
        .p(px(32.0))
        .child(icon(Icon::Warning, GLYPH_SIZE, theme.warning))
        .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary).child(copy::REFUSED_TITLE))
        .child(div().text_center().text_color(theme.text_secondary).child(copy::REFUSED_LEAD))
        .child(steps)
        .child(mono(url).mt(px(8.0)).text_xs().text_color(theme.text_muted))
        .child(
            div()
                .flex()
                .gap(px(8.0))
                .mt(px(4.0))
                .child(button_quiet(theme, "copy-address", copy::COPY_ADDRESS).on_click(cx.listener(move |this, _, _, cx| this.copy_text(copied.clone(), cx))))
                .child(button_primary(theme, "try-again", copy::TRY_AGAIN).on_click(cx.listener(|this, _, _, cx| this.refresh(cx)))),
        )
        .child(div().text_xs().text_color(theme.text_muted).child(copy::REFUSED_RETRYING))
}
