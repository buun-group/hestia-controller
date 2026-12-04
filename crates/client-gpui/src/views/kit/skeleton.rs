//! Skeletons: soft blocks in the shape of what is still loading, so a page keeps its layout while it waits. They
//! pulse slowly between two washes; with reduce motion on they hold still.

use std::time::Duration;

use gpui::{Animation, AnimationExt, Div, ElementId, IntoElement, ParentElement, Styled, div, pulsating_between, px};

use crate::theme::Theme;

/// One full pulse, out and back.
const PULSE: Duration = Duration::from_millis(1600);
/// The faintest and fullest the block gets.
const FAINT: f32 = 0.45;
const FULL: f32 = 1.0;
/// A text line's height, and the gap between lines.
const LINE: f32 = 12.0;
const LINE_GAP: f32 = 10.0;
/// The widths a group of lines takes, in turn, so they read as text and not a grid.
const WIDTHS: [f32; 4] = [0.92, 0.74, 0.86, 0.58];

/// A block `width` by `height`; `None` width fills the row. `id` keeps its pulse apart from others.
pub fn skeleton(theme: &Theme, id: impl Into<ElementId>, width: Option<f32>, height: f32, still: bool) -> impl IntoElement {
    let block = div().h(px(height)).rounded(px(6.0)).bg(theme.alpha_8);
    let block = match width {
        Some(width) => block.w(px(width)),
        None => block.w_full(),
    };
    if still {
        return block.into_any_element();
    }
    block.with_animation(id, Animation::new(PULSE).repeat().with_easing(pulsating_between(FAINT, FULL)), gpui::Styled::opacity).into_any_element()
}

/// `count` lines of text that is still loading, in a column. `id` names the group.
pub fn skeleton_lines(theme: &Theme, id: &str, count: usize, still: bool) -> Div {
    div().flex().flex_col().gap(px(LINE_GAP)).children((0..count).map(|line| {
        let share = WIDTHS[line % WIDTHS.len()];
        div().w(gpui::relative(share)).child(skeleton(theme, ElementId::Name(format!("{id}-{line}").into()), None, LINE, still))
    }))
}

/// `count` list rows still loading: a square for the icon, then two lines. `id` names the group.
pub fn skeleton_rows(theme: &Theme, id: &str, count: usize, still: bool) -> Div {
    div().flex().flex_col().gap(px(14.0)).children((0..count).map(|row| {
        let name = |part: &str| ElementId::Name(format!("{id}-{row}-{part}").into());
        div().flex().items_center().gap(px(12.0)).child(skeleton(theme, name("icon"), Some(28.0), 28.0, still)).child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .gap(px(7.0))
                .child(div().w(gpui::relative(WIDTHS[row % WIDTHS.len()] * 0.6)).child(skeleton(theme, name("title"), None, LINE, still)))
                .child(div().w(gpui::relative(WIDTHS[(row + 1) % WIDTHS.len()] * 0.4)).child(skeleton(theme, name("sub"), None, 10.0, still))),
        )
    }))
}
