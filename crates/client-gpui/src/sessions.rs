//! Sessions: Hestia's own cloud sessions, on the owner's machines. The page starts one (a repository, a branch, a first
//! message, a machine or the idlest), lists them with where each stands, and opens a running one in a terminal tab,
//! where the owner watches Claude and talks to it. Leaving the tab leaves the session running in its sandbox.

use std::time::Duration;

use gpui::{AppContext, Context, Entity, Window};
use hestia_proto::{AgentRun, EnvironmentRequest, LoginKind, RunStatus, SessionRequest, ShellInfo};

use crate::copy;
use crate::input::TextInput;
use crate::workspace::{Selection, Workspace};

/// How often the page asks where sessions stand while it is open.
const POLL: Duration = Duration::from_secs(4);
/// The brand a session's tab shows.
const CLAUDE_BRAND: &str = "claude";
/// The user a session's tab names.
const SESSION_USER: &str = "claude";

/// The page's state.
#[derive(Default)]
pub struct Sessions {
    /// The new session's fields, made when the page first opens.
    pub form: Option<SessionForm>,
    /// The machine asked for, or none for the idlest.
    pub machine: Option<String>,
    /// True while a start is on its way.
    pub starting: bool,
    /// Why the last start failed.
    pub problem: Option<String>,
    /// A session just started, to open as soon as it runs.
    pub opening: Option<i64>,
    /// The environment fields.
    pub environment: Option<EnvironmentForm>,
    /// Why the last environment change failed.
    pub environment_problem: Option<String>,
    watching: bool,
}

/// The environment fields: a repository, its setup command, and its variables (masked, sent once).
pub struct EnvironmentForm {
    /// The repository's https address.
    pub repo: Entity<TextInput>,
    /// The setup command.
    pub setup: Entity<TextInput>,
    /// `KEY=VALUE` pairs.
    pub vars: Entity<TextInput>,
    /// Whether its sandboxes get the graphics tools.
    pub graphics: bool,
}

/// The new session's fields.
pub struct SessionForm {
    /// The repository's https address.
    pub repo: Entity<TextInput>,
    /// The branch to start from.
    pub base: Entity<TextInput>,
    /// The first message to Claude.
    pub task: Entity<TextInput>,
}

impl Workspace {
    /// Shows the Sessions page, and keeps it current while it is shown.
    pub fn select_sessions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.selection = Selection::Sessions;
        self.notice = None;
        if self.sessions.form.is_none() {
            self.sessions.form = Some(SessionForm {
                repo: cx.new(|cx| TextInput::new(copy::SESSION_REPO_PLACEHOLDER, false, cx)),
                base: cx.new(|cx| TextInput::new(copy::SESSION_BASE_PLACEHOLDER, false, cx)),
                task: cx.new(|cx| TextInput::new(copy::SESSION_TASK_PLACEHOLDER, false, cx)),
            });
            self.sessions.environment = Some(EnvironmentForm {
                repo: cx.new(|cx| TextInput::new(copy::ENVIRONMENT_REPO_PLACEHOLDER, false, cx)),
                setup: cx.new(|cx| TextInput::new(copy::ENVIRONMENT_SETUP_PLACEHOLDER, false, cx)),
                vars: cx.new(|cx| TextInput::new(copy::ENVIRONMENT_VARS_PLACEHOLDER, true, cx)),
                graphics: false,
            });
        }
        self.load_fleet(cx);
        self.watch_sessions(window, cx);
        cx.notify();
    }

    /// Picks the machine for the next session; none for the idlest.
    pub fn choose_session_machine(&mut self, machine: Option<String>, cx: &mut Context<Self>) {
        self.sessions.machine = machine;
        cx.notify();
    }

    /// Starts a session from the fields; it opens in a tab once its sandbox runs.
    pub fn start_session(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        let Some(form) = &self.sessions.form else { return };
        let repo = form.repo.read(cx).text().trim().to_owned();
        if repo.is_empty() {
            self.sessions.problem = Some(copy::SESSION_REPO_NEEDED.to_owned());
            cx.notify();
            return;
        }
        let base = Some(form.base.read(cx).text().trim().to_owned()).filter(|base| !base.is_empty());
        let request = SessionRequest { repo, base, machine: self.sessions.machine.clone(), task: form.task.read(cx).text().trim().to_owned() };
        let task = form.task.clone();
        self.sessions.starting = true;
        self.sessions.problem = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let started = cx.background_executor().spawn(async move { api.start_session(&request) }).await;
            let _ = this.update(cx, |this, cx| {
                this.sessions.starting = false;
                match started {
                    Ok(run) => {
                        this.sessions.opening = Some(run.id);
                        task.update(cx, TextInput::clear);
                    }
                    Err(error) => this.sessions.problem = Some(error.to_string()),
                }
                this.load_fleet(cx);
            });
        })
        .detach();
    }

    /// Opens running session `run` in a terminal tab, or shows the tab already open on it.
    pub fn attach_session(&mut self, run: &AgentRun, window: &mut Window, cx: &mut Context<Self>) {
        let label = copy::session_label(&run.task, &run.repo);
        let shell = ShellInfo {
            id: format!("session:{}", run.id),
            label,
            host: run.provider.clone(),
            port: 0,
            user: SESSION_USER.to_owned(),
            login: LoginKind::Key,
            fingerprint: String::new(),
            resource: None,
            public_key: None,
            created_at: 0,
            icon: Some(CLAUDE_BRAND.to_owned()),
            through: None,
        };
        self.open_run_terminal(shell, run.id, window, cx);
    }

    /// Asks where sessions stand every [`POLL`] while the page is shown, and opens a just-started session once it runs.
    fn watch_sessions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sessions.watching {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        self.sessions.watching = true;
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                let asker = api.clone();
                let fetched = cx.background_executor().spawn(async move { asker.fleet() }).await;
                let more = this.update_in(cx, |this, window, cx| {
                    if this.selection != Selection::Sessions && this.sessions.opening.is_none() {
                        this.sessions.watching = false;
                        return false;
                    }
                    if let Ok(loaded) = fetched {
                        let ready =
                            this.sessions.opening.and_then(|id| loaded.runs.iter().find(|run| run.id == id && run.status != RunStatus::Preparing).cloned());
                        this.fleet.loaded = Some(loaded);
                        if let Some(run) = ready {
                            this.sessions.opening = None;
                            if run.status == RunStatus::Running {
                                this.attach_session(&run, window, cx);
                            }
                        }
                        cx.notify();
                    }
                    true
                });
                if !more.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }

    /// Keeps the environment in the fields. Empty variables keep the ones already kept; the field empties once sent.
    pub fn save_environment(&mut self, cx: &mut Context<Self>) {
        let Some(form) = &self.sessions.environment else { return };
        let repo = form.repo.read(cx).text().trim().to_owned();
        if repo.is_empty() {
            self.sessions.environment_problem = Some(copy::SESSION_REPO_NEEDED.to_owned());
            cx.notify();
            return;
        }
        let vars = form.vars.read(cx).text().trim().to_owned();
        let request = EnvironmentRequest {
            repo,
            setup: form.setup.read(cx).text().trim().to_owned(),
            env: Some(vars).filter(|vars| !vars.is_empty()),
            remove: false,
            graphics: Some(form.graphics),
        };
        let fields = [form.repo.clone(), form.setup.clone(), form.vars.clone()];
        self.send_environment(request, Some(fields), cx);
    }

    /// Turns the graphics tools on or off for the environment in the fields.
    pub fn toggle_environment_graphics(&mut self, cx: &mut Context<Self>) {
        if let Some(form) = &mut self.sessions.environment {
            form.graphics = !form.graphics;
            cx.notify();
        }
    }

    /// Removes `repo`'s environment.
    pub fn remove_environment(&mut self, repo: String, cx: &mut Context<Self>) {
        self.send_environment(EnvironmentRequest { repo, remove: true, ..EnvironmentRequest::default() }, None, cx);
    }

    fn send_environment(&mut self, request: EnvironmentRequest, fields: Option<[Entity<TextInput>; 3]>, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        cx.spawn(async move |this, cx| {
            let answered = cx.background_executor().spawn(async move { api.set_environment(&request) }).await;
            let _ = this.update(cx, |this, cx| {
                match answered {
                    Ok(environments) => {
                        this.sessions.environment_problem = None;
                        if let Some(loaded) = &mut this.fleet.loaded {
                            loaded.environments = environments;
                        }
                        if let (Some(_), Some(form)) = (&fields, &mut this.sessions.environment) {
                            form.graphics = false;
                        }
                        for field in fields.into_iter().flatten() {
                            field.update(cx, TextInput::clear);
                        }
                    }
                    Err(error) => this.sessions.environment_problem = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// How many sessions are running now.
    #[must_use]
    pub fn sessions_running(&self) -> usize {
        self.fleet.loaded.as_ref().map_or(0, |loaded| loaded.runs.iter().filter(|run| run.interactive && run.status == RunStatus::Running).count())
    }
}
