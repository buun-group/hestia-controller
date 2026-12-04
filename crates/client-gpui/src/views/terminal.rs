//! An open terminal: a slim header (the login, where it stands, reconnect, full screen, close) over the grid. The grid
//! takes the keyboard while shown, so every key goes to the shell; Ctrl+Shift+C and Ctrl+Shift+V copy and paste. The
//! grid measures itself as it lays out, and the terminal follows its size.

mod grid;
mod menu;

use gpui::{
    Context, FontWeight, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement, ScrollEvent, Styled, Window, canvas, div,
    prelude::*, px,
};

use crate::assets::Icon;
use crate::copy;
use crate::keys;
use crate::terminal::{Session, Stage};
use crate::theme::{FONT_MONO, Theme};
use crate::views::kit::{ICON_SM, button_quiet, icon_button, pill, tip};
use crate::workspace::Workspace;
use grid::Frame;

/// The folded panel's bar height.
const PANEL_BAR: f32 = 38.0;
/// The panel's drag edge.
const PANEL_EDGE: f32 = 5.0;
/// The gap between the grid and its well's edge.
const WELL_PAD: f32 = 10.0;
/// The keys that copy and paste, with Ctrl and Shift held.
const COPY_KEY: &str = "c";
const PASTE_KEY: &str = "v";

/// Where a terminal is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The main pane.
    Page,
    /// The whole window and screen.
    Full,
    /// The panel at the foot of the window.
    Panel,
}

/// Where a terminal stands, in words and colours.
fn stage_pill(session: &Session, theme: &Theme) -> gpui::Div {
    let shell = &session.shell;
    let (words, ink, wash) = match &session.stage {
        Stage::Waiting | Stage::Opening => (copy::TERMINAL_OPENING.to_owned(), theme.text_muted, theme.alpha_6),
        Stage::Open => (copy::login_name(&shell.user, &shell.host), theme.success, theme.success_bg),
        Stage::Ended(_) => (copy::TERMINAL_ENDED.to_owned(), theme.text_muted, theme.alpha_6),
        Stage::Locked(_) => (copy::TERMINAL_LOCKED.to_owned(), theme.warning, theme.warning_bg),
    };
    pill(words, ink, wash)
}

/// The terminal's name: the title the shell set, else the login's.
fn name(session: &Session) -> String {
    session.title.clone().filter(|title| !title.is_empty()).unwrap_or_else(|| session.shell.label.clone())
}

/// The slim row over the grid: the shell's title or the login's name, where it stands, and the controls for `place`.
fn header(session: &Session, theme: &Theme, place: Place, cx: &mut Context<Workspace>) -> gpui::Div {
    let (id, shell) = (session.id, &session.shell);
    let full = place == Place::Full;
    div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .px(px(4.0))
        .child(crate::views::saved::chosen_mark(theme, shell.icon.as_deref(), None, Icon::Terminal, ICON_SM, theme.text_secondary))
        .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::MEDIUM).text_color(theme.text_primary).child(name(session)))
        .child(stage_pill(session, theme))
        .when(matches!(session.stage, Stage::Ended(_)), |row| {
            row.child(button_quiet(theme, ("reconnect", id), copy::RECONNECT).on_click(cx.listener(move |this, _, _, cx| this.reconnect_terminal(id, cx))))
        })
        .child(
            icon_button(theme, ("quick", id), Icon::Action)
                .tooltip(tip(copy::QUICK_COMMANDS))
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_quick_menu(id, cx))),
        )
        .when(place == Place::Panel, |row| {
            row.child(
                icon_button(theme, ("fold", id), Icon::CaretDown)
                    .tooltip(tip(copy::COLLAPSE_PANEL))
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_panel(window, cx))),
            )
            .child(
                icon_button(theme, ("undock", id), Icon::Maximise)
                    .tooltip(tip(copy::UNDOCK_TERMINAL))
                    .on_click(cx.listener(move |this, _, window, cx| this.show_terminal(id, window, cx))),
            )
        })
        .when(place == Place::Page, |row| {
            row.child(
                icon_button(theme, ("dock", id), Icon::Dock)
                    .tooltip(tip(copy::DOCK_TERMINAL))
                    .on_click(cx.listener(move |this, _, window, cx| this.dock_terminal(id, window, cx))),
            )
        })
        .when(place != Place::Panel, |row| {
            row.child(
                icon_button(theme, ("full", id), if full { Icon::ExitFullScreen } else { Icon::FullScreen })
                    .tooltip(tip(if full { copy::EXIT_FULL_SCREEN } else { copy::FULL_SCREEN }))
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_terminal_full(window, cx))),
            )
        })
        .child(
            icon_button(theme, ("close", id), Icon::Close)
                .tooltip(tip(copy::CLOSE_TERMINAL))
                .on_click(cx.listener(move |this, _, window, cx| this.close_terminal(id, window, cx))),
        )
}

/// Why an ended terminal ended, floating over the foot of its grid.
fn banner(theme: &Theme, why: &str) -> gpui::Div {
    div()
        .absolute()
        .bottom(px(WELL_PAD))
        .left(px(WELL_PAD))
        .right(px(WELL_PAD))
        .px(px(12.0))
        .py(px(8.0))
        .rounded(px(8.0))
        .bg(theme.surface_card)
        .shadow(theme.shadow_card())
        .text_sm()
        .text_color(theme.text_secondary)
        .font_family(crate::theme::FONT_SANS)
        .child(format!("{}: {why}", copy::TERMINAL_ENDED))
}

/// Terminal `id`, drawn at `place`; fills the pane it is given.
pub fn render(workspace: &Workspace, theme: &Theme, id: u64, place: Place, window: &mut Window, cx: &mut Context<Workspace>) -> gpui::AnyElement {
    let Some(session) = workspace.terminal(id) else {
        return div().into_any_element();
    };
    let full = place == Place::Full;
    let header = header(session, theme, place, cx);
    let menu = menu::quick_menu(workspace, theme, id, cx);
    let focused = session.focus.is_focused(window);
    let frame = Frame::of(&session.term, theme, focused);
    let cell = grid::cell(window);
    let workspace_entity = cx.entity();
    let surface = canvas(
        move |bounds, _, cx| {
            workspace_entity.update(cx, |this, cx| this.size_terminal(id, bounds, cell, cx));
        },
        move |bounds, (), window, cx| frame.paint(bounds, cell, window, cx),
    )
    .size_full();

    let ended = match &session.stage {
        Stage::Ended(why) => Some(why.clone()),
        _ => None,
    };
    let locked = match &session.stage {
        Stage::Locked(why) => Some(menu::lock_card(theme, session, why.as_deref(), cx)),
        _ => None,
    };
    let well = div()
        .id(("terminal", id))
        .key_context("Terminal")
        .track_focus(&session.focus)
        .relative()
        .flex_1()
        .min_h_0()
        .p(px(WELL_PAD))
        .rounded(px(if full { 0.0 } else { 10.0 }))
        .bg(theme.terminal_ground())
        .font_family(FONT_MONO)
        .cursor_text()
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
            let keystroke = &event.keystroke;
            let held = keystroke.modifiers.control && keystroke.modifiers.shift;
            if held && keystroke.key == COPY_KEY {
                this.terminal_copy(id, cx);
            } else if held && keystroke.key == PASTE_KEY {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    this.terminal_paste(id, &text, cx);
                }
            } else {
                let app_cursor = this.terminal(id).is_some_and(|session| session.term.mode().contains(alacritty_terminal::term::TermMode::APP_CURSOR));
                let Some(bytes) = keys::encode(keystroke, app_cursor) else { return };
                this.terminal_keys(id, &bytes, cx);
            }
            cx.stop_propagation();
        }))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                if let Some(session) = this.terminal(id) {
                    window.focus(&session.focus, cx);
                }
                if let Some((point, side)) = this.terminal_point(id, event.position) {
                    this.terminal_select(id, point, side, event.modifiers.shift, cx);
                }
            }),
        )
        .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
            if event.pressed_button == Some(MouseButton::Left)
                && let Some((point, side)) = this.terminal_point(id, event.position)
            {
                this.terminal_select(id, point, side, true, cx);
            }
        }))
        .on_scroll(cx.listener(move |this, event: &ScrollEvent, _, cx| {
            let lines = f32::from(event.delta.pixel_delta(cell.height).y) / f32::from(cell.height).max(1.0);
            // A wheel step is a few lines at most, so the rounded value fits an i32.
            #[allow(clippy::cast_possible_truncation)]
            let lines = if lines.abs() < 1.0 && lines != 0.0 { lines.signum() as i32 } else { lines.round() as i32 };
            if lines != 0 {
                this.terminal_scroll(id, lines, cx);
            }
        }))
        .child(surface)
        .children(ended.map(|why| banner(theme, &why)));

    let (gap, pad) = match place {
        Place::Full => (6.0, 6.0),
        Place::Panel => (8.0, 10.0),
        Place::Page => (10.0, 16.0),
    };
    div()
        .flex()
        .flex_col()
        .size_full()
        .gap(px(gap))
        .p(px(pad))
        .bg(if full { theme.terminal_ground() } else { theme.surface_body })
        .child(header)
        .children(menu)
        .map(|page| if let Some(locked) = locked { page.child(locked) } else { page.child(well) })
        .when(place == Place::Page, |page| page.child(div().px(px(4.0)).text_xs().text_color(theme.text_muted).child(copy::TERMINAL_KEYS)))
        .into_any_element()
}

/// The panel at the foot of the window: its drag edge over the terminal, or the folded bar.
pub fn panel(workspace: &Workspace, theme: &Theme, id: u64, window: &mut Window, cx: &mut Context<Workspace>) -> Option<gpui::AnyElement> {
    let session = workspace.terminal(id)?;
    let terminals = &workspace.terminals;
    if terminals.collapsed {
        let hover = theme.alpha_4;
        let bar = div()
            .id("panel-bar")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.0))
            .h(px(PANEL_BAR))
            .px(px(14.0))
            .border_t_1()
            .border_color(theme.border_faint)
            .bg(theme.surface_body)
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(crate::views::saved::chosen_mark(theme, session.shell.icon.as_deref(), None, Icon::Terminal, ICON_SM, theme.text_secondary))
            .child(div().flex_1().min_w_0().truncate().text_sm().text_color(theme.text_primary).child(name(session)))
            .child(stage_pill(session, theme))
            .child(icon_button(theme, "panel-open", Icon::CaretUp).tooltip(tip(copy::EXPAND_PANEL)))
            .on_click(cx.listener(|this, _, window, cx| this.toggle_panel(window, cx)));
        return Some(bar.into_any_element());
    }
    let edge_hover = theme.alpha_6;
    let edge = div()
        .id("panel-edge")
        .flex_none()
        .h(px(PANEL_EDGE))
        .w_full()
        .border_t_1()
        .border_color(theme.border_faint)
        .cursor_row_resize()
        .hover(move |style| style.bg(edge_hover))
        .tooltip(tip(copy::DRAG_PANEL))
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _: &MouseDownEvent, _, cx| this.start_panel_resize(cx)));
    Some(
        div()
            .flex()
            .flex_col()
            .flex_none()
            .h(px(terminals.height))
            .child(edge)
            .child(div().flex_1().min_h_0().child(render(workspace, theme, id, Place::Panel, window, cx)))
            .into_any_element(),
    )
}
