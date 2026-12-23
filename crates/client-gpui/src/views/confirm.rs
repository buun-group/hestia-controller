//! The confirmation every destructive action passes through: what will happen, to what, and a recorded yes.

use gpui::{Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};

use crate::assets::Icon;
use crate::copy;
use crate::theme::Theme;
use crate::views::connections::{field, problem};
use crate::views::frame::Corners;
use crate::views::kit::{ICON_SM, button_danger, button_quiet, icon};
use crate::workspace::Workspace;

/// The dialog over the window, when an action waits for confirmation.
pub fn render(workspace: &Workspace, theme: &Theme, corners: Corners, cx: &mut Context<Workspace>) -> Option<impl IntoElement> {
    let (resource, spec) = workspace.confirming.as_ref()?;
    let name = workspace.find(resource).map_or_else(|| resource.to_string(), |(_, found)| found.name.clone());
    let title = copy::confirm_title(&spec.label, &name);

    Some(
        corners
            .round(div(), Corners::ALL)
            .id("confirm-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.surface_overlay)
            .on_click(cx.listener(|this, _, _, cx| this.cancel(cx)))
            .child(
                div()
                    .id("confirm-dialog")
                    .w(px(420.0))
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .p(px(20.0))
                    .rounded(px(12.0))
                    .bg(theme.surface_card)
                    .shadow(theme.shadow_dialog())
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary).child(title))
                    .child(div().text_color(theme.text_secondary).child(spec.description.clone()))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .text_sm()
                            .text_color(theme.text_muted)
                            .child(icon(Icon::Warning, ICON_SM, theme.warning))
                            .child(copy::CONFIRM_WARNING),
                    )
                    .children(workspace.confirm_code.clone().map(|code| field(theme, copy::ENTER_CODE, code)))
                    .children(workspace.confirm_problem.clone().map(|why| problem(theme, why)))
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(8.0))
                            .mt(px(8.0))
                            .child(button_quiet(theme, "confirm-cancel", copy::CANCEL).on_click(cx.listener(|this, _, _, cx| this.cancel(cx))))
                            .child(
                                button_danger(theme, "confirm-run", SharedString::from(spec.label.clone()))
                                    .on_click(cx.listener(|this, _, _, cx| this.confirm(cx))),
                            ),
                    ),
            ),
    )
}
