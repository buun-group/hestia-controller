//! The setup guide dialog: one step at a time, with a row of dots for where you are, the command in a block with a
//! Copy button, and Back and Next. Opened from the add form; the form stays behind it, filled in.

use gpui::{Context, Div, FontWeight, HighlightStyle, IntoElement, ParentElement, SharedString, Styled, StyledText, div, prelude::*, px};

use crate::assets::Icon;
use crate::copy;
use crate::highlight;
use crate::theme::{FONT_MONO, Theme};
use crate::views::frame::Corners;
use crate::views::kit::{ICON_SM, button_primary, button_quiet, icon};
use crate::workspace::Workspace;

/// The dialog's width.
const WIDTH: f32 = 560.0;
/// A step dot's size, and the current one's width.
const DOT: f32 = 6.0;
const DOT_CURRENT: f32 = 18.0;

/// The dialog over the window, when a guide is open.
pub fn render(workspace: &Workspace, theme: &Theme, corners: Corners, cx: &mut Context<Workspace>) -> Option<impl IntoElement> {
    let open = workspace.guide.as_ref()?;
    let guide = copy::guide(&open.adapter)?;
    let step = guide.steps.get(open.step)?;
    let (at, of) = (open.step + 1, guide.steps.len());
    let last = at == of;

    let dots = div().flex().items_center().gap(px(4.0)).children((0..of).map(|index| {
        let current = index == open.step;
        div().h(px(DOT)).w(px(if current { DOT_CURRENT } else { DOT })).rounded(px(DOT)).bg(if index <= open.step {
            theme.text_primary
        } else {
            theme.alpha_12
        })
    }));

    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(icon(Icon::Help, ICON_SM, theme.text_muted))
                .child(div().text_sm().text_color(theme.text_muted).child(guide.title)),
        )
        .child(
            div()
                .id("guide-close")
                .p(px(4.0))
                .rounded(px(6.0))
                .cursor_pointer()
                .hover(|style| style.opacity(0.7))
                .on_click(cx.listener(|this, _, _, cx| this.close_guide(cx)))
                .child(icon(Icon::Close, ICON_SM, theme.text_muted)),
        );

    let footer = div()
        .flex()
        .items_center()
        .justify_between()
        .mt(px(8.0))
        .child(div().flex().items_center().gap(px(10.0)).child(dots).child(div().text_xs().text_color(theme.text_muted).child(copy::guide_step(at, of))))
        .child(
            div()
                .flex()
                .gap(px(8.0))
                .when(open.step > 0, |row| {
                    row.child(button_quiet(theme, "guide-back", copy::GUIDE_BACK).on_click(cx.listener(|this, _, _, cx| this.move_guide(false, cx))))
                })
                .child(
                    button_primary(theme, "guide-next", if last { copy::GUIDE_DONE } else { copy::GUIDE_NEXT })
                        .on_click(cx.listener(|this, _, _, cx| this.move_guide(true, cx))),
                ),
        );

    Some(
        corners
            .round(div(), Corners::ALL)
            .id("guide-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.surface_overlay)
            .on_click(cx.listener(|this, _, _, cx| this.close_guide(cx)))
            .child(
                div()
                    .id("guide-dialog")
                    .w(px(WIDTH))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .p(px(20.0))
                    .rounded(px(12.0))
                    .bg(theme.surface_card)
                    .shadow(theme.shadow_dialog())
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(header)
                    .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary).child(step.title))
                    .child(div().text_sm().text_color(theme.text_secondary).child(step.body))
                    .children(step.code.as_ref().map(|code| code_block(theme, "guide-copy", code.shell, code.text, cx)))
                    .child(footer),
            ),
    )
}

/// A command in a block, with where to run it and a Copy button.
pub fn code_block(theme: &Theme, id: &'static str, shell: &'static str, code: impl Into<SharedString>, cx: &mut Context<Workspace>) -> Div {
    let code: SharedString = code.into();
    // A closing newline, so the last line runs when pasted instead of waiting at the prompt to join the next paste.
    let text = format!("{code}\n");
    div()
        .flex()
        .flex_col()
        .rounded(px(8.0))
        .border_1()
        .border_color(theme.border_faint)
        .bg(theme.alpha_4)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .px(px(12.0))
                .py(px(6.0))
                .border_b_1()
                .border_color(theme.border_faint)
                .child(div().text_xs().text_color(theme.text_muted).child(shell))
                .child(
                    div()
                        .id(id)
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .px(px(8.0))
                        .py(px(2.0))
                        .rounded(px(6.0))
                        .text_xs()
                        .text_color(theme.text_secondary)
                        .cursor_pointer()
                        .hover(|style| style.opacity(0.7))
                        .on_click(cx.listener(move |this, _, _, cx| this.copy_text(text.clone(), cx)))
                        .child(icon(Icon::Copy, 12.0, theme.text_secondary))
                        .child(copy::GUIDE_COPY),
                ),
        )
        .child(
            div()
                .px(px(12.0))
                .py(px(10.0))
                .font_family(FONT_MONO)
                .text_xs()
                .text_color(theme.text_primary)
                .children(code.lines().map(|line| div().child(coloured(theme, line.to_owned())))),
        )
}

/// One line of a command, each part in its colour.
fn coloured(theme: &Theme, line: String) -> StyledText {
    let spans =
        highlight::line(&line).into_iter().map(|(range, token)| (range, HighlightStyle { color: Some(theme.syntax(token)), ..HighlightStyle::default() }));
    StyledText::new(line).with_highlights(spans)
}
