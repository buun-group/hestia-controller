//! Connections, Add a machine: one button makes a one-time install line for Linux and macOS and one for Windows, each
//! with Copy. Pasted on a machine, the line installs the reporter as a service and adds the machine through the
//! gateway.

use gpui::{Context, Div, FontWeight, ParentElement, SharedString, Styled, div, prelude::*, px};

use crate::assets::Icon;
use crate::copy;
use crate::theme::Theme;
use crate::views::connections::problem;
use crate::views::kit::{button_primary, button_primary_busy, button_quiet, card, card_title, mono};
use crate::workspace::Workspace;

/// The card.
pub fn render(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> Div {
    let enroll = &workspace.gateway.enroll;
    let label = if enroll.made.is_some() { copy::NEW_INSTALL_LINE } else { copy::MAKE_INSTALL_LINE };
    let button = if enroll.busy {
        button_primary_busy(theme, "enroll-make", copy::MAKING_LINE)
    } else {
        button_primary(theme, "enroll-make", label).on_click(cx.listener(|this, _, _, cx| this.make_install_line(cx)))
    };
    let mut body = card(theme)
        .child(card_title(theme, Icon::Broadcast, copy::ADD_MACHINE))
        .child(div().text_sm().text_color(theme.text_secondary).child(copy::ADD_MACHINE_LEAD))
        .child(div().flex().child(button));
    if let Some(made) = &enroll.made {
        body = body
            .child(line(theme, "enroll-unix", copy::LINE_UNIX, made.unix.clone(), cx))
            .child(line(theme, "enroll-windows", copy::LINE_WINDOWS, made.windows.clone(), cx))
            .child(div().text_xs().text_color(theme.text_muted).child(copy::LINE_NOTE));
    }
    body.children(enroll.error.clone().map(|error| problem(theme, error)))
}

/// One install line under its heading, with Copy.
fn line(theme: &Theme, id: &'static str, heading: &'static str, text: String, cx: &mut Context<Workspace>) -> Div {
    let copied = text.clone();
    div().flex().flex_col().gap(px(6.0)).child(div().text_xs().font_weight(FontWeight::MEDIUM).text_color(theme.text_secondary).child(heading)).child(
        div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .p(px(10.0))
            .rounded(px(8.0))
            .bg(theme.alpha_6)
            .child(mono(SharedString::from(text)).flex_1().min_w_0().text_xs().text_color(theme.text_primary))
            .child(button_quiet(theme, id, copy::COPY).on_click(cx.listener(move |this, _, _, cx| this.copy_text(copied.clone(), cx)))),
    )
}
