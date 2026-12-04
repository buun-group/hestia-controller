//! The connection form's choice of how to reach the device: straight to its address, or through one of the saved SSH
//! logins, for a device only that machine can see.

use gpui::{Context, Div, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};

use crate::connections::Form;
use crate::copy;
use crate::theme::Theme;
use crate::workspace::Workspace;

/// Adapters that read a machine over SSH themselves, or a cloud service, and so are never reached through a login.
const DIRECT_ONLY: [&str; 3] = ["host", "windows", "github"];

/// The choice, for an adapter that dials an address; none for one that cannot go through a login.
pub fn field(workspace: &Workspace, theme: &Theme, form: &Form, cx: &mut Context<Workspace>) -> Option<Div> {
    if DIRECT_ONLY.contains(&form.adapter.id.as_str()) || workspace.shells.list.is_empty() {
        return None;
    }
    let mut choices = div().flex().flex_wrap().gap(px(6.0)).child(chip(theme, "through-direct", copy::THROUGH_DIRECT.to_owned(), form.via.is_none(), None, cx));
    for login in &workspace.shells.list {
        let chosen = form.via.as_deref() == Some(login.id.as_str());
        choices = choices.child(chip(theme, &format!("through-{}", login.id), login.label.clone(), chosen, Some(login.id.clone()), cx));
    }
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(div().text_xs().text_color(theme.text_secondary).child(copy::THROUGH_FIELD))
            .child(choices)
            .child(div().text_xs().text_color(theme.text_muted).child(copy::THROUGH_HINT)),
    )
}

/// One choice.
fn chip(theme: &Theme, id: &str, label: String, chosen: bool, via: Option<String>, cx: &mut Context<Workspace>) -> impl IntoElement {
    let hover = theme.alpha_6;
    div()
        .id(SharedString::from(id.to_owned()))
        .px(px(10.0))
        .py(px(4.0))
        .rounded(px(999.0))
        .text_sm()
        .cursor_pointer()
        .border_1()
        .border_color(if chosen { theme.text_primary } else { theme.border_faint })
        .text_color(if chosen { theme.text_primary } else { theme.text_secondary })
        .hover(move |style| style.bg(hover))
        .on_click(cx.listener(move |this, _, _, cx| this.choose_through(via.clone(), cx)))
        .child(label)
}
