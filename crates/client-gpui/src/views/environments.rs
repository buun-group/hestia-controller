//! The environments card on the Sessions page: each repository's setup command and variable names, with Remove, and
//! the fields to keep one, with the switch that gives its sandboxes the graphics tools. Variable values go to the daemon once and never come back.

use gpui::{Context, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};
use hestia_proto::FleetEnvironment;

use crate::assets::Icon;
use crate::copy;
use crate::theme::Theme;
use crate::views::connections::{field, problem};
use crate::views::kit::{ICON_SM, button_quiet, card, card_title, empty_state, icon, mono, switch, tile, with_icon};
use crate::workspace::Workspace;

/// The setup field's share of a row, against the variables field.
const SETUP_FIELD: f32 = 280.0;

/// The card.
pub fn render(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let kept = workspace.fleet.loaded.as_ref().map(|loaded| loaded.environments.as_slice()).unwrap_or_default();
    let mut panel = card(theme)
        .gap(px(10.0))
        .child(card_title(theme, Icon::Workload, copy::ENVIRONMENTS))
        .child(div().text_xs().text_color(theme.text_muted).child(copy::ENVIRONMENTS_HINT));
    if kept.is_empty() {
        panel = panel.child(empty_state(theme, Icon::Workload, copy::ENVIRONMENTS_NONE));
    }
    for environment in kept {
        panel = panel.child(row(theme, environment, cx));
    }
    if let Some(form) = &workspace.sessions.environment {
        panel = panel
            .child(field(theme, copy::SESSION_REPO, form.repo.clone()))
            .child(div().flex().gap(px(12.0)).child(div().w(px(SETUP_FIELD)).child(form.setup.clone())).child(div().flex_1().child(form.vars.clone())))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .id("environment-graphics")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_environment_graphics(cx)))
                            .child(switch(form.graphics, theme)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(div().text_sm().text_color(theme.text_primary).child(copy::ENVIRONMENT_GRAPHICS))
                            .child(div().text_xs().text_color(theme.text_muted).child(copy::ENVIRONMENT_GRAPHICS_HINT)),
                    ),
            )
            .child(
                div().flex().child(
                    with_icon(button_quiet(theme, "environment-save", copy::ENVIRONMENT_SAVE), Icon::Add, theme.text_secondary)
                        .on_click(cx.listener(|this, _, _, cx| this.save_environment(cx))),
                ),
            );
    }
    panel.children(workspace.sessions.environment_problem.clone().map(|error| problem(theme, error)))
}

/// One kept environment.
fn row(theme: &Theme, environment: &FleetEnvironment, cx: &mut Context<Workspace>) -> impl IntoElement {
    let repo = environment.repo.clone();
    div()
        .flex()
        .items_center()
        .gap(px(12.0))
        .py(px(8.0))
        .border_t_1()
        .border_color(theme.border_faint)
        .child(tile(theme, Icon::Code, theme.text_secondary))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(2.0))
                .child(mono(environment.repo.clone()).text_sm().truncate().text_color(theme.text_primary))
                .child(div().flex().items_center().gap(px(4.0)).child(icon(Icon::Key, ICON_SM - 3.0, theme.text_muted)).child(
                    div().text_xs().truncate().text_color(theme.text_muted).child(copy::environment_line(
                        &environment.setup,
                        &environment.env_keys,
                        environment.graphics,
                    )),
                )),
        )
        .child(
            button_quiet(theme, SharedString::from(format!("environment-remove-{repo}")), copy::ENVIRONMENT_REMOVE)
                .on_click(cx.listener(move |this, _, _, cx| this.remove_environment(repo.clone(), cx))),
        )
}
