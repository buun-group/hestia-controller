//! The panel at the foot of the window. Open, it holds the terminal under a grab strip: the pointer turns to the
//! row-resize arrows over it and a grip lights up; drag it to resize, double click it for the default height. Folded,
//! it is a bar that opens it again. Opening and folding glide between the two heights; with reduce motion on they
//! jump. The terminal inside is always laid out at the open height, so the shell is not resized frame by frame.

use gpui::{
    Animation, AnimationExt, Context, IntoElement, MouseButton, MouseDownEvent, ParentElement, SharedString, Styled, Window, div, ease_out_quint, prelude::*,
    px,
};

use super::{Place, name, render, stage_pill};
use crate::assets::Icon;
use crate::copy;
use crate::theme::Theme;
use crate::views::kit::{DURATION_NORMAL, ICON_SM, icon_button, tip};
use crate::views::saved::chosen_mark;
use crate::workspace::Workspace;

/// The folded panel's bar height.
const BAR: f32 = 38.0;
/// The grab strip's height, laid over the panel's top edge.
const GRAB: f32 = 9.0;
/// The grip in the strip's middle.
const GRIP_WIDTH: f32 = 44.0;
const GRIP_HEIGHT: f32 = 4.0;
/// The group the strip and its grip share, so pointing at the strip lights the grip.
const EDGE_GROUP: &str = "panel-edge";

/// Terminal `id` in the panel, open or folded.
pub fn panel(workspace: &Workspace, theme: &Theme, id: u64, window: &mut Window, cx: &mut Context<Workspace>) -> Option<gpui::AnyElement> {
    let session = workspace.terminal(id)?;
    let terminals = &workspace.terminals;
    let (collapsed, height, dragging) = (terminals.collapsed, terminals.height, terminals.resizing);
    let still = workspace.chrome.prefs.reduce_motion;

    let content = if collapsed {
        let hover = theme.alpha_4;
        div()
            .id("panel-bar")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.0))
            .h(px(BAR))
            .px(px(14.0))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(chosen_mark(theme, session.shell.icon.as_deref(), None, Icon::Terminal, ICON_SM, theme.text_secondary))
            .child(div().flex_1().min_w_0().truncate().text_sm().text_color(theme.text_primary).child(name(session)))
            .child(stage_pill(session, theme))
            .child(icon_button(theme, "panel-open", Icon::CaretUp).tooltip(tip(copy::EXPAND_PANEL)))
            .on_click(cx.listener(|this, _, window, cx| this.toggle_panel(window, cx)))
            .into_any_element()
    } else {
        div().flex_none().h(px(height)).child(render(workspace, theme, id, Place::Panel, window, cx)).into_any_element()
    };

    let (grip_rest, grip_lit) = (theme.alpha_8, theme.text_muted);
    let edge = div()
        .id(EDGE_GROUP)
        .group(EDGE_GROUP)
        .absolute()
        .top_0()
        .left_0()
        .w_full()
        .h(px(GRAB))
        .flex()
        .justify_center()
        .pt(px(3.0))
        .cursor_row_resize()
        .tooltip(tip(copy::DRAG_PANEL))
        .child(
            div()
                .w(px(GRIP_WIDTH))
                .h(px(GRIP_HEIGHT))
                .rounded(px(GRIP_HEIGHT))
                .bg(if dragging { grip_lit } else { grip_rest })
                .group_hover(EDGE_GROUP, move |style| style.bg(grip_lit)),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, event: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                if event.click_count > 1 {
                    this.reset_panel_height(cx);
                } else {
                    this.start_panel_resize(cx);
                }
            }),
        );

    let (from, to) = if collapsed { (height, BAR) } else { (BAR, height) };
    let shell = div()
        .relative()
        .flex()
        .flex_col()
        .flex_none()
        .overflow_hidden()
        .border_t_1()
        .border_color(theme.border_faint)
        .bg(theme.surface_body)
        .child(content)
        .when(!collapsed, |shell| shell.child(edge));
    // The glide runs once per open or fold; after it, and while dragging, the height follows the state directly.
    if still {
        return Some(shell.h(px(to)).into_any_element());
    }
    let glide = SharedString::from(format!("panel-{id}-{collapsed}"));
    Some(
        shell
            .with_animation(glide, Animation::new(DURATION_NORMAL).with_easing(ease_out_quint()), move |shell, delta| shell.h(px(from + (to - from) * delta)))
            .into_any_element(),
    )
}
