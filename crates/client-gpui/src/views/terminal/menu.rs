//! What opens over a terminal's grid: the quick command menu (pick one to type it in; save a new one with its icon)
//! and, while terminals are locked, the code prompt in place of the grid.

use gpui::{Context, Div, FontWeight, ParentElement, SharedString, Styled, div, prelude::*, px, svg};

use crate::assets::Icon;
use crate::copy;
use crate::marks::Mark;
use crate::terminal::Session;
use crate::theme::Theme;
use crate::views::connections::{field, problem};
use crate::views::kit::{ICON_SM, button_primary, button_quiet, icon, tip, with_icon};
use crate::views::saved::chosen_mark;
use crate::workspace::Workspace;

/// A quick command chip's icon.
const CHIP_ICON: f32 = 14.0;
/// An icon choice's side, and its glyph.
const PICK: f32 = 28.0;
const PICK_ICON: f32 = 15.0;

/// The prompt a locked terminal shows in place of its grid.
pub fn lock_card(theme: &Theme, session: &Session, why: Option<&str>, cx: &mut Context<Workspace>) -> Div {
    let id = session.id;
    let mut card = div().flex().flex_col().gap(px(10.0)).w(px(360.0)).p(px(20.0)).rounded(px(10.0)).bg(theme.surface_card).shadow(theme.shadow_card()).child(
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(icon(Icon::Lock, ICON_SM, theme.text_secondary))
            .child(div().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary).child(copy::TERMINAL_LOCKED)),
    );
    if let Some(code) = session.code.clone() {
        card = card.child(
            div()
                .flex()
                .items_end()
                .gap(px(8.0))
                .child(div().flex_1().child(field(theme, copy::ENTER_CODE, code)))
                .child(button_primary(theme, ("unlock", id), copy::UNLOCK).on_click(cx.listener(move |this, _, _, cx| this.unlock_terminal(id, cx)))),
        );
    }
    card = card.child(div().text_xs().text_color(theme.text_muted).child(copy::UNLOCK_HINT));
    let well = div().flex().flex_1().min_h_0().items_center().justify_center().rounded(px(10.0)).bg(theme.alpha_4);
    well.child(card.children(why.map(|why| problem(theme, why.to_owned()))))
}

/// Terminal `id`'s quick command menu, when it is open.
pub fn quick_menu(workspace: &Workspace, theme: &Theme, id: u64, cx: &mut Context<Workspace>) -> Option<Div> {
    if workspace.terminals.menu != Some(id) {
        return None;
    }
    let terminals = &workspace.terminals;
    let hover = theme.alpha_6;
    let chips = terminals.quick.iter().map(|quick| {
        let command = quick.command.clone();
        div()
            .id(SharedString::from(format!("quick-{id}-{}", quick.id)))
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(10.0))
            .py(px(5.0))
            .rounded(px(6.0))
            .bg(theme.alpha_4)
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .tooltip(tip(quick.command.clone()))
            .child(chosen_mark(theme, quick.icon.as_deref(), None, Icon::Terminal, CHIP_ICON, theme.text_secondary))
            .child(div().text_sm().text_color(theme.text_primary).child(quick.label.clone()))
            .on_click(cx.listener(move |this, _, window, cx| this.insert_quick(id, &command, window, cx)))
    });
    let mut menu =
        div().flex().flex_col().gap(px(10.0)).p(px(12.0)).rounded(px(10.0)).bg(theme.surface_card).border_1().border_color(theme.border_faint).child(
            div()
                .flex()
                .items_center()
                .child(div().flex_1().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_muted).child(copy::QUICK_COMMANDS.to_uppercase()))
                .child(
                    with_icon(button_quiet(theme, ("quick-new", id), copy::QUICK_NEW), Icon::Add, theme.text_secondary)
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_quick_form(cx))),
                ),
        );
    menu = if terminals.quick.is_empty() {
        menu.child(div().text_sm().text_color(theme.text_muted).child(copy::QUICK_EMPTY))
    } else {
        menu.child(div().flex().flex_wrap().gap(px(6.0)).children(chips))
    };
    if terminals.form.is_some() {
        menu = menu.child(form(workspace, theme, cx));
    }
    Some(menu.children(terminals.quick_error.clone().map(|error| problem(theme, error))))
}

/// The new quick command form, and the saved ones to remove.
fn form(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> Div {
    let Some(form) = &workspace.terminals.form else { return div() };
    let hover = theme.alpha_6;
    let picks = Mark::all().map(|mark| {
        let name = mark.name();
        let chosen = form.icon.as_deref() == Some(name.as_str());
        let drawn = match mark {
            Mark::Brand(slug) => svg().path(Mark::logo_path(slug)).size(px(PICK_ICON)).text_color(theme.brand(slug)),
            Mark::Glyph(glyph) => icon(glyph, PICK_ICON, theme.text_secondary),
        };
        div()
            .id(SharedString::from(format!("quick-pick-{name}")))
            .flex()
            .items_center()
            .justify_center()
            .size(px(PICK))
            .rounded(px(6.0))
            .cursor_pointer()
            .when(chosen, |tile| tile.bg(theme.alpha_8))
            .hover(move |style| style.bg(hover))
            .tooltip(tip(copy::mark_name(mark)))
            .child(drawn)
            .on_click(cx.listener(move |this, _, _, cx| this.choose_quick_icon(Some(name.clone()), cx)))
    });
    let saved = workspace.terminals.quick.iter().map(|quick| {
        let forget = quick.id.clone();
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(chosen_mark(theme, quick.icon.as_deref(), None, Icon::Terminal, CHIP_ICON, theme.text_muted))
            .child(div().flex_1().min_w_0().truncate().text_sm().text_color(theme.text_secondary).child(format!("{}  {}", quick.label, quick.command)))
            .child(
                button_quiet(theme, SharedString::from(format!("quick-forget-{}", quick.id)), copy::QUICK_FORGET)
                    .on_click(cx.listener(move |this, _, _, cx| this.forget_quick(forget.clone(), cx))),
            )
    });
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .pt(px(10.0))
        .border_t_1()
        .border_color(theme.border_faint)
        .child(div().flex().gap(px(8.0)).child(div().w(px(180.0)).child(form.label.clone())).child(div().flex_1().child(form.command.clone())))
        .child(div().flex().flex_wrap().gap(px(2.0)).children(picks))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().flex_1().text_xs().text_color(theme.text_muted).child(copy::QUICK_HINT))
                .child(button_primary(theme, "quick-save", copy::QUICK_SAVE).on_click(cx.listener(|this, _, _, cx| this.save_quick(cx)))),
        )
        .children(saved)
}
