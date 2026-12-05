//! Saved credentials on the Connections page: the card that lists and keeps them, and the add form's choice of one in
//! place of typing the user and key.

use gpui::{Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};

use crate::assets::Icon;
use crate::connections::Form;
use crate::copy;
use crate::theme::Theme;
use crate::views::connections::{field, problem};
use crate::views::kit::{
    ICON_SM, button_primary, button_primary_busy, button_quiet, card, card_title, empty_state, icon, mono, skeleton_rows, tile, with_icon,
};
use crate::workspace::Workspace;

/// The page: its heading, then the card.
pub fn page(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .w_full()
        .min_w_0()
        .gap(px(24.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(div().text_2xl().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary).child(copy::CREDENTIALS_PAGE))
                .child(div().text_color(theme.text_muted).child(copy::CREDENTIALS_LEAD)),
        )
        .child(render(workspace, theme, cx))
}

/// The card: each saved credential with Remove, then the form that keeps one, or its button.
fn render(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let kept = &workspace.credentials;
    let mut panel = card(theme)
        .gap(px(10.0))
        .child(card_title(theme, Icon::Key, copy::CREDENTIALS))
        .child(div().text_xs().text_color(theme.text_muted).child(copy::CREDENTIALS_HINT));
    if !kept.loaded {
        panel = panel.child(skeleton_rows(theme, "credentials-wait", 2, workspace.chrome.prefs.reduce_motion));
    } else if kept.list.is_empty() && kept.form.is_none() {
        panel = panel.child(empty_state(theme, Icon::Key, copy::CREDENTIALS_NONE));
    }
    for info in &kept.list {
        let id = info.id.clone();
        panel = panel.child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .py(px(8.0))
                .border_t_1()
                .border_color(theme.border_faint)
                .child(tile(theme, Icon::Key, theme.text_secondary))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.0))
                        .child(div().truncate().text_color(theme.text_primary).child(info.label.clone()))
                        .child(
                            mono(info.user.clone().unwrap_or_else(|| copy::CREDENTIAL_NO_USER.to_owned())).text_xs().truncate().text_color(theme.text_muted),
                        ),
                )
                .child(
                    button_quiet(theme, SharedString::from(format!("credential-remove-{id}")), copy::CREDENTIAL_REMOVE)
                        .on_click(cx.listener(move |this, _, _, cx| this.remove_credential(id.clone(), cx))),
                ),
        );
    }
    match &kept.form {
        Some(form) => panel
            .child(field(theme, copy::CREDENTIAL_NAME, form.label.clone()))
            .child(
                div()
                    .flex()
                    .gap(px(12.0))
                    .child(div().flex_1().child(field(theme, copy::CREDENTIAL_USER, form.user.clone())))
                    .child(div().flex_1().child(field(theme, copy::CREDENTIAL_SECRET, form.secret.clone()))),
            )
            .children(form.error.clone().map(|error| problem(theme, error)))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.0))
                    .child(button_quiet(theme, "credential-cancel", copy::CANCEL).on_click(cx.listener(|this, _, _, cx| this.close_credential_form(cx))))
                    .child(if form.saving {
                        button_primary_busy(theme, "credential-save", copy::CREDENTIAL_SAVING)
                    } else {
                        button_primary(theme, "credential-save", copy::CREDENTIAL_SAVE).on_click(cx.listener(|this, _, _, cx| this.save_credential(cx)))
                    }),
            ),
        None => panel.child(
            div().flex().child(
                with_icon(button_quiet(theme, "credential-add", copy::CREDENTIAL_ADD), Icon::Add, theme.text_secondary)
                    .on_click(cx.listener(|this, _, _, cx| this.open_credential_form(cx))),
            ),
        ),
    }
}

/// The add form's choice: type the user and key, or use a saved credential. None when nothing is saved.
pub fn picker(workspace: &Workspace, theme: &Theme, form: &Form, cx: &mut Context<Workspace>) -> Option<Div> {
    let list = &workspace.credentials.list;
    if list.is_empty() {
        return None;
    }
    let mut choices =
        div().flex().flex_wrap().gap(px(6.0)).child(chip(theme, "credential-type", copy::CREDENTIAL_TYPE.to_owned(), form.credential.is_none(), None, cx));
    for info in list {
        let chosen = form.credential.as_deref() == Some(info.id.as_str());
        choices = choices.child(chip(theme, &format!("credential-{}", info.id), info.label.clone(), chosen, Some(info.id.clone()), cx));
    }
    Some(field(theme, copy::CREDENTIAL_PICK, choices))
}

/// The line that stands in for the key field while a saved credential fills it.
pub fn uses(workspace: &Workspace, theme: &Theme, form: &Form) -> Option<Div> {
    let id = form.credential.as_deref()?;
    let label = workspace.credentials.list.iter().find(|info| info.id == id).map_or(id, |info| info.label.as_str());
    Some(
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .text_sm()
            .text_color(theme.text_secondary)
            .child(icon(Icon::Key, ICON_SM, theme.text_muted))
            .child(copy::credential_uses(label)),
    )
}

/// One choice.
fn chip(theme: &Theme, id: &str, label: String, chosen: bool, credential: Option<String>, cx: &mut Context<Workspace>) -> impl IntoElement {
    let hover = theme.alpha_6;
    let glyph = if credential.is_some() { Icon::Key } else { Icon::Code };
    div()
        .id(SharedString::from(id.to_owned()))
        .flex()
        .items_center()
        .gap(px(6.0))
        .px(px(10.0))
        .py(px(4.0))
        .rounded(px(999.0))
        .text_sm()
        .cursor_pointer()
        .border_1()
        .border_color(if chosen { theme.text_primary } else { theme.border_faint })
        .text_color(if chosen { theme.text_primary } else { theme.text_secondary })
        .when(chosen, |chip| chip.bg(theme.alpha_4))
        .hover(move |style| style.bg(hover))
        .on_click(cx.listener(move |this, _, _, cx| this.choose_credential(credential.clone(), cx)))
        .child(icon(if chosen { Icon::Check } else { glyph }, ICON_SM - 2.0, if chosen { theme.text_primary } else { theme.text_muted }))
        .child(label)
}
