//! The bar along the top of the window: the mark and the sidebar toggle on the left; refresh, settings, help and (when a
//! newer release is out) a green update button on the right, then the window's own minimise, maximise and close where
//! the app draws its decorations. The bar drags the window; a double
//! click maximises. Windows does both itself from the hit areas the bar marks (`WindowControlArea`), so there every
//! button occludes the drag area under it. Every icon button names itself in a tooltip. While a refresh runs, the mark plays its Refreshing move.

use gpui::{ClickEvent, Context, Decorations, IntoElement, MouseButton, ParentElement, Styled, Window, WindowControlArea, div, prelude::*, px};

use crate::assets::Icon;
use crate::copy;
use crate::theme::Theme;
use crate::views::frame::Corners;
use crate::views::kit::{icon, icon_button, tinted_button, tip, tip_keys};
use crate::views::mark::{self, Motion};
use crate::workspace::Workspace;

/// The search pill's width.
const SEARCH_WIDTH: f32 = 280.0;
/// The bar's height, as `--titlebar-height`.
pub const TITLEBAR_HEIGHT: f32 = 44.0;
/// Room for macOS's traffic lights.
const MACOS_INSET: f32 = 80.0;
/// The bar's left padding elsewhere.
const INSET: f32 = 16.0;
/// A window control's width.
const CONTROL_WIDTH: f32 = 44.0;
/// The mark's size in the bar.
const MARK_SIZE: f32 = 24.0;

/// The title bar.
pub fn render(workspace: &Workspace, theme: &Theme, window: &Window, cx: &mut Context<Workspace>) -> impl IntoElement {
    // Windows draws no frame for a client-decorated window but still answers `Server` here.
    let client_decorated = cfg!(target_os = "windows") || matches!(window.window_decorations(), Decorations::Client { .. });
    let sidebar_tip = if workspace.chrome.collapsed(window) { copy::EXPAND_SIDEBAR } else { copy::COLLAPSE_SIDEBAR };
    let settings_open = workspace.chrome.settings_open;

    Corners::of(window)
        .round(div(), Corners::TOP)
        .id("title-bar")
        .flex()
        .flex_none()
        .items_center()
        .gap(px(4.0))
        .h(px(TITLEBAR_HEIGHT))
        .pl(px(if cfg!(target_os = "macos") { MACOS_INSET } else { INSET }))
        .bg(theme.surface_sunken)
        .border_b_1()
        .border_color(theme.border_faint)
        .window_control_area(WindowControlArea::Drag)
        .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
        .on_click(|event: &ClickEvent, window, _| {
            if event.click_count() == 2 {
                window.zoom_window();
            }
        })
        .child(
            mark::lockup(
                mark::either("title-mark", workspace.refreshing.then_some(Motion::Refreshing), MARK_SIZE, workspace.chrome.prefs.reduce_motion),
                MARK_SIZE,
                theme.text_primary,
            )
            .mr(px(10.0)),
        )
        .child(stop_drag(
            icon_button(theme, "toggle-sidebar", Icon::Sidebar)
                .tooltip(tip_keys(sidebar_tip, crate::TOGGLE_SIDEBAR_KEY))
                .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
        ))
        .child(div().flex_1().flex().justify_center().child(stop_drag(search_pill(theme, cx))))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(2.0))
                .pr(px(8.0))
                .child(stop_drag(super::bell::button(workspace, theme, cx)))
                .child(stop_drag(
                    icon_button(theme, "refresh-button", Icon::Refresh)
                        .tooltip(tip_keys(copy::REFRESH, crate::REFRESH_KEY))
                        .when(workspace.refreshing, |button| button.opacity(0.5))
                        .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
                ))
                .child(stop_drag(
                    icon_button(theme, "settings-button", Icon::Settings)
                        .when(settings_open, |button| button.bg(theme.alpha_8))
                        .when(!settings_open, |button| button.tooltip(tip_keys(copy::SETTINGS, crate::SETTINGS_KEY)))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_settings(cx))),
                ))
                .child(stop_drag(
                    icon_button(theme, "help-button", Icon::Help).tooltip(tip(copy::HELP)).on_click(|_, _, cx| cx.open_url(hestia_proto::REPOSITORY)),
                ))
                .when_some(workspace.newer_release(), |row, release| {
                    row.child(stop_drag(
                        tinted_button(theme, "update-button", Icon::Update, theme.success)
                            .tooltip(tip(copy::update_available(&release.version)))
                            .on_click(cx.listener(|this, _, _, cx| this.open_settings(crate::chrome::Section::Updates, cx))),
                    ))
                }),
        )
        .when(client_decorated, |bar| bar.child(window_controls(theme, window)))
}

/// Minimise, maximise and close, for windows the app decorates itself (Linux, Windows).
fn window_controls(theme: &Theme, window: &Window) -> impl IntoElement {
    let maximised = window.is_maximized();
    let control = |id: &'static str, glyph: Icon, words: &'static str, hover, area| {
        let ink = theme.text_primary;
        div()
            .id(id)
            .occlude()
            .window_control_area(area)
            .flex()
            .items_center()
            .justify_center()
            .w(px(CONTROL_WIDTH))
            .h_full()
            .cursor_pointer()
            .hover(move |style| style.bg(hover).text_color(ink))
            .tooltip(tip(words))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(icon(glyph, 14.0, theme.text_secondary))
    };
    let (zoom_icon, zoom_words) = if maximised { (Icon::Restore, copy::RESTORE) } else { (Icon::Maximise, copy::MAXIMISE) };
    div()
        .flex()
        .h_full()
        .border_l_1()
        .border_color(theme.border_faint)
        .child(control("minimise", Icon::Minimise, copy::MINIMISE, theme.alpha_8, WindowControlArea::Min).on_click(|_, window, _| window.minimize_window()))
        .child(control("maximise", zoom_icon, zoom_words, theme.alpha_8, WindowControlArea::Max).on_click(|_, window, _| window.zoom_window()))
        .child(control("close", Icon::Close, copy::CLOSE, theme.window_close_hover, WindowControlArea::Close).on_click(|_, _, cx| cx.quit()))
}

/// Keeps a press on a button from starting a window drag, and on Windows from landing in the drag area.
fn stop_drag<E: InteractiveElement>(element: E) -> E {
    element.occlude().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// The search pill in the middle of the title bar: opens the command palette, and shows its shortcut.
fn search_pill(theme: &Theme, cx: &mut Context<Workspace>) -> gpui::Stateful<gpui::Div> {
    let hover = theme.alpha_8;
    div()
        .id("search-pill")
        .flex()
        .items_center()
        .gap(px(8.0))
        .w(px(SEARCH_WIDTH))
        .h(px(28.0))
        .pl(px(10.0))
        .pr(px(4.0))
        .rounded(px(8.0))
        .bg(theme.alpha_4)
        .border_1()
        .border_color(theme.border_faint)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .text_xs()
        .text_color(theme.text_muted)
        .child(icon(Icon::Search, 14.0, theme.text_muted))
        .child(div().flex_1().child(copy::SEARCH))
        .children(crate::PALETTE_KEY.split('-').map(|key| {
            div()
                .px(px(5.0))
                .h(px(18.0))
                .min_w(px(18.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.0))
                .bg(theme.alpha_6)
                .text_size(px(10.5))
                .child(copy::key_name(key))
        }))
        .on_click(cx.listener(|this, _, window, cx| this.toggle_palette(window, cx)))
}
