//! The settings popover, opened from the cog in the title bar (or Ctrl+, / Cmd+,). It holds the theme, as a segmented
//! choice like buun-mail's General settings, and Reduce motion as a switch; more settings join it here. A click outside or Escape closes it.

use gpui::{Anchor, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, anchored, deferred, div, point, prelude::*, px};

use crate::assets::Icon;
use crate::copy;
use crate::theme::{Theme, ThemePreference};
use crate::views::connections::{field, problem};
use crate::views::frame;
use crate::views::kit::{ICON_SM, button_primary, icon, pill, switch};
use crate::views::titlebar::TITLEBAR_HEIGHT;
use crate::workspace::Workspace;

/// The popover's width.
const WIDTH: f32 = 300.0;
/// The gap between the popover and the window's edge and title bar.
const OFFSET: f32 = 6.0;
/// Paints the popover over everything but a confirmation.
const PRIORITY: usize = 2;

/// The popover, when open.
pub fn render(workspace: &Workspace, theme: &Theme, window: &Window, cx: &mut Context<Workspace>) -> Option<impl IntoElement> {
    if !workspace.chrome.settings_open {
        return None;
    }
    let inset = frame::inset(window);
    let corner = point(window.viewport_size().width - inset - px(OFFSET), inset + px(TITLEBAR_HEIGHT + OFFSET));
    let panel = div()
        .id("settings")
        .occlude()
        .w(px(WIDTH))
        .flex()
        .flex_col()
        .gap(px(12.0))
        .p(px(14.0))
        .rounded(px(10.0))
        .bg(theme.surface_card)
        .shadow(theme.shadow_dialog())
        .on_mouse_down_out(cx.listener(|this, _, _, cx| this.dismiss_settings(cx)))
        .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_muted).child(copy::SETTINGS.to_uppercase()))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(div().font_weight(FontWeight::MEDIUM).text_color(theme.text_primary).child(copy::THEME))
                .child(div().text_xs().text_color(theme.text_muted).child(copy::THEME_HINT)),
        )
        .child(segmented(workspace.chrome.prefs.theme, theme, cx))
        .child(div().h(px(1.0)).bg(theme.border_faint))
        .child(
            div()
                .id("reduce-motion")
                .flex()
                .items_center()
                .gap(px(12.0))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.toggle_reduce_motion(cx)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.0))
                        .child(div().font_weight(FontWeight::MEDIUM).text_color(theme.text_primary).child(copy::REDUCE_MOTION))
                        .child(div().text_xs().text_color(theme.text_muted).child(copy::REDUCE_MOTION_HINT)),
                )
                .child(switch(workspace.chrome.prefs.reduce_motion, theme)),
        )
        .child(div().h(px(1.0)).bg(theme.border_faint))
        .child(reveal_code(workspace, theme, cx));
    Some(deferred(anchored().position(corner).anchor(Anchor::TopRight).snap_to_window().child(panel)).with_priority(PRIORITY))
}

/// The theme as a segmented choice: a sunken track, the chosen option raised on it.
fn segmented(chosen: ThemePreference, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let hover_ink = theme.text_primary;
    div().flex().p(px(2.0)).rounded(px(8.0)).bg(theme.alpha_6).children(ThemePreference::ALL.map(|preference| {
        let on = preference == chosen;
        div()
            .id(SharedString::from(format!("theme-{}", copy::theme_preference(preference))))
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .h(px(28.0))
            .rounded(px(6.0))
            .cursor_pointer()
            .text_sm()
            .text_color(if on { theme.text_primary } else { theme.text_secondary })
            .when(on, |option| option.bg(theme.surface_card).shadow(theme.shadow_card()))
            .when(!on, |option| option.hover(move |style| style.text_color(hover_ink)))
            .child(icon(theme_icon(preference), ICON_SM, if on { theme.text_primary } else { theme.text_muted }))
            .child(copy::theme_preference(preference))
            .on_click(cx.listener(move |this, _, window, cx| this.set_theme(preference, window, cx)))
    }))
}

/// The reveal code: whether one is set, and the fields to set or change it.
fn reveal_code(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let reveal = &workspace.reveal;
    let set = reveal.status.as_ref().is_some_and(|status| status.set);
    let (state, ink, wash) = if set { (copy::REVEAL_SET, theme.success, theme.success_bg) } else { (copy::REVEAL_NOT_SET, theme.text_muted, theme.alpha_6) };
    let mut section = div()
        .flex()
        .flex_col()
        .gap(px(10.0))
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

/// The glyph for a theme preference, as buun-mail's.
fn theme_icon(preference: ThemePreference) -> Icon {
    match preference {
        ThemePreference::System => Icon::Desktop,
        ThemePreference::Light => Icon::Sun,
        ThemePreference::Dark => Icon::Moon,
    }
}
