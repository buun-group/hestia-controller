//! What a deploy or an agent's start would really do, as the daemon read it from the exact content that would run: one
//! line each, with what gives away control of a machine, a cluster or a key marked. A thing the daemon could not read
//! arrives as a marked line too, so nothing is left out in silence.

use gpui::{Div, FontWeight, ParentElement, SharedString, Stateful, Styled, div, prelude::*, px};
use hestia_core::Effect;

use crate::assets::Icon;
use crate::theme::Theme;
use crate::views::kit::{ICON_SM, icon, mono};

/// The width of a line's label.
const LABEL: f32 = 130.0;
/// The tallest the content box gets before it scrolls.
const CONTENT_HEIGHT: f32 = 320.0;

/// The lines, those to weigh first.
pub fn lines(theme: &Theme, effects: &[Effect]) -> Div {
    let (risks, notes): (Vec<&Effect>, Vec<&Effect>) = effects.iter().partition(|effect| effect.risk);
    div().flex().flex_col().gap(px(4.0)).children(risks.into_iter().chain(notes).map(|effect| line(theme, effect)))
}

fn line(theme: &Theme, effect: &Effect) -> Div {
    let ink = if effect.risk { theme.warning } else { theme.text_secondary };
    let mark = if effect.risk { icon(Icon::Warning, ICON_SM, ink) } else { icon(Icon::Check, ICON_SM, theme.text_muted) };
    div()
        .flex()
        .items_start()
        .gap(px(8.0))
        .text_xs()
        .child(mark)
        .child(div().w(px(LABEL)).flex_none().font_weight(FontWeight::MEDIUM).text_color(ink).child(effect.label.clone()))
        .child(div().flex_1().min_w_0().text_color(theme.text_primary).child(effect.value.clone()))
}

/// The exact content, line by line in a box that scrolls.
pub fn content(theme: &Theme, id: impl Into<SharedString>, text: &str) -> Stateful<Div> {
    div()
        .id(id.into())
        .flex()
        .flex_col()
        .max_h(px(CONTENT_HEIGHT))
        .overflow_y_scroll()
        .p(px(10.0))
        .rounded(px(8.0))
        .bg(theme.alpha_4)
        .children(text.lines().map(|line| mono(if line.is_empty() { " ".to_owned() } else { line.to_owned() }).text_xs().text_color(theme.text_primary)))
}
