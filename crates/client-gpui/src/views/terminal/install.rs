//! The Install monitoring card over a terminal: what it will do and Install, the reveal code when terminals are
//! locked, the wait, and how it went.

use gpui::{Context, Div, FontWeight, ParentElement, Styled, div, prelude::*, px};

use crate::assets::Icon;
use crate::copy;
use crate::terminal::{InstallStage, Session};
use crate::theme::Theme;
use crate::views::connections::{field, problem};
use crate::views::kit::{ICON_SM, button_primary, button_primary_busy, button_quiet, icon};
use crate::workspace::Workspace;

/// The card over terminal `session`, when it is open there.
pub fn install_card(workspace: &Workspace, theme: &Theme, session: &Session, cx: &mut Context<Workspace>) -> Option<Div> {
    let install = workspace.terminals.install.as_ref().filter(|install| install.terminal == session.id)?;
    let id = session.id;
    let title = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(icon(Icon::Broadcast, ICON_SM, theme.text_secondary))
        .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary).child(copy::INSTALL_MONITORING));
    let close = || button_quiet(theme, ("install-close", id), copy::CANCEL).on_click(cx.listener(move |this, _, _, cx| this.toggle_install(id, cx)));
    let install_button = || button_primary(theme, ("install-run", id), copy::INSTALL).on_click(cx.listener(|this, _, _, cx| this.run_install(cx)));
    let words = |text: String| div().text_sm().text_color(theme.text_secondary).child(text);
    let card =
        div().flex().flex_col().gap(px(10.0)).p(px(14.0)).rounded(px(10.0)).bg(theme.surface_card).border_1().border_color(theme.border_faint).child(title);
    let buttons = |row: Div| div().flex().items_center().justify_end().gap(px(8.0)).child(row);
    let card = match &install.stage {
        InstallStage::Asking => card
            .child(words(copy::install_monitoring_body(&session.shell.label)))
            .child(buttons(div().flex().gap(px(8.0)).child(close()).child(install_button()))),
        InstallStage::Locked(why) => {
            let mut card = card.child(words(copy::INSTALL_NEEDS_CODE.to_owned()));
            if let Some(code) = install.code.clone() {
                card =
                    card.child(div().flex().items_end().gap(px(8.0)).child(div().flex_1().child(field(theme, copy::ENTER_CODE, code))).child(install_button()));
            }
            card.children(why.clone().map(|why| problem(theme, why))).child(buttons(div().child(close())))
        }
        InstallStage::Installing => {
            card.child(words(copy::INSTALLING.to_owned())).child(buttons(div().child(button_primary_busy(theme, ("install-busy", id), copy::INSTALL))))
        }
        InstallStage::Done(text) => card.child(div().text_sm().text_color(theme.success).child(text.clone())).child(buttons(div().child(close()))),
        InstallStage::Failed(why) => card.child(problem(theme, why.clone())).child(buttons(div().flex().gap(px(8.0)).child(close()).child(install_button()))),
    };
    Some(card)
}
