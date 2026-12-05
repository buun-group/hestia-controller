//! The kit's icon-led pieces: a card heading with its icon, a button with an icon before its words, a row's leading
//! icon square, and the empty state a card shows when it has nothing to list. Part of `kit.rs`.

use gpui::{Div, ElementId, Hsla, InteractiveElement, ParentElement, Stateful, Styled, div, px};

use super::{ICON_SM, ICON_XS, card_heading, icon, icon_button, spinner};
use crate::assets::Icon;
use crate::theme::Theme;

/// A row's leading icon square.
const TILE: f32 = 32.0;

/// A card's heading with its icon before it.
pub fn card_title(theme: &Theme, glyph: Icon, title: &'static str) -> Div {
    div().flex().items_center().gap(px(8.0)).child(icon(glyph, ICON_SM, theme.text_muted)).child(card_heading(theme, title))
}

/// A button with an icon before its words.
pub fn with_icon(button: Stateful<Div>, glyph: Icon, ink: Hsla) -> Stateful<Div> {
    button.flex_row_reverse().justify_end().child(icon(glyph, ICON_SM - 1.0, ink))
}

/// An icon on a soft square, leading a row.
pub fn tile(theme: &Theme, glyph: Icon, ink: Hsla) -> Div {
    div().flex().flex_none().items_center().justify_center().size(px(TILE)).rounded(px(8.0)).bg(theme.alpha_4).child(icon(glyph, ICON_SM, ink))
}

/// What a card shows when it has nothing to list: its icon on a soft square, and a line saying so.
pub fn empty_state(theme: &Theme, glyph: Icon, text: &'static str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(12.0))
        .py(px(10.0))
        .px(px(12.0))
        .rounded(px(10.0))
        .border_1()
        .border_dashed()
        .border_color(theme.alpha_12)
        .child(tile(theme, glyph, theme.text_muted))
        .child(div().text_sm().text_color(theme.text_secondary).child(text))
}

/// The refresh button: the arrow, turning and not clickable while `busy`.
pub fn refresh_button(theme: &Theme, id: impl Into<ElementId>, busy: bool) -> Stateful<Div> {
    let id = id.into();
    if busy {
        div().id(id.clone()).flex().items_center().justify_center().size(px(TILE)).child(spinner(id, ICON_XS + 3.0, theme.text_muted))
    } else {
        icon_button(theme, id, Icon::Refresh)
    }
}
