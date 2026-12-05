//! Settings, Security: the reveal code (set or change it), and the terminal lock it turns on and off.

use gpui::{Context, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*, px};

use crate::assets::Icon;
use crate::copy;
use crate::theme::Theme;
use crate::views::connections::{field, problem};
use crate::views::kit::{ICON_SM, button_primary, icon, pill};
use crate::views::settings::divider;
use crate::workspace::Workspace;

/// The section.
pub fn render(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    div().flex().flex_col().gap(px(20.0)).child(reveal_code(workspace, theme, cx)).child(divider(theme)).child(terminal_lock(workspace, theme, cx))
}

/// The reveal code: whether one is set, and the fields to set or change it.
fn reveal_code(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let reveal = &workspace.reveal;
    let set = reveal.status.as_ref().is_some_and(|status| status.set);
    let (state, ink, wash) = if set { (copy::REVEAL_SET, theme.success, theme.success_bg) } else { (copy::REVEAL_NOT_SET, theme.text_muted, theme.alpha_6) };
    let mut section = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .max_w(px(420.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().flex_1().font_weight(FontWeight::MEDIUM).text_color(theme.text_primary).child(copy::REVEAL_CODE))
                .child(pill(state, ink, wash)),
        )
        .child(div().text_xs().text_color(theme.text_muted).child(copy::REVEAL_CODE_HINT));
    if let Some((current, new)) = &reveal.form {
        if set {
            section = section.child(field(theme, copy::CURRENT_CODE, current.clone()));
        }
        section = section
            .child(field(theme, copy::NEW_CODE, new.clone()))
            .child(div().flex().child(button_primary(theme, "reveal-save", copy::SAVE_CODE).on_click(cx.listener(|this, _, _, cx| this.save_reveal_code(cx)))));
    }
    section.children(reveal.saved.clone().map(|saved| match saved {
        Ok(()) => div().text_xs().text_color(theme.success).child(copy::CODE_SAVED),
        Err(error) => problem(theme, error),
    }))
}

/// The terminal lock: on or off, and the code field that turns it over. It needs a reveal code set first.
fn terminal_lock(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let reveal = &workspace.reveal;
    let set = reveal.status.as_ref().is_some_and(|status| status.set);
    let on = reveal.terminal_locked.unwrap_or(false);
    let (state, ink, wash) =
        if on { (copy::TERMINAL_LOCK_ON, theme.success, theme.success_bg) } else { (copy::TERMINAL_LOCK_OFF, theme.text_muted, theme.alpha_6) };
    let mut section = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .max_w(px(420.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(icon(Icon::Lock, ICON_SM, theme.text_secondary))
                .child(div().flex_1().font_weight(FontWeight::MEDIUM).text_color(theme.text_primary).child(copy::TERMINAL_LOCK))
                .child(pill(state, ink, wash)),
        )
        .child(div().text_xs().text_color(theme.text_muted).child(copy::TERMINAL_LOCK_LEAD));
    if !set {
        return section.child(div().text_sm().text_color(theme.text_secondary).child(copy::SET_CODE_FIRST));
    }
    if let Some(code) = &reveal.lock_field {
        section = section.child(
            div().flex().items_end().gap(px(8.0)).child(div().flex_1().child(field(theme, copy::ENTER_CODE, code.clone()))).child(
                button_primary(theme, "terminal-lock", if on { copy::UNLOCK_TERMINALS } else { copy::LOCK_TERMINALS })
                    .on_click(cx.listener(|this, _, _, cx| this.flip_terminal_lock(cx))),
            ),
        );
    }
    section.children(reveal.lock_error.clone().map(|error| problem(theme, error)))
}
