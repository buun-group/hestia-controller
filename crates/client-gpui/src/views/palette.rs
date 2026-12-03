//! The command palette over the dimmed window: the search field, the matching rows under their group names with the
//! chosen one raised, and the keys to use it along the foot. A click outside or Escape closes it.

use gpui::{Context, FontWeight, IntoElement, KeyBinding, ParentElement, SharedString, Styled, Window, actions, div, prelude::*, px};

use crate::assets::Icon;
use crate::copy;
use crate::theme::Theme;
use crate::views::frame::Corners;
use crate::views::kit::{ICON_MD, ICON_SM, icon};
use crate::workspace::Workspace;

actions!(palette, [Up, Down, Choose]);

/// The key context the palette's keys apply in.
const CONTEXT: &str = "Palette";
/// The palette's width, its list's tallest, and its gap from the top of the window.
const WIDTH: f32 = 620.0;
const LIST_MAX: f32 = 380.0;
const TOP: f32 = 96.0;
/// A row's height.
const ROW: f32 = 40.0;

/// Binds the palette's keys, once at startup.
pub fn bind_keys(cx: &mut gpui::App) {
    cx.bind_keys([
        KeyBinding::new("up", Up, Some(CONTEXT)),
        KeyBinding::new("down", Down, Some(CONTEXT)),
        KeyBinding::new("ctrl-p", Up, Some(CONTEXT)),
        KeyBinding::new("ctrl-n", Down, Some(CONTEXT)),
        KeyBinding::new("enter", Choose, Some(CONTEXT)),
    ]);
}

/// The palette, when open.
pub fn render(workspace: &Workspace, theme: &Theme, window: &Window, cx: &mut Context<Workspace>) -> Option<impl IntoElement> {
    let palette = workspace.palette.as_ref()?;
    let rows = workspace.palette_rows(cx);
    let mut list = div().id("palette-list").track_scroll(&palette.scroll).max_h(px(LIST_MAX)).overflow_y_scroll().p(px(6.0)).flex().flex_col();
    let mut group = "";
    for (index, row) in rows.iter().enumerate() {
        if row.group != group {
            group = row.group;
            list = list.child(
                div()
                    .px(px(10.0))
                    .pt(px(if index == 0 { 4.0 } else { 10.0 }))
                    .pb(px(4.0))
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.text_muted)
                    .child(group),
            );
        }
        let on = index == palette.chosen;
        let hover = theme.alpha_4;
        list = list.child(
            div()
                .id(SharedString::from(format!("palette-row-{index}")))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(12.0))
                .h(px(ROW))
                .px(px(10.0))
                .rounded(px(8.0))
                .cursor_pointer()
                .when(on, |row| row.bg(theme.alpha_8))
                .when(!on, |row| row.hover(move |style| style.bg(hover)))
                .child(icon(row.icon, ICON_SM, if on { theme.text_primary } else { theme.text_muted }))
                .child(div().flex_none().text_sm().font_weight(FontWeight::MEDIUM).text_color(theme.text_primary).child(row.title.clone()))
                .child(div().flex_1().min_w_0().truncate().text_xs().text_color(theme.text_muted).child(row.hint.clone()))
                .when(on, |row| row.child(icon(Icon::Enter, ICON_SM, theme.text_muted)))
                .on_click(cx.listener(move |this, _, window, cx| this.run_palette(Some(index), window, cx))),
        );
    }
    if rows.is_empty() {
        list = list.child(div().p(px(18.0)).text_sm().text_color(theme.text_muted).child(copy::PALETTE_EMPTY));
    }
    let panel = div()
        .id("palette")
        .occlude()
        .key_context(CONTEXT)
        .on_action(cx.listener(|this, _: &Up, _, cx| this.move_palette(-1, cx)))
        .on_action(cx.listener(|this, _: &Down, _, cx| this.move_palette(1, cx)))
        .on_action(cx.listener(|this, _: &Choose, window, cx| this.run_palette(None, window, cx)))
        .on_click(|_, _, cx| cx.stop_propagation())
        .w(px(WIDTH))
        .flex()
        .flex_col()
        .overflow_hidden()
        .rounded(px(14.0))
        .bg(theme.surface_card)
        .border_1()
        .border_color(theme.border_faint)
        .shadow(theme.shadow_dialog())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .px(px(14.0))
                .py(px(10.0))
                .border_b_1()
                .border_color(theme.border_faint)
                .child(icon(Icon::Search, ICON_MD, theme.text_muted))
                .child(div().flex_1().child(palette.input.clone())),
        )
        .child(list)
        .child(foot(theme));
    Some(
        Corners::of(window)
            .round(div(), Corners::ALL)
            .id("palette-backdrop")
            .occlude()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(TOP))
            .bg(theme.surface_overlay)
            .on_click(cx.listener(|this, _, window, cx| this.close_palette(window, cx)))
            .child(panel),
    )
}

/// The keys to use the palette, along its foot.
fn foot(theme: &Theme) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(px(16.0))
        .px(px(16.0))
        .h(px(36.0))
        .border_t_1()
        .border_color(theme.border_faint)
        .text_xs()
        .text_color(theme.text_muted)
        .child(key_hint(theme, &["\u{2191}", "\u{2193}"], copy::PALETTE_MOVE))
        .child(key_hint(theme, &["Enter"], copy::PALETTE_OPEN))
        .child(key_hint(theme, &["Esc"], copy::CLOSE))
}

/// Key chips and what they do, for the foot.
fn key_hint(theme: &Theme, keys: &[&'static str], words: &'static str) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .children(keys.iter().map(|key| {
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
                .child(*key)
        }))
        .child(words)
}
