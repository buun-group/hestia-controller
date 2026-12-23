//! The window's lower right corner: the update pop-up while a newer Hestia is out (Install, What's new, dismiss for
//! this version), and below it the last toast, such as "Hestia 0.3.0 is up to date" or why an install failed.

use gpui::{Context, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*, px};

use crate::assets::Icon;
use crate::copy;
use crate::theme::Theme;
use crate::views::kit::{ICON_MD, button_primary, button_quiet, icon, icon_button, tip};
use crate::workspace::Workspace;

/// The corner stack's width.
const WIDTH: f32 = 360.0;
/// Its gap from the window's edges.
const EDGE: f32 = 16.0;

/// The pop-up and the toast, when either shows.
pub fn render(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> Option<impl IntoElement> {
    let offer = workspace.offered_release();
    let toast = workspace.updates.toast.clone();
    if offer.is_none() && toast.is_none() {
        return None;
    }
    let mut stack = div().absolute().bottom(px(EDGE)).right(px(EDGE)).w(px(WIDTH)).flex().flex_col().gap(px(8.0));
    if let Some(release) = offer {
        let installing = workspace.updates.installing;
        let current = workspace.running_version();
        stack = stack.child(
            card(theme)
                .id("update-prompt")
                .child(icon(Icon::Update, ICON_MD, theme.success))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(4.0))
                        .child(div().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary).child(copy::update_prompt(&release.version)))
                        .child(div().text_xs().text_color(theme.text_muted).child(copy::update_prompt_detail(&current)))
                        .child(
                            div()
                                .flex()
                                .gap(px(8.0))
                                .mt(px(6.0))
                                .child(
                                    button_primary(theme, "prompt-install", if installing { copy::DOWNLOADING } else { copy::INSTALL })
                                        .when(installing, |button| button.opacity(0.6))
                                        .on_click(cx.listener(|this, _, _, cx| this.install_update(cx))),
                                )
                                .child(button_quiet(theme, "prompt-notes", copy::WHATS_NEW).on_click(move |_, _, cx| crate::web::open(&release.url, cx))),
                        ),
                )
                .child(
                    icon_button(theme, "prompt-dismiss", Icon::Close)
                        .tooltip(tip(copy::DISMISS))
                        .on_click(cx.listener(|this, _, _, cx| this.dismiss_update(cx))),
                ),
        );
    }
    if let Some(toast) = toast {
        let (glyph, ink) = if toast.ok { (Icon::CheckCircle, theme.success) } else { (Icon::Warning, theme.danger) };
        stack = stack.child(
            card(theme)
                .id("toast")
                .child(icon(glyph, ICON_MD, ink))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.0))
                        .child(div().font_weight(FontWeight::MEDIUM).text_color(theme.text_primary).child(toast.text))
                        .children(toast.detail.map(|detail| div().text_xs().text_color(theme.text_muted).child(detail))),
                )
                .child(icon_button(theme, "toast-close", Icon::Close).tooltip(tip(copy::CLOSE)).on_click(cx.listener(|this, _, _, cx| this.close_toast(cx)))),
        );
    }
    Some(stack)
}

/// One card of the stack.
fn card(theme: &Theme) -> gpui::Div {
    div()
        .occlude()
        .flex()
        .items_start()
        .gap(px(12.0))
        .p(px(14.0))
        .rounded(px(12.0))
        .bg(theme.surface_card)
        .border_1()
        .border_color(theme.border_faint)
        .shadow(theme.shadow_dialog())
}
