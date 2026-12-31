//! Compute agents in the window: the settings section lends machines to Claude agents, sets the limits, takes the
//! Claude and git tokens (sent once, then the field is emptied; the window never keeps one) and lists the runs, with
//! Stop. The agents themselves are started by the owner's Claude over MCP, not here.

use gpui::{AppContext, Context, Entity};
use hestia_proto::{FleetKey, FleetKeyRequest, FleetResponse, FleetSettings, Worker};

use crate::copy;
use crate::input::TextInput;
use crate::updater::Toast;
use crate::workspace::Workspace;

/// The adapter whose connections can start sandboxes, for a daemon too old to list them itself.
pub const SANDBOX_ADAPTER: &str = "host";
/// How many agents a machine takes when first lent.
const FIRST_MAX: u32 = 2;
/// Steps for the limits' minus and plus buttons.
const MEMORY_STEP: u32 = 1024;
const MINUTES_STEP: u32 = 15;
const CPU_STEP: f32 = 1.0;

/// A limit the section's steppers change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    /// Agents at once, across every machine.
    Total,
    /// Cores each.
    Cpus,
    /// Memory each.
    Memory,
    /// Minutes each.
    Minutes,
}

/// Compute agent state for this session.
#[derive(Default)]
pub struct Fleet {
    /// The daemon's answer, once loaded.
    pub loaded: Option<FleetResponse>,
    /// Why the last load or change failed.
    pub problem: Option<String>,
    /// The token fields, made when the section first opens.
    pub inputs: Option<KeyInputs>,
    /// True while the window watches a sign-in.
    pub watching: bool,
}

/// The token fields.
pub struct KeyInputs {
    /// From `claude setup-token`.
    pub claude: Entity<TextInput>,
    /// A token that may clone and push.
    pub git: Entity<TextInput>,
    /// A repository to list.
    pub repo: Entity<TextInput>,
}

impl Workspace {
    /// Loads the limits, keys and runs, making the token fields the first time.
    pub fn load_fleet(&mut self, cx: &mut Context<Self>) {
        if self.fleet.inputs.is_none() {
            self.fleet.inputs = Some(KeyInputs {
                claude: cx.new(|cx| TextInput::new(copy::FLEET_CLAUDE_PLACEHOLDER, true, cx)),
                git: cx.new(|cx| TextInput::new(copy::FLEET_GIT_PLACEHOLDER, true, cx)),
                repo: cx.new(|cx| TextInput::new(copy::SESSION_REPO_PLACEHOLDER, false, cx)),
            });
        }
        let Some(api) = self.api.clone() else { return };
        cx.spawn(async move |this, cx| {
            let fetched = cx.background_executor().spawn(async move { api.fleet() }).await;
            let _ = this.update(cx, |this, cx| {
                match fetched {
                    Ok(loaded) => {
                        let waiting = loaded.github.as_ref().is_some_and(|link| link.waiting.is_some());
                        this.fleet.loaded = Some(loaded);
                        this.fleet.problem = None;
                        if waiting {
                            this.follow_github(cx);
                        }
                    }
                    Err(error) => this.fleet.problem = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Sends the typed key to the daemon, then empties the field. An empty field forgets the kept key.
    pub fn save_fleet_key(&mut self, key: FleetKey, forget: bool, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        let Some(inputs) = &self.fleet.inputs else { return };
        let input = match key {
            FleetKey::Claude => inputs.claude.clone(),
            FleetKey::Git => inputs.git.clone(),
        };
        let value = if forget { String::new() } else { input.read(cx).text().trim().to_owned() };
        if value.is_empty() && !forget {
            return;
        }
        input.update(cx, TextInput::clear);
        let request = FleetKeyRequest { key, value };
        cx.spawn(async move |this, cx| {
            let sent = cx.background_executor().spawn(async move { api.set_fleet_key(&request) }).await;
            let _ = this.update(cx, |this, cx| {
                match sent {
                    Ok(()) => this.toast(Toast { text: copy::FLEET_KEY_SAVED.to_owned(), detail: None, ok: true }, cx),
                    Err(error) => this.fleet.problem = Some(error.to_string()),
                }
                this.load_fleet(cx);
            });
        })
        .detach();
    }

    /// Lends a machine to agents, or takes it back.
    pub fn toggle_worker(&mut self, provider: &str, cx: &mut Context<Self>) {
        self.change_fleet(cx, |settings| {
            if settings.workers.iter().any(|worker| worker.provider == provider) {
                settings.workers.retain(|worker| worker.provider != provider);
            } else {
                settings.workers.push(Worker { provider: provider.to_owned(), max: FIRST_MAX });
            }
        });
    }

    /// Lists the typed repository, so agents may work in it without asking, and empties the field.
    pub fn list_repo(&mut self, cx: &mut Context<Self>) {
        let Some(field) = self.fleet.inputs.as_ref().map(|inputs| inputs.repo.clone()) else { return };
        let typed = field.read(cx).text().trim().to_owned();
        if typed.is_empty() {
            return;
        }
        field.update(cx, TextInput::clear);
        self.change_fleet(cx, |settings| settings.repos.get_or_insert_default().push(typed));
    }

    /// Takes a repository off the list: an agent asks before it works there.
    pub fn unlist_repo(&mut self, repo: &str, cx: &mut Context<Self>) {
        self.change_fleet(cx, |settings| settings.repos.get_or_insert_default().retain(|kept| kept != repo));
    }

    /// Changes how many agents a lent machine takes, never below one.
    pub fn bump_worker(&mut self, provider: &str, up: bool, cx: &mut Context<Self>) {
        self.change_fleet(cx, |settings| {
            if let Some(worker) = settings.workers.iter_mut().find(|worker| worker.provider == provider) {
                worker.max = if up { worker.max + 1 } else { worker.max.saturating_sub(1).max(1) };
            }
        });
    }

    /// Steps a limit up or down; the daemon refuses one out of bounds and says why.
    pub fn bump_limit(&mut self, limit: Limit, up: bool, cx: &mut Context<Self>) {
        self.change_fleet(cx, |settings| match limit {
            Limit::Total => settings.max_total = if up { settings.max_total + 1 } else { settings.max_total.saturating_sub(1) },
            Limit::Cpus => settings.cpus = if up { settings.cpus + CPU_STEP } else { settings.cpus - CPU_STEP },
            Limit::Memory => settings.memory_mib = if up { settings.memory_mib + MEMORY_STEP } else { settings.memory_mib.saturating_sub(MEMORY_STEP) },
            Limit::Minutes => settings.max_minutes = if up { settings.max_minutes + MINUTES_STEP } else { settings.max_minutes.saturating_sub(MINUTES_STEP) },
        });
    }

    /// Stops a run.
    pub fn cancel_run(&mut self, id: i64, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        cx.spawn(async move |this, cx| {
            let stopped = cx.background_executor().spawn(async move { api.cancel_run(id) }).await;
            let _ = this.update(cx, |this, cx| {
                if let Err(error) = stopped {
                    this.fleet.problem = Some(error.to_string());
                }
                this.load_fleet(cx);
            });
        })
        .detach();
    }

    /// Applies `change` to the loaded limits and sends them; the answer, or the refusal, shows when it comes.
    fn change_fleet(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut FleetSettings)) {
        let Some(api) = self.api.clone() else { return };
        let Some(loaded) = &mut self.fleet.loaded else { return };
        let mut settings = loaded.settings.clone();
        change(&mut settings);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let kept = cx.background_executor().spawn(async move { api.set_fleet(&settings) }).await;
            let _ = this.update(cx, |this, cx| {
                match kept {
                    Ok(settings) => {
                        if let Some(loaded) = &mut this.fleet.loaded {
                            loaded.settings = settings;
                        }
                        this.fleet.problem = None;
                    }
                    Err(error) => this.fleet.problem = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
