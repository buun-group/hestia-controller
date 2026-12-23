//! The import card on the connections page: choose a manifest, read the daemon's plan step by step, apply it. Steps
//! that change what runs are counted under the plan, and Apply takes a second press to confirm them.

use gpui::{Context, Div, FontWeight, ParentElement, Styled, div, prelude::*, px};
use hestia_proto::{ImportReport, ImportStep, StepOutcome};

use crate::assets::Icon;
use crate::copy;
use crate::import::{Import, Stage};
use crate::theme::Theme;
use crate::views::connections::field;
use crate::views::effects;
use crate::views::kit::{ICON_SM, button_danger, button_primary, button_quiet, card, card_title, icon, mono, pill};
use crate::workspace::Workspace;

/// The card.
pub fn render(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> Div {
    let mut body = card(theme).child(card_title(theme, Icon::Import, copy::IMPORT_TITLE));
    let Some(import) = &workspace.import else {
        let path = workspace.connections.manifest_path.clone();
        return body.child(div().text_sm().text_color(theme.text_muted).child(copy::IMPORT_LEAD)).child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    button_quiet(theme, "import-choose", copy::IMPORT_CHOOSE)
                        .child(icon(Icon::Import, ICON_SM, theme.text_secondary))
                        .on_click(cx.listener(|this, _, _, cx| this.choose_manifest(cx))),
                )
                .children(path.map(|field| div().flex_1().min_w_0().child(field)))
                .child(button_quiet(theme, "import-check", copy::IMPORT_CHECK).on_click(cx.listener(|this, _, _, cx| this.import_typed_path(cx)))),
        );
    };
    body = body.child(
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(icon(Icon::Import, ICON_SM, theme.text_secondary))
            .child(mono(import.file.clone()).text_sm().text_color(theme.text_primary)),
    );
    body = match &import.stage {
        Stage::Planning => body.child(div().text_sm().text_color(theme.text_muted).child(copy::IMPORT_PLANNING)),
        Stage::Applying(_) => body.child(div().text_sm().text_color(theme.text_muted).child(copy::IMPORT_APPLYING)),
        Stage::Planned(plan) => planned(theme, import, plan, body, cx),
        Stage::Applied(report) => body
            .children(report.steps.iter().map(|step| row(theme, step)))
            .child(div().flex().child(button_quiet(theme, "import-close", copy::DONE).on_click(cx.listener(|this, _, _, cx| this.close_import(cx))))),
    };
    body.children(import.error.clone().map(|error| div().text_sm().text_color(theme.danger).child(error)))
}

fn planned(theme: &Theme, import: &Import, plan: &ImportReport, body: Div, cx: &mut Context<Workspace>) -> Div {
    let changes = plan.steps.iter().filter(|step| step.destructive && step.outcome != StepOutcome::Failed).count();
    let note = if plan.failed() {
        Some(div().text_sm().text_color(theme.danger).child(copy::IMPORT_FIX))
    } else if changes > 0 {
        Some(div().text_sm().text_color(theme.warning).child(copy::import_confirm(changes)))
    } else {
        None
    };
    let apply = if plan.failed() || plan.steps.is_empty() {
        None
    } else if import.arming {
        Some(button_danger(theme, "import-apply", copy::IMPORT_APPLY_CONFIRM).on_click(cx.listener(|this, _, _, cx| this.apply_manifest(cx))))
    } else {
        Some(button_primary(theme, "import-apply", copy::IMPORT_APPLY).on_click(cx.listener(|this, _, _, cx| this.apply_manifest(cx))))
    };
    let code = import.code.clone().map(|code| field(theme, copy::ENTER_CODE, code));
    body.children(plan.steps.iter().map(|step| row(theme, step))).children(note).children(code).child(
        div()
            .flex()
            .gap(px(8.0))
            .children(apply)
            .child(button_quiet(theme, "import-close", copy::CANCEL).on_click(cx.listener(|this, _, _, cx| this.close_import(cx)))),
    )
}

/// One step: what it does, what it is about, what came of it and why.
fn row(theme: &Theme, step: &ImportStep) -> Div {
    let (ink, wash) = match step.outcome {
        StepOutcome::Done => (theme.success, theme.success_bg),
        StepOutcome::Failed => (theme.danger, theme.danger_bg),
        StepOutcome::NeedsConfirmation | StepOutcome::AwaitingApproval => (theme.warning, theme.warning_bg),
        StepOutcome::Planned | StepOutcome::Skipped => (theme.text_secondary, theme.alpha_6),
    };
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .pt(px(10.0))
        .border_t_1()
        .border_color(theme.border_faint)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(div().w(px(56.0)).flex_none().text_xs().font_weight(FontWeight::MEDIUM).text_color(theme.text_muted).child(copy::step_kind(step.kind)))
                .child(div().flex_1().min_w_0().truncate().text_color(theme.text_primary).child(step.target.clone()))
                .child(pill(copy::step_outcome(step.outcome), ink, wash)),
        )
        .child(div().pl(px(66.0)).text_xs().text_color(theme.text_muted).child(step.message.clone()))
        .when(!step.effects.is_empty(), |body| body.child(div().pl(px(66.0)).child(effects::lines(theme, &step.effects))))
}
