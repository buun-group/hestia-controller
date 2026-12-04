//! The Sessions page: start an interactive Claude session on a lent machine, and the sessions and lone agents with
//! where each stands. A running session opens in a terminal tab; Stop ends any live one.

use gpui::{Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};
use hestia_proto::{AgentRun, RunStatus};

use crate::assets::Icon;
use crate::chrome::Section;
use crate::copy;
use crate::theme::Theme;
use crate::views::connections::{field, problem};
use crate::views::kit::{ICON_SM, button_primary, button_primary_busy, button_quiet, card, card_title, empty_state, icon, mono, pill, tile, with_icon};
use crate::workspace::Workspace;

/// The runs listed in each card.
const SHOWN: usize = 12;

/// The page.
pub fn render(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let header = div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(div().text_2xl().font_weight(FontWeight::SEMIBOLD).text_color(theme.text_primary).child(copy::SESSIONS))
        .child(div().text_color(theme.text_muted).child(copy::SESSIONS_LEAD));
    let runs = workspace.fleet.loaded.as_ref().map(|loaded| loaded.runs.as_slice()).unwrap_or_default();
    let sessions: Vec<&AgentRun> = runs.iter().filter(|run| run.interactive).take(SHOWN).collect();
    let agents: Vec<&AgentRun> = runs.iter().filter(|run| !run.interactive).take(SHOWN).collect();
    let mut page = div().flex().flex_col().gap(px(20.0)).child(header).child(new_session(workspace, theme, cx));
    let mut list = card(theme).gap(px(4.0)).child(card_title(theme, Icon::Terminal, copy::SESSION_LIST));
    if sessions.is_empty() {
        list = list.child(empty_state(theme, Icon::Terminal, copy::SESSION_NONE));
    }
    for run in sessions {
        list = list.child(run_row(theme, run, cx));
    }
    page = page.child(list);
    if !agents.is_empty() {
        let mut alone = card(theme)
            .gap(px(4.0))
            .child(card_title(theme, Icon::Agent, copy::SESSION_AGENTS))
            .child(div().text_xs().text_color(theme.text_muted).child(copy::SESSION_AGENTS_HINT));
        for run in agents {
            alone = alone.child(run_row(theme, run, cx));
        }
        page = page.child(alone);
    }
    page.child(super::environments::render(workspace, theme, cx))
}

/// The new session card: the fields, the machine, Start; or how to set up when nothing is ready.
fn new_session(workspace: &Workspace, theme: &Theme, cx: &mut Context<Workspace>) -> impl IntoElement {
    let mut panel = card(theme).gap(px(14.0)).child(card_title(theme, Icon::Start, copy::SESSION_NEW));
    let loaded = workspace.fleet.loaded.as_ref();
    let ready = loaded.is_some_and(|loaded| loaded.claude_key && loaded.git_key && !loaded.settings.workers.is_empty());
    if !ready {
        return panel.child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(tile(theme, Icon::Key, theme.text_muted))
                .child(div().flex_1().text_sm().text_color(theme.text_secondary).child(copy::SESSION_SET_UP))
                .child(
                    button_quiet(theme, "sessions-settings", copy::SESSION_OPEN_SETTINGS)
                        .on_click(cx.listener(|this, _, _, cx| this.open_settings(Section::Agents, cx))),
                ),
        );
    }
    let Some(form) = &workspace.sessions.form else { return panel };
    panel = panel.child(field(theme, copy::SESSION_REPO, form.repo.clone())).child(
        div().flex().gap(px(12.0)).child(div().w(px(220.0)).child(field(theme, copy::SESSION_BASE, form.base.clone()))).child(div().flex_1().child(field(
            theme,
            copy::SESSION_TASK,
            form.task.clone(),
        ))),
    );
    let mut machines = div().flex().flex_wrap().gap(px(6.0)).child(chip(
        theme,
        "machine-idlest",
        copy::SESSION_IDLEST.to_owned(),
        workspace.sessions.machine.is_none(),
        None,
        cx,
    ));
    for worker in loaded.map(|loaded| loaded.settings.workers.as_slice()).unwrap_or_default() {
        let label = workspace
            .snapshot
            .providers
            .iter()
            .find(|provider| provider.info.id == worker.provider)
            .map_or_else(|| worker.provider.clone(), |provider| provider.info.label.clone());
        let chosen = workspace.sessions.machine.as_deref() == Some(worker.provider.as_str());
        machines = machines.child(chip(theme, &format!("machine-{}", worker.provider), label, chosen, Some(worker.provider.clone()), cx));
    }
    let starting = workspace.sessions.starting;
    panel
        .child(field(theme, copy::SESSION_MACHINE, machines))
        .child(div().flex().items_center().gap(px(12.0)).child(if starting {
            button_primary_busy(theme, "session-start", copy::SESSION_STARTING)
        } else {
            with_icon(button_primary(theme, "session-start", copy::SESSION_START), Icon::Start, theme.action_primary_text)
                .on_click(cx.listener(|this, _, _, cx| this.start_session(cx)))
        }))
        .children(workspace.sessions.problem.clone().map(|error| problem(theme, error)))
}

/// One choice of machine.
fn chip(theme: &Theme, id: &str, label: String, chosen: bool, machine: Option<String>, cx: &mut Context<Workspace>) -> impl IntoElement {
    let hover = theme.alpha_6;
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
        .hover(move |style| style.bg(hover))
        .when(chosen, |chip| chip.bg(theme.alpha_4))
        .on_click(cx.listener(move |this, _, _, cx| this.choose_session_machine(machine.clone(), cx)))
        .child(icon(if chosen { Icon::Check } else { Icon::Desktop }, ICON_SM - 2.0, if chosen { theme.text_primary } else { theme.text_muted }))
        .child(label)
}

/// One run: where it stands, what it is, where it runs, and Open or Stop.
fn run_row(theme: &Theme, run: &AgentRun, cx: &mut Context<Workspace>) -> impl IntoElement {
    let (ink, wash) = match run.status {
        RunStatus::Finished => (theme.success, theme.success_bg),
        RunStatus::Failed => (theme.danger, theme.danger_bg),
        RunStatus::Preparing | RunStatus::Running => (theme.warning, theme.warning_bg),
        RunStatus::Cancelled => (theme.text_muted, theme.alpha_6),
    };
    let live = matches!(run.status, RunStatus::Preparing | RunStatus::Running);
    let openable = run.interactive && run.status == RunStatus::Running;
    let (id, opened) = (run.id, run.clone());
    let report = run.report.clone().filter(|report| !report.is_empty() && !live);
    let glyph = if run.interactive { Icon::Terminal } else { Icon::Agent };
    div()
        .flex()
        .items_center()
        .gap(px(12.0))
        .py(px(8.0))
        .border_t_1()
        .border_color(theme.border_faint)
        .child(tile(theme, glyph, ink))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(2.0))
                .child(div().truncate().text_color(theme.text_primary).child(copy::session_label(&run.task, &run.repo)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(icon(Icon::Branch, ICON_SM - 3.0, theme.text_muted))
                        .child(mono(copy::run_place(&run.provider, &run.branch)).text_xs().truncate().text_color(theme.text_muted)),
                )
                .children(report.map(|report| div().text_xs().truncate().text_color(theme.text_secondary).child(report))),
        )
        .child(pill(copy::run_status(run.status), ink, wash))
        .when(openable, |row| {
            row.child(
                with_icon(
                    button_primary(theme, SharedString::from(format!("session-open-{id}")), copy::SESSION_OPEN),
                    Icon::Terminal,
                    theme.action_primary_text,
                )
                .on_click(cx.listener(move |this, _, window, cx| this.attach_session(&opened, window, cx))),
            )
        })
        .when(live, |row| {
            row.child(
                with_icon(button_quiet(theme, SharedString::from(format!("session-stop-{id}")), copy::SESSION_STOP), Icon::Stop, theme.text_secondary)
                    .on_click(cx.listener(move |this, _, _, cx| this.cancel_run(id, cx))),
            )
        })
}
