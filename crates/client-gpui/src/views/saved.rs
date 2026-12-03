//! What a connection or SSH login row carries beyond its own fields: its icon, which opens the picker, and the eye,
//! which asks for the reveal code and shows the kept secret for a short while.

use gpui::{Context, Div, FontWeight, Hsla, IntoElement, ParentElement, SharedString, Styled, Svg, div, prelude::*, px, svg};
use hestia_proto::Saved;

use crate::assets::Icon;
use crate::copy;
use crate::marks::Mark;
use crate::theme::Theme;
use crate::views::connections::{field, problem};
use crate::views::kit::{brand_mark, button_primary, button_quiet, icon, icon_button, mono, tip};
use crate::workspace::Workspace;

/// A picker tile's side.
const TILE: f32 = 34.0;
/// The glyph or logo inside a tile.
const TILE_ICON: f32 = 18.0;

/// The icon the owner chose, or the default: the brand's logo, else `fallback`.
pub fn chosen_mark(theme: &Theme, chosen: Option<&str>, brand: Option<&str>, fallback: Icon, size: f32, ink: Hsla) -> Svg {
    match chosen.and_then(Mark::parse) {
        Some(Mark::Brand(slug)) => svg().path(Mark::logo_path(slug)).size(px(size)).flex_none().text_color(theme.brand(slug)),
        Some(Mark::Glyph(glyph)) => icon(glyph, size, ink),
        None => brand_mark(theme, brand, fallback, size, ink),
    }
}

/// A row's icon as a button that opens the picker.
pub fn mark_button(theme: &Theme, target: &Saved, mark: Svg, cx: &mut Context<Workspace>) -> impl IntoElement {
    let (hover, chosen) = (theme.alpha_6, target.clone());
    div()
        .id(SharedString::from(format!("mark-{}", key(target))))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(26.0))
        .rounded(px(6.0))
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .tooltip(tip(copy::CHANGE_ICON))
        .child(mark)
        .on_click(cx.listener(move |this, _, _, cx| this.toggle_picker(chosen.clone(), cx)))
}

/// The eye that asks for the reveal code.
pub fn eye_button(workspace: &Workspace, theme: &Theme, target: &Saved, cx: &mut Context<Workspace>) -> impl IntoElement {
    let shown = workspace.reveal.shown.as_ref().is_some_and(|(shown, _)| shown == target);
    let chosen = target.clone();
    icon_button(theme, SharedString::from(format!("reveal-{}", key(target))), if shown { Icon::Conceal } else { Icon::Reveal })
        .tooltip(tip(if shown { copy::HIDE_SECRET } else { copy::SHOW_SECRET }))
        .on_click(cx.listener(move |this, _, _, cx| this.toggle_reveal(chosen.clone(), cx)))
}

/// What opens under a row: the picker, the code prompt, or the secret. None when nothing is open for it.
pub fn under_row(workspace: &Workspace, theme: &Theme, target: &Saved, cx: &mut Context<Workspace>) -> Option<Div> {
    if workspace.picking.as_ref() == Some(target) {
        return Some(picker(theme, target, cx));
    }
    let reveal = &workspace.reveal;
    if let Some((_, secret)) = reveal.shown.as_ref().filter(|(shown, _)| shown == target) {
        return Some(secret_panel(theme, secret, cx));
    }
    let (_, code) = reveal.asking.as_ref().filter(|(asking, _)| asking == target)?;
    let unset = reveal.status.as_ref().is_some_and(|status| !status.set);
    let mut panel = div().flex().flex_col().gap(px(8.0)).p(px(12.0)).rounded(px(8.0)).bg(theme.alpha_4);
    if unset {
        return Some(panel.child(div().text_sm().text_color(theme.text_secondary).child(copy::SET_CODE_FIRST)));
    }
    panel = panel
        .child(
            div().flex().items_end().gap(px(8.0)).child(div().flex_1().child(field(theme, copy::ENTER_CODE, code.clone()))).child(
                button_primary(theme, SharedString::from(format!("reveal-go-{}", key(target))), if reveal.busy { copy::CHECKING } else { copy::SHOW_SECRET })
                    .on_click(cx.listener(|this, _, _, cx| this.submit_reveal(cx))),
            ),
        )
        .child(div().text_xs().text_color(theme.text_muted).child(copy::REVEAL_AUDITED));
    Some(panel.children(reveal.error.clone().map(|error| problem(theme, error))))
}

fn secret_panel(theme: &Theme, secret: &str, cx: &mut Context<Workspace>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .p(px(12.0))
        .rounded(px(8.0))
        .bg(theme.alpha_4)
        .child(mono(secret.to_owned()).text_sm().text_color(theme.text_primary).whitespace_normal())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().flex_1().text_xs().text_color(theme.text_muted).child(copy::SECRET_HIDES))
                .child(button_quiet(theme, "secret-copy", copy::COPY).on_click(cx.listener(|this, _, _, cx| this.copy_secret(cx))))
                .child(button_quiet(theme, "secret-hide", copy::HIDE_SECRET).on_click(cx.listener(|this, _, _, cx| this.hide_secret(cx)))),
        )
}

/// Every brand logo, then every glyph, and Default to put the row's own icon back.
fn picker(theme: &Theme, target: &Saved, cx: &mut Context<Workspace>) -> Div {
    let hover = theme.alpha_6;
    let tiles = Mark::all().map(|mark| {
        let chosen = target.clone();
        let drawn = match mark {
            Mark::Brand(slug) => svg().path(Mark::logo_path(slug)).size(px(TILE_ICON)).text_color(theme.brand(slug)),
            Mark::Glyph(glyph) => icon(glyph, TILE_ICON, theme.text_secondary),
        };
        div()
            .id(SharedString::from(format!("pick-{}", mark.name())))
            .flex()
            .items_center()
            .justify_center()
            .size(px(TILE))
            .rounded(px(8.0))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .tooltip(tip(copy::mark_name(mark)))
            .child(drawn)
            .on_click(cx.listener(move |this, _, _, cx| this.set_icon(chosen.clone(), Some(mark), cx)))
    });
    let reset = target.clone();
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .p(px(12.0))
        .rounded(px(8.0))
        .bg(theme.alpha_4)
        .child(
            div()
                .flex()
                .items_center()
                .child(div().flex_1().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_muted).child(copy::CHOOSE_ICON.to_uppercase()))
                .child(
                    button_quiet(theme, "pick-default", copy::DEFAULT_ICON).on_click(cx.listener(move |this, _, _, cx| this.set_icon(reset.clone(), None, cx))),
                ),
        )
        .child(div().flex().flex_wrap().gap(px(2.0)).children(tiles))
}

/// A short, unique id part for a saved thing's elements.
fn key(target: &Saved) -> String {
    match target {
        Saved::Connection(id) => format!("c-{id}"),
        Saved::Shell(id) => format!("s-{id}"),
    }
}
