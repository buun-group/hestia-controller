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
    // With nothing saved yet, the menu opens on the first built-in set rather than an empty tab.
    let group = terminals.group.or_else(|| terminals.quick.is_empty().then_some(0)).filter(|group| *group < copy::PRESET_GROUPS.len());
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
    menu = menu.child(tabs(theme, group, cx));
    menu =
        match group {
            Some(group) => {
                let set = &copy::PRESET_GROUPS[group];
                menu.child(div().flex().flex_wrap().gap(px(6.0)).children(set.presets.iter().enumerate().map(|(nth, preset)| {
                    chip(theme, SharedString::from(format!("preset-{id}-{group}-{nth}")), Some(set.mark), preset.label, preset.command, id, cx)
                })))
            }
            None if terminals.quick.is_empty() => menu.child(div().text_sm().text_color(theme.text_muted).child(copy::QUICK_EMPTY)),
            None => menu.child(div().flex().flex_wrap().gap(px(6.0)).children(terminals.quick.iter().map(|quick| {
                chip(theme, SharedString::from(format!("quick-{id}-{}", quick.id)), quick.icon.as_deref(), &quick.label, &quick.command, id, cx)
            }))),
        };
    if terminals.form.is_some() {
        menu = menu.child(form(workspace, theme, cx));
    }
    Some(menu.children(terminals.quick_error.clone().map(|error| problem(theme, error))))
}

/// The tabs: the owner's own commands, then each built-in set with its icon. `group` is the one shown.
fn tabs(theme: &Theme, group: Option<usize>, cx: &mut Context<Workspace>) -> Div {
    let tab = |key: SharedString, mark: Option<&str>, words: &'static str, on: bool, pick: Option<usize>, cx: &mut Context<Workspace>| {
        let hover = theme.alpha_6;
        div()
            .id(key)
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(10.0))
            .h(px(26.0))
            .rounded(px(6.0))
            .cursor_pointer()
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(if on { theme.text_primary } else { theme.text_muted })
            .when(on, |tab| tab.bg(theme.surface_card).shadow(theme.shadow_card()))
            .when(!on, |tab| tab.hover(move |style| style.bg(hover)))
            .child(chosen_mark(theme, mark, None, Icon::Pin, CHIP_ICON, theme.text_secondary))
            .child(words)
            .on_click(cx.listener(move |this, _, _, cx| this.choose_quick_group(pick, cx)))
    };
    let saved = tab("quick-tab-saved".into(), None, copy::QUICK_SAVED, group.is_none(), None, cx);
    let sets: Vec<_> = copy::PRESET_GROUPS
        .iter()
        .enumerate()
        .map(|(nth, set)| tab(SharedString::from(format!("quick-tab-{nth}")), Some(set.mark), set.name, group == Some(nth), Some(nth), cx))
        .collect();
    div().flex().flex_wrap().gap(px(2.0)).p(px(2.0)).rounded(px(8.0)).bg(theme.alpha_4).child(saved).children(sets)
}

/// One command to pick: its icon and name, with the line in its tooltip; picking it types the line into terminal `id`.
fn chip(theme: &Theme, key: SharedString, mark: Option<&str>, label: &str, command: &str, id: u64, cx: &mut Context<Workspace>) -> gpui::Stateful<Div> {
    let hover = theme.alpha_6;
    let line = command.to_owned();
    div()
        .id(key)
        .flex()
        .items_center()
        .gap(px(6.0))
        .px(px(10.0))
        .py(px(5.0))
        .rounded(px(6.0))
        .bg(theme.alpha_4)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .tooltip(tip(command.to_owned()))
        .child(chosen_mark(theme, mark, None, Icon::Terminal, CHIP_ICON, theme.text_secondary))
        .child(div().text_sm().text_color(theme.text_primary).child(label.to_owned()))
        .on_click(cx.listener(move |this, _, window, cx| this.insert_quick(id, &line, window, cx)))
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
