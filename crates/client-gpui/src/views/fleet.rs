//! The settings dialog's Compute agents section: the Claude and git tokens (in, never out), the Linux machines to lend
//! with how many agents each takes, the limits per agent, and the recent runs with Stop.

use gpui::{Context, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px, svg};
use hestia_proto::{AgentRun, FleetKey, FleetResponse, GithubLink, ProviderSnapshot, RunStatus};

use crate::art::Logo;
use crate::assets::Icon;
use crate::copy;
use crate::fleet::{Limit, SANDBOX_ADAPTER};
use crate::input::TextInput;
use crate::theme::Theme;
use crate::views::connections::problem;
use crate::views::kit::{ICON_SM, brand_mark, button_primary, button_quiet, icon, mono, pill, skeleton_rows, switch, tip};
use crate::views::settings::{divider, row};
use crate::workspace::Workspace;

/// A stepper's value box.
const STEP_VALUE: f32 = 64.0;
/// A stepper button's side.
const STEP_BUTTON: f32 = 26.0;
/// The token field's width.
const KEY_FIELD: f32 = 260.0;
/// The runs listed.
const RUNS_SHOWN: usize = 8;

/// The section.
pub fn render(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let state = &workspace.fleet;
    let mut body = div().flex().flex_col().gap(px(20.0)).child(div().text_sm().text_color(theme.text_secondary).child(copy::FLEET_LEAD));
    body = body.children(state.problem.clone().map(|error| problem(theme, error)));
    let Some(loaded) = &state.loaded else {
        return if state.problem.is_none() { body.child(skeleton_rows(theme, "fleet-wait", 4, workspace.chrome.prefs.reduce_motion)) } else { body };
    };
    body.child(keys(workspace, loaded, theme, cx))
        .child(divider(theme))
        .child(machines(workspace, loaded, theme, cx))
        .child(divider(theme))
        .child(repositories(workspace, loaded, theme, cx))
        .child(divider(theme))
        .child(limits(loaded, theme, cx))
        .child(divider(theme))
        .child(runs(&loaded.runs, theme, cx))
}

/// The keys: the Claude token; GitHub sign-in when the daemon offers it; and a git token to paste, unless signed in.
fn keys(workspace: &Workspace, loaded: &FleetResponse, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let mut block = div().flex().flex_col().gap(px(14.0)).child(heading(theme, copy::FLEET_KEYS));
    let Some(inputs) = &workspace.fleet.inputs else { return block };
    block = block.child(key_row(theme, FleetKey::Claude, copy::FLEET_CLAUDE, copy::FLEET_CLAUDE_HINT, loaded.claude_key, inputs.claude.clone(), cx));
    let link = loaded.github.clone().unwrap_or_default();
    if link.available {
        block = block.child(github(theme, &link, cx));
    }
    if link.account.is_none() {
        let label = if link.available { copy::FLEET_GIT_INSTEAD } else { copy::FLEET_GIT };
        block = block.child(key_row(theme, FleetKey::Git, label, copy::FLEET_GIT_HINT, loaded.git_key, inputs.git.clone(), cx));
    }
    block
}

/// One token: whether it is set, a field to send a new one, and Remove.
fn key_row(
    theme: &Theme,
    key: FleetKey,
    label: &'static str,
    hint: &'static str,
    set: bool,
    input: Entity<TextInput>,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let name = match key {
        FleetKey::Claude => "claude",
        FleetKey::Git => "git",
    };
    let status = if set { pill(copy::FLEET_KEY_SET, theme.success, theme.success_bg) } else { pill(copy::FLEET_KEY_MISSING, theme.warning, theme.warning_bg) };
    let field = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(div().flex_1().min_w(px(KEY_FIELD)).child(input))
        .child(
            button_primary(theme, SharedString::from(format!("fleet-save-{name}")), copy::FLEET_SAVE_KEY)
                .on_click(cx.listener(move |this, _, _, cx| this.save_fleet_key(key, false, cx))),
        )
        .when(set, |field| {
            field.child(
                button_quiet(theme, SharedString::from(format!("fleet-forget-{name}")), copy::FLEET_FORGET_KEY)
                    .on_click(cx.listener(move |this, _, _, cx| this.save_fleet_key(key, true, cx))),
            )
        });
    div().flex().flex_col().gap(px(8.0)).child(row(theme, label, hint).child(status)).child(field)
}

/// GitHub sign-in: the account and its organisations once signed in; the code to enter while waiting; else the button.
fn github(theme: &Theme, link: &GithubLink, cx: &mut Context<Workspace>) -> impl IntoElement {
    let logo = svg().path(Logo::Github.path()).size(px(ICON_SM)).flex_none().text_color(theme.logo(Logo::Github));
    let head = row(theme, copy::FLEET_GITHUB, copy::FLEET_GITHUB_HINT);
    let block = div().flex().flex_col().gap(px(8.0));
    if let Some(account) = &link.account {
        let who = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(logo)
            .child(
                div()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_sm().text_color(theme.text_primary).child(copy::github_as(&account.login)))
                    .child(div().text_xs().text_color(theme.text_muted).child(copy::github_orgs(&account.orgs))),
            )
            .child(button_quiet(theme, "github-sign-out", copy::FLEET_GITHUB_SIGN_OUT).on_click(cx.listener(|this, _, _, cx| this.github_sign_out(cx))));
        return block
            .child(head.child(pill(copy::FLEET_GITHUB_SIGNED_IN, theme.success, theme.success_bg)))
            .child(who)
            .child(hint(theme, copy::FLEET_GITHUB_MORE));
    }
    if let Some(code) = &link.waiting {
        let (shown, uri) = (code.user_code.clone(), code.verification_uri.clone());
        let panel = div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .p(px(14.0))
            .rounded(px(10.0))
            .bg(theme.alpha_4)
            .child(div().text_sm().text_color(theme.text_secondary).child(copy::FLEET_GITHUB_CODE))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(mono(code.user_code.clone()).flex_1().text_xl().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary))
                    .child(
                        button_quiet(theme, "github-copy", copy::FLEET_GITHUB_COPY)
                            .on_click(cx.listener(move |this, _, _, cx| this.copy_text(shown.clone(), cx))),
                    )
                    .child(button_primary(theme, "github-open", copy::FLEET_GITHUB_OPEN).on_click(move |_, _, cx| crate::web::open(&uri, cx)))
                    .child(button_quiet(theme, "github-cancel", copy::FLEET_GITHUB_CANCEL).on_click(cx.listener(|this, _, _, cx| this.github_sign_out(cx)))),
            )
            .child(hint(theme, copy::FLEET_GITHUB_WAITING));
        return block.child(head).child(panel);
    }
    block
        .child(head.child(button_primary(theme, "github-sign-in", copy::FLEET_GITHUB_SIGN_IN).on_click(cx.listener(|this, _, _, cx| this.github_sign_in(cx)))))
        .children(link.problem.clone().map(|reason| div().text_xs().text_color(theme.danger).child(reason)))
}

/// Every Linux machine connection, each with its switch and, when lent, how many agents it takes.
fn machines(workspace: &Workspace, loaded: &FleetResponse, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    // The daemon says which connections can start sandboxes; one older than that list means Linux machines only.
    let can_lend = |provider: &ProviderSnapshot| match &loaded.lendable {
        Some(lendable) => lendable.contains(&provider.info.id),
        None => provider.info.adapter == SANDBOX_ADAPTER,
    };
    let candidates: Vec<&ProviderSnapshot> = workspace.snapshot.providers.iter().filter(|provider| can_lend(provider)).collect();
    let mut block = div().flex().flex_col().gap(px(10.0)).child(heading(theme, copy::FLEET_MACHINES)).child(hint(theme, copy::FLEET_MACHINES_HINT));
    if candidates.is_empty() {
        return block.child(hint(theme, copy::FLEET_NO_MACHINES));
    }
    for provider in candidates {
        let id = provider.info.id.clone();
        let lent = loaded.settings.workers.iter().find(|worker| worker.provider == id);
        let (toggle_id, down_id, up_id) = (id.clone(), id.clone(), id.clone());
        let line = div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(brand_mark(theme, provider.info.brand.as_deref(), Icon::Host, ICON_SM, theme.text_secondary))
            .child(div().flex_1().min_w_0().truncate().text_color(theme.text_primary).child(provider.info.label.clone()))
            .children(lent.map(|worker| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(stepper(
                        theme,
                        &format!("worker-{id}"),
                        worker.max.to_string(),
                        cx.listener(move |this, _, _, cx| this.bump_worker(&down_id, false, cx)),
                        cx.listener(move |this, _, _, cx| this.bump_worker(&up_id, true, cx)),
                    ))
                    .child(div().text_xs().text_color(theme.text_muted).child(copy::FLEET_AT_ONCE))
            }))
            .child(
                div()
                    .id(SharedString::from(format!("lend-{id}")))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_worker(&toggle_id, cx)))
                    .child(switch(lent.is_some(), theme)),
            );
        block = block.child(line);
    }
    block
}

/// The repositories agents may work in without asking, each with Remove, and a field to list another.
fn repositories(workspace: &Workspace, loaded: &FleetResponse, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let listed = loaded.settings.repos.clone().unwrap_or_default();
    let mut block = div().flex().flex_col().gap(px(10.0)).child(heading(theme, copy::FLEET_REPOS)).child(hint(theme, copy::FLEET_REPOS_HINT));
    if listed.is_empty() {
        block = block.child(hint(theme, copy::FLEET_NO_REPOS));
    }
    for repo in listed {
        let target = repo.clone();
        block = block.child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(icon(Icon::Branch, ICON_SM, theme.text_secondary))
                .child(mono(repo.clone()).flex_1().min_w_0().truncate().text_sm().text_color(theme.text_primary))
                .child(
                    button_quiet(theme, SharedString::from(format!("repo-remove-{repo}")), copy::FLEET_REPO_REMOVE)
                        .on_click(cx.listener(move |this, _, _, cx| this.unlist_repo(&target, cx))),
                ),
        );
    }
    block.children(workspace.fleet.inputs.as_ref().map(|inputs| {
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(div().flex_1().min_w(px(KEY_FIELD)).child(inputs.repo.clone()))
            .child(button_primary(theme, "repo-add", copy::FLEET_REPO_ADD).on_click(cx.listener(|this, _, _, cx| this.list_repo(cx))))
    }))
}

/// The total cap and the room each agent needs.
fn limits(loaded: &FleetResponse, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let settings = &loaded.settings;
    let limit = |label: &'static str, hint: &'static str, which: Limit, value: String, cx: &mut Context<Workspace>| {
        row(theme, label, hint).child(stepper(
            theme,
            label,
            value,
            cx.listener(move |this, _, _, cx| this.bump_limit(which, false, cx)),
            cx.listener(move |this, _, _, cx| this.bump_limit(which, true, cx)),
        ))
    };
    div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(heading(theme, copy::FLEET_LIMITS))
        .child(limit(copy::FLEET_TOTAL, copy::FLEET_TOTAL_HINT, Limit::Total, settings.max_total.to_string(), cx))
        .child(limit(copy::FLEET_CPUS, copy::FLEET_EACH_HINT, Limit::Cpus, format!("{}", settings.cpus), cx))
        .child(limit(copy::FLEET_MEMORY, copy::FLEET_EACH_HINT, Limit::Memory, copy::memory_mib(settings.memory_mib), cx))
        .child(limit(copy::FLEET_MINUTES, "", Limit::Minutes, copy::minutes(settings.max_minutes), cx))
}

/// The latest runs, each with its status, where it ran and, while live, Stop.
fn runs(runs: &[AgentRun], theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let mut block = div().flex().flex_col().gap(px(10.0)).child(heading(theme, copy::FLEET_RUNS));
    if runs.is_empty() {
        return block.child(hint(theme, copy::FLEET_NO_RUNS));
    }
    for run in runs.iter().take(RUNS_SHOWN) {
        let (ink, wash) = match run.status {
            RunStatus::Finished => (theme.success, theme.success_bg),
            RunStatus::Failed => (theme.danger, theme.danger_bg),
            RunStatus::Preparing | RunStatus::Running => (theme.warning, theme.warning_bg),
            RunStatus::Cancelled => (theme.text_muted, theme.alpha_6),
        };
        let live = matches!(run.status, RunStatus::Preparing | RunStatus::Running);
        let id = run.id;
        let words = run.report.clone().unwrap_or_default();
        block = block.child(
            div()
                .id(SharedString::from(format!("run-{id}")))
                .flex()
                .items_center()
                .gap(px(10.0))
                .when(!words.is_empty(), |line| line.tooltip(tip(words)))
                .child(pill(copy::run_status(run.status), ink, wash))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().text_color(theme.text_primary).child(run.task.lines().next().unwrap_or_default().to_owned()))
                        .child(mono(copy::run_place(&run.provider, &run.branch)).text_xs().text_color(theme.text_muted)),
                )
                .when(live, |line| {
                    line.child(
                        button_quiet(theme, SharedString::from(format!("run-stop-{id}")), copy::FLEET_STOP)
                            .on_click(cx.listener(move |this, _, _, cx| this.cancel_run(id, cx))),
                    )
                }),
        );
    }
    block
}

/// A value between a minus and a plus button.
fn stepper(
    theme: &Theme,
    name: &str,
    value: String,
    down: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
    up: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let button = |id: String, glyph: &'static str, words: &'static str| {
        let hover = theme.alpha_6;
        div()
            .id(SharedString::from(id))
            .flex()
            .items_center()
            .justify_center()
            .size(px(STEP_BUTTON))
            .rounded(px(6.0))
            .cursor_pointer()
            .text_color(theme.text_secondary)
            .hover(move |style| style.bg(hover))
            .tooltip(tip(words))
            .child(glyph)
    };
    div()
        .flex()
        .items_center()
        .gap(px(2.0))
        .p(px(2.0))
        .rounded(px(8.0))
        .bg(theme.alpha_4)
        .child(button(format!("{name}-down"), "\u{2212}", copy::STEP_DOWN).on_click(down))
        .child(mono(value).w(px(STEP_VALUE)).text_center().text_sm().text_color(theme.text_primary))
        .child(button(format!("{name}-up"), "+", copy::STEP_UP).on_click(up))
}

fn heading(theme: &Theme, words: &'static str) -> impl IntoElement {
    div().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary).child(words)
}

fn hint(theme: &Theme, words: &'static str) -> impl IntoElement {
    div().text_xs().text_color(theme.text_muted).child(words)
}
