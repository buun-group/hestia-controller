//! The link card on a reporter machine's page: where its link stands, making a link code with the reveal code, the
//! command to run on the machine, unlinking, and setting up the terminal login that goes through the link.

use gpui::{Context, Div, FontWeight, ParentElement, Styled, div, prelude::*, px};
use hestia_core::Resource;

use crate::assets::Icon;
use crate::copy;
use crate::theme::Theme;
use crate::views::connections::{field, problem};
use crate::views::guide::code_block;
use crate::views::kit::{button_danger, button_primary, button_quiet, card, card_title, dot};
use crate::workspace::Workspace;

/// The link card for `resource`, when it is a reporter's machine with no terminal login yet and no form open.
pub fn card_for(workspace: &Workspace, theme: &Theme, resource: &Resource, cx: &mut Context<Workspace>) -> Option<Div> {
    let connection = workspace.reporter_of(resource)?;
    if workspace.shell_for(&resource.id).is_some() || workspace.shells.form.as_ref().is_some_and(|form| form.resource.as_ref() == Some(&resource.id)) {
        return None;
    }
    let links = &workspace.links;
    if links.connection.as_deref() != Some(connection.as_str()) {
        return None;
    }
    let status = links.status.clone().unwrap_or_default();
    let (words, colour) = match (status.linked, status.online) {
        (true, true) => (copy::LINK_ONLINE, theme.success),
        (true, false) => (copy::LINK_OFFLINE, theme.warning),
        (false, _) => (copy::LINK_OFF, theme.text_muted),
    };
    let mut body = card(theme)
        .child(card_title(theme, Icon::Gateway, copy::LINK_TITLE))
        .child(div().text_xs().text_color(theme.text_muted).child(copy::LINK_LEAD))
        .child(div().flex().items_center().gap(px(8.0)).child(dot(colour)).child(div().text_sm().text_color(theme.text_secondary).child(words)));
    if status.linked {
        let target = resource.clone();
        let unlink = if links.arming { copy::UNLINK_CONFIRM } else { copy::UNLINK };
        body = body.child(div().text_xs().text_color(theme.text_muted).child(copy::LINK_KEY_ONLY)).child(
            div()
                .flex()
                .gap(px(8.0))
                .child(
                    button_primary(theme, "link-ssh", copy::SET_UP_LINKED_SSH)
                        .on_click(cx.listener(move |this, _, _, cx| this.open_linked_shell_form(&target, cx))),
                )
                .child(button_danger(theme, "link-unlink", unlink).on_click(cx.listener(|this, _, _, cx| this.unlink_machine(cx)))),
        );
    } else if let Some(reveal) = &links.reveal {
        let label = if links.busy { copy::LINKING } else { copy::MAKE_LINK_CODE };
        body = body.child(
            div()
                .flex()
                .items_end()
                .gap(px(8.0))
                .child(div().flex_1().child(field(theme, copy::ENTER_CODE, reveal.clone())))
                .child(button_quiet(theme, "link-make-code", label).on_click(cx.listener(|this, _, _, cx| this.make_link_code(cx)))),
        );
        if let Some(made) = &links.code {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(div().text_xs().font_weight(FontWeight::MEDIUM).text_color(theme.text_secondary).child(copy::LINK_CODE_READY))
                    .child(code_block(theme, "link-command", copy::LINK_SHELL, copy::link_command(&made.code), cx)),
            );
        }
    }
    Some(body.children(links.error.clone().map(|error| problem(theme, error))))
}
