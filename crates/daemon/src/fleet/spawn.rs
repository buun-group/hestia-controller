//! Starting an agent run: check the ask, pick the machine, record the run and its audit line, then build the image (the
//! first time) and start the sandbox in the background, so the agent that asked has its run id at once. Over the
//! owner's cap, an agent's ask becomes an approval instead. Stopping a run is here too.

use std::sync::Arc;

use hestia_core::{ActionId, ActionSpec, Need, Provider, ResourceId, SandboxSpec, place};
use hestia_proto::{AgentRun, Approval, FleetSettings, RunStatus};
use serde::{Deserialize, Serialize};

use super::runs::{self, Ending, NewRun};
use crate::api::AppState;
use crate::approvals::{self, Request};
use crate::error::DaemonError;
use crate::poller;
use crate::store::NewAudit;

/// The provider id and name approvals for agent runs file under, since no machine is chosen yet.
pub const FLEET: &str = "fleet";
const FLEET_NAME: &str = "Compute agents";
/// The key of an approval payload that asks for an agent run.
pub const PAYLOAD_KEY: &str = "agent_spawn";
/// The action written to the audit log.
const SPAWN_ACTION: &str = "spawn_agent";
const CANCEL_ACTION: &str = "cancel_agent";
/// The longest task taken, in characters.
const MAX_TASK: usize = 20_000;
/// The longest repository address taken.
const MAX_REPO: usize = 300;
/// Seconds in a minute.
const MINUTE: u64 = 60;
/// The sandbox mode for an interactive session.
const SESSION_MODE: &str = "session";

/// What went wrong, in words for the agent or the owner.
#[derive(Debug, thiserror::Error)]
pub enum FleetError {
    /// The ask itself is wrong; it says what to change.
    #[error("{0}")]
    Invalid(String),
    /// No machine can take it now.
    #[error("{0}")]
    NoRoom(String),
    /// The store or a task failed.
    #[error("{0}")]
    Internal(String),
}

impl From<DaemonError> for FleetError {
    fn from(error: DaemonError) -> Self {
        Self::Internal(error.to_string())
    }
}

/// An agent run someone asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ask {
    /// What the agent should do, as a full brief.
    pub task: String,
    /// The repository to clone, as an https address.
    pub repo: String,
    /// The branch to start from; the default branch when none.
    #[serde(default)]
    pub base: Option<String>,
    /// A machine asked for by provider id; the idlest one when none.
    #[serde(default)]
    pub machine: Option<String>,
    /// Why, for the audit log and an approval.
    #[serde(default)]
    pub reason: String,
    /// True for an interactive session the owner attaches to; only the owner's API sets it.
    #[serde(skip)]
    pub interactive: bool,
}

/// What came of an ask.
pub enum Spawned {
    /// The run is recorded and starting.
    Started(AgentRun),
    /// Over the cap: the owner decides.
    Filed(Approval),
}

/// Checks `ask`, places it and starts it for `who`. When every slot is taken and `may_file` is set, files an approval.
///
/// # Errors
/// A sentence saying what to change or why no machine can take it.
pub async fn spawn(state: &AppState, ask: &Ask, who: &str, may_file: bool) -> Result<Spawned, FleetError> {
    check(ask)?;
    let (Some(claude), Some(git)) = (state.secrets.get(super::CLAUDE_SECRET), state.secrets.get(super::GIT_SECRET)) else {
        return Err(FleetError::Invalid(
            "Hestia has no Claude token or git token for agents yet. Ask the owner to add both in Settings, Compute agents.".to_owned(),
        ));
    };
    let store = state.store.clone();
    let (settings, live) = blocking(move || Ok((runs::settings(&store)?, runs::live(&store)?))).await?;
    if settings.workers.is_empty() {
        return Err(FleetError::NoRoom("No machine is lent to agents yet. Ask the owner to turn one on in Settings, Compute agents.".to_owned()));
    }
    if u32::try_from(live.len()).unwrap_or(u32::MAX) >= settings.max_total {
        if !may_file {
            return Err(FleetError::NoRoom(format!("All {} agent slots are busy. Wait for one to finish.", settings.max_total)));
        }
        return file(state, ask, who, &settings).await.map(Spawned::Filed);
    }

    let candidates = super::place::candidates(state, &settings, &live).await;
    let need = Need { cpus: settings.cpus, memory_mib: settings.memory_mib };
    let Some(chosen) = place(&candidates, need, ask.machine.as_deref()) else {
        return Err(FleetError::NoRoom(super::place::no_room(&candidates, need, ask.machine.as_deref())));
    };
    let provider_id = chosen.provider.clone();
    let Some(provider) = state.providers.owner(&provider_id) else {
        return Err(FleetError::NoRoom(format!("{provider_id} is no longer connected.")));
    };

    let store = state.store.clone();
    let (repo, task, by, at, interactive) = (ask.repo.clone(), ask.task.clone(), who.to_owned(), provider_id.clone(), ask.interactive);
    let run = blocking(move || runs::insert(&store, &NewRun { provider: &at, repo: &repo, task: &task, requested_by: &by, interactive })).await?;
    let kind = if ask.interactive { "session" } else { "agent run" };
    audit(state, who, &provider_id, SPAWN_ACTION, &format!("Started {kind} {} on {}: {}", run.id, run.branch, first_line(&ask.task))).await;

    let (store, secrets, repo) = (state.store.clone(), state.secrets.clone(), ask.repo.clone());
    let (setup, vars) = blocking(move || super::environments::for_repo(&store, &secrets, &repo)).await?;
    let mut env = vec![
        ("CLAUDE_CODE_OAUTH_TOKEN".to_owned(), claude),
        ("GH_TOKEN".to_owned(), git),
        ("HESTIA_REPO".to_owned(), ask.repo.clone()),
        ("HESTIA_BRANCH".to_owned(), run.branch.clone()),
        ("HESTIA_TASK_B64".to_owned(), super::base64(&ask.task)),
    ];
    if let Some(base) = &ask.base {
        env.push(("HESTIA_BASE".to_owned(), base.clone()));
    }
    if ask.interactive {
        env.push(("HESTIA_MODE".to_owned(), SESSION_MODE.to_owned()));
    }
    if !setup.is_empty() {
        env.push(("HESTIA_SETUP_B64".to_owned(), super::base64(&setup)));
    }
    env.extend(vars);
    let spec = SandboxSpec {
        name: super::sandbox(run.id),
        image: super::image(),
        cpus: settings.cpus,
        memory_mib: settings.memory_mib,
        env,
        max_seconds: u64::from(settings.max_minutes) * MINUTE,
    };
    tokio::spawn(launch(state.clone(), provider, run.id, spec));
    Ok(Spawned::Started(run))
}

/// Builds the image when the machine lacks it, then starts the sandbox, recording each step on the run.
async fn launch(state: AppState, provider: Arc<dyn Provider>, id: i64, spec: SandboxSpec) {
    let Some(sandboxes) = provider.sandboxes() else {
        end(&state, id, RunStatus::Failed, "This machine can no longer start sandboxes.").await;
        return;
    };
    let (dockerfile, files) = super::image_files();
    if let Err(error) = sandboxes.prepare(&spec.image, dockerfile, &files).await {
        end(&state, id, RunStatus::Failed, &format!("Building the sandbox image failed: {error}")).await;
        return;
    }
    if !still_live(&state, id).await {
        return;
    }
    if let Err(error) = sandboxes.start(&spec).await {
        end(&state, id, RunStatus::Failed, &format!("Starting the sandbox failed: {error}")).await;
        return;
    }
    let store = state.store.clone();
    let running = blocking(move || runs::set_status(&store, id, RunStatus::Running)).await.unwrap_or(false);
    if !running {
        // Cancelled while it started: take the sandbox away again.
        let _ = sandboxes.remove(&spec.name).await;
    }
    tracing::info!(id, provider = %provider.info().id, "agent run started");
}

/// Stops run `id` for `who` and removes its sandbox.
///
/// # Errors
/// When there is no such run, or it already ended.
pub async fn cancel(state: &AppState, id: i64, who: &str) -> Result<AgentRun, FleetError> {
    let store = state.store.clone();
    let run = blocking(move || runs::get(&store, id)).await?.ok_or_else(|| FleetError::Invalid(format!("There is no agent run {id}.")))?;
    let store = state.store.clone();
    let report = format!("Stopped by {who}.");
    let ended =
        blocking(move || runs::finish(&store, id, &Ending { status: RunStatus::Cancelled, exit_code: None, pushed: false, commits: 0, report: &report }))
            .await?;
    if !ended {
        return Err(FleetError::Invalid(format!("Agent run {id} already ended.")));
    }
    if let Some(provider) = state.providers.owner(&run.provider)
        && let Some(sandboxes) = provider.sandboxes()
    {
        let _ = sandboxes.remove(&super::sandbox(id)).await;
    }
    audit(state, who, &run.provider, CANCEL_ACTION, &format!("Stopped agent run {id}")).await;
    let store = state.store.clone();
    blocking(move || runs::get(&store, id)).await?.ok_or_else(|| FleetError::Internal(format!("agent run {id} vanished")))
}

/// Files the ask as an approval the owner answers in the app.
async fn file(state: &AppState, ask: &Ask, who: &str, settings: &FleetSettings) -> Result<Approval, FleetError> {
    let payload = serde_json::json!({ PAYLOAD_KEY: ask }).to_string();
    let spec = ActionSpec {
        id: ActionId(SPAWN_ACTION.to_owned()),
        label: "Start a Claude agent".to_owned(),
        description: format!("All {} agent slots are busy. Start one more on {}: {}", settings.max_total, ask.repo, first_line(&ask.task)),
        destructive: true,
    };
    let store = state.store.clone();
    let (agent, reason) = (who.to_owned(), if ask.reason.is_empty() { first_line(&ask.task) } else { ask.reason.clone() });
    blocking(move || {
        let resource = ResourceId::new(FLEET, "agents");
        approvals::create(
            &store,
            &Request { agent: &agent, resource: &resource, resource_name: FLEET_NAME, spec: &spec, reason: &reason, payload: Some(&payload) },
        )
    })
    .await
}

/// Refuses an ask that cannot work.
fn check(ask: &Ask) -> Result<(), FleetError> {
    let invalid = |reason: &str| Err(FleetError::Invalid(reason.to_owned()));
    if ask.task.trim().is_empty() && !ask.interactive {
        return invalid("task is required: a full brief, since the agent knows nothing else.");
    }
    if ask.task.chars().count() > MAX_TASK {
        return invalid("task is too long. Keep the brief under 20,000 characters and point to files in the repository.");
    }
    let repo = ask.repo.trim();
    if !repo.starts_with("https://") || repo.len() > MAX_REPO || repo.chars().any(|c| c.is_whitespace() || c == '@') {
        return invalid("repo must be an https address without credentials, such as https://github.com/me/app.git.");
    }
    if let Some(base) = &ask.base
        && (base.is_empty() || base.starts_with('-') || !base.chars().all(|c| c.is_ascii_alphanumeric() || "._/-".contains(c)))
    {
        return invalid("base must be a branch name, such as main or dev.");
    }
    Ok(())
}

/// Whether run `id` is still live, so a run cancelled while its image built is not started.
async fn still_live(state: &AppState, id: i64) -> bool {
    let store = state.store.clone();
    blocking(move || runs::get(&store, id)).await.ok().flatten().is_some_and(|run| matches!(run.status, RunStatus::Preparing | RunStatus::Running))
}

/// Ends run `id` with `status` and `report`, as a failure to start.
async fn end(state: &AppState, id: i64, status: RunStatus, report: &str) {
    tracing::warn!(id, report, "agent run did not start");
    let store = state.store.clone();
    let report = report.to_owned();
    let _ = blocking(move || runs::finish(&store, id, &Ending { status, exit_code: None, pushed: false, commits: 0, report: &report })).await;
}

/// Writes an audit line for `who` on `provider`'s machine.
pub(super) async fn audit(state: &AppState, who: &str, provider: &str, action: &str, message: &str) {
    let store = state.store.clone();
    let (who, resource, action, message) = (who.to_owned(), ResourceId::new(provider, "host"), ActionId(action.to_owned()), message.to_owned());
    let written = blocking(move || {
        store.record_audit(&NewAudit { at: poller::now_ms(), actor: &who, resource: &resource, action: &action, ok: true, message: &message })
    })
    .await;
    if let Err(error) = written {
        tracing::warn!(%error, "could not write the agent run's audit line");
    }
}

/// The task's first line, short, for audit lines and approvals.
fn first_line(task: &str) -> String {
    const SHORT: usize = 120;
    task.trim().lines().next().unwrap_or_default().chars().take(SHORT).collect()
}

/// Runs store work on the blocking pool.
pub(super) async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T, DaemonError> + Send + 'static) -> Result<T, FleetError> {
    tokio::task::spawn_blocking(work).await.map_err(|error| FleetError::Internal(format!("store task failed: {error}")))?.map_err(FleetError::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(repo: &str) -> Ask {
        Ask { task: "Fix the failing tests.".to_owned(), repo: repo.to_owned(), base: None, machine: None, reason: String::new(), interactive: false }
    }

    #[test]
    fn only_a_plain_https_repository_is_taken() {
        assert!(check(&ask("https://github.com/me/app.git")).is_ok());
        assert!(check(&ask("git@github.com:me/app.git")).is_err());
        assert!(check(&ask("https://me:secret@github.com/me/app.git")).is_err());
        assert!(check(&Ask { base: Some("--upload-pack=x".to_owned()), ..ask("https://github.com/me/app.git") }).is_err());
        assert!(check(&Ask { task: " ".to_owned(), ..ask("https://github.com/me/app.git") }).is_err());
    }
}
