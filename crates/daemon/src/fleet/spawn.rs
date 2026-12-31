//! Starting an agent run: check the ask, pick the machine, record the run and its audit line, then build the image (the
//! first time) and start the sandbox in the background, so the agent that asked has its run id at once. Over the
//! owner's cap, or for a repository the owner did not list, an agent's ask becomes an approval instead. Stopping a run
//! is here too.

use std::sync::Arc;

use hestia_core::{ActionId, ActionSpec, Effect, Need, Provider, ResourceId, SandboxSpec, place, plain};
use hestia_proto::{AgentRun, Approval, RunStatus};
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
/// Where the GitHub token may go: repositories on GitHub itself.
const GITHUB: &str = "https://github.com/";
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
    /// Whether the sandbox gets the graphics tools (Chromium, Blender, the machine's graphics card); what the
    /// repository's environment says when none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graphics: Option<bool>,
    /// True for an interactive session the owner attaches to; only the owner's API sets it.
    #[serde(skip)]
    pub interactive: bool,
}

/// What came of an ask.
pub enum Spawned {
    /// The run is recorded and starting.
    Started(AgentRun),
    /// Over the cap, or a repository not listed: the owner decides.
    Filed(Approval),
}

/// Checks `ask`, places it and starts it for `who`. `may_file` is set for an agent: its ask for a repository the owner
/// did not list, or for one more agent than the cap, is filed as an approval. The owner's own ask is not held to the list.
///
/// # Errors
/// A sentence saying what to change or why no machine can take it.
pub async fn spawn(state: &AppState, ask: &Ask, who: &str, may_file: bool) -> Result<Spawned, FleetError> {
    check(ask)?;
    let (claude, git) = match (state.secrets.get(super::CLAUDE_SECRET), state.secrets.get(super::GIT_SECRET)) {
        (Some(claude), Some(git)) => (claude, git),
        (claude, git) => return Err(FleetError::Invalid(missing_keys(claude.is_some(), git.is_some()))),
    };
    let store = state.store.clone();
    let (settings, live, listed) = blocking({
        let repo = ask.repo.clone();
        move || {
            let settings = runs::settings(&store)?;
            let listed = super::environments::allowed(&store, &settings)?.contains(&super::environments::key(&repo));
            Ok((settings, runs::live(&store)?, listed))
        }
    })
    .await?;
    if settings.workers.is_empty() {
        return Err(FleetError::NoRoom("No machine is lent to agents yet. Ask the owner to turn one on in Settings, Compute agents.".to_owned()));
    }
    if may_file && !listed {
        return file(state, ask, who, "This repository is not on your list in Settings, Compute agents.", false).await.map(Spawned::Filed);
    }
    if u32::try_from(live.len()).unwrap_or(u32::MAX) >= settings.max_total {
        if !may_file {
            return Err(FleetError::NoRoom(format!("All {} agent slots are busy. Wait for one to finish.", settings.max_total)));
        }
        return file(state, ask, who, &format!("All {} agent slots are busy.", settings.max_total), true).await.map(Spawned::Filed);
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
    let kept = blocking(move || super::environments::for_repo(&store, &secrets, &repo)).await?;
    let (setup, vars, graphics) = (kept.setup, kept.vars, ask.graphics.unwrap_or(kept.graphics));
    let mut env = vec![
        ("CLAUDE_CODE_OAUTH_TOKEN".to_owned(), claude),
        ("HESTIA_REPO".to_owned(), ask.repo.clone()),
        ("HESTIA_BRANCH".to_owned(), run.branch.clone()),
        ("HESTIA_TASK_B64".to_owned(), super::base64(&ask.task)),
    ];
    if on_github(&ask.repo) {
        env.push(("GH_TOKEN".to_owned(), git));
    }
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
        image: super::image(graphics),
        cpus: settings.cpus,
        memory_mib: settings.memory_mib,
        env,
        max_seconds: u64::from(settings.max_minutes) * MINUTE,
        shm_mib: if graphics { super::GRAPHICS_SHM_MIB } else { 0 },
        gpu: graphics,
    };
    tokio::spawn(launch(state.clone(), provider, run.id, spec, super::dockerfile(graphics)));
    Ok(Spawned::Started(run))
}

/// Builds the image from `dockerfile` when the machine lacks it, then starts the sandbox, recording each step on the run.
async fn launch(state: AppState, provider: Arc<dyn Provider>, id: i64, spec: SandboxSpec, dockerfile: String) {
    let Some(sandboxes) = provider.sandboxes() else {
        end(&state, id, RunStatus::Failed, "This machine can no longer start sandboxes.").await;
        return;
    };
    if let Err(error) = sandboxes.prepare(&spec.image, &dockerfile, &super::image_files()).await {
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
async fn file(state: &AppState, ask: &Ask, who: &str, why: &str, listed: bool) -> Result<Approval, FleetError> {
    let payload = serde_json::json!({ PAYLOAD_KEY: ask }).to_string();
    let spec = ActionSpec {
        id: ActionId(SPAWN_ACTION.to_owned()),
        label: "Start a Claude agent".to_owned(),
        description: format!("{why} Start an agent once on {}: {}", plain(&ask.repo), first_line(&ask.task)),
        destructive: true,
    };
    let effects = effects(ask, listed);
    let store = state.store.clone();
    let (agent, reason) = (who.to_owned(), if ask.reason.is_empty() { first_line(&ask.task) } else { ask.reason.clone() });
    blocking(move || {
        let resource = ResourceId::new(FLEET, "agents");
        approvals::create(
            &store,
            &Request {
                agent: &agent,
                resource: &resource,
                resource_name: FLEET_NAME,
                spec: &spec,
                reason: &reason,
                payload: Some(&payload),
                effects: &effects,
            },
        )
    })
    .await
}

/// What starting `ask` would do, for the owner to read; the whole brief is shown beside it.
fn effects(ask: &Ask, listed: bool) -> Vec<Effect> {
    let mut out =
        vec![if listed { Effect::note("Repository", &ask.repo) } else { Effect::risk("Repository", &format!("{}, which you have not listed", ask.repo)) }];
    out.push(Effect::risk("Runs", "The repository's own code and setup, and Claude without permission prompts, in a container that can reach your network."));
    if on_github(&ask.repo) {
        out.push(Effect::risk("Pushes", "One branch, hestia/agent-<id>, with your GitHub token. The code in the container is not given the token."));
    } else {
        out.push(Effect::note("Pushes", "Your GitHub token is not used: the repository is not on github.com."));
    }
    out.push(Effect::risk("Uses", "Your Claude token, while Claude runs."));
    out.push(Effect::note("Starts from", ask.base.as_deref().unwrap_or("the default branch")));
    out.push(Effect::note("Machine", ask.machine.as_deref().unwrap_or("the idlest one you lent")));
    if ask.graphics == Some(true) {
        out.push(Effect::note("Tools", "Chromium and Blender, and the machine's graphics card when it has one."));
    }
    out
}

/// Which of the two keys agents need is missing, and where the owner adds it.
fn missing_keys(claude: bool, git: bool) -> String {
    let missing = match (claude, git) {
        (false, false) => "no Claude token and no git token for agents yet. Ask the owner to add both",
        (false, true) => "no Claude token for agents yet. Ask the owner to run claude setup-token and paste it",
        _ => "no git token for agents yet. Ask the owner to sign in with GitHub",
    };
    format!("Hestia has {missing} in Settings, Compute agents.")
}

/// True for a repository on github.com itself, the only place the GitHub token is offered to.
fn on_github(repo: &str) -> bool {
    repo.trim().get(..GITHUB.len()).is_some_and(|start| start.eq_ignore_ascii_case(GITHUB))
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
    check_repo(ask.repo.trim())?;
    if let Some(base) = &ask.base
        && (base.is_empty() || base.starts_with('-') || !base.chars().all(|c| c.is_ascii_alphanumeric() || "._/-".contains(c)))
    {
        return invalid("base must be a branch name, such as main or dev.");
    }
    Ok(())
}

/// Refuses a repository address agents cannot use: only plain https, with no key in it.
pub(super) fn check_repo(repo: &str) -> Result<(), FleetError> {
    if !repo.starts_with("https://") || repo.len() > MAX_REPO || repo.chars().any(|c| c.is_whitespace() || c.is_control() || "@\\'\"".contains(c)) {
        return Err(FleetError::Invalid("repo must be an https address without credentials, such as https://github.com/me/app.git.".to_owned()));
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
    plain(&task.trim().lines().next().unwrap_or_default().chars().take(SHORT).collect::<String>())
}

/// Runs store work on the blocking pool.
pub(super) async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T, DaemonError> + Send + 'static) -> Result<T, FleetError> {
    tokio::task::spawn_blocking(work).await.map_err(|error| FleetError::Internal(format!("store task failed: {error}")))?.map_err(FleetError::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(repo: &str) -> Ask {
        Ask {
            task: "Fix the failing tests.".to_owned(),
            repo: repo.to_owned(),
            base: None,
            machine: None,
            reason: String::new(),
            graphics: None,
            interactive: false,
        }
    }

    #[test]
    fn a_missing_key_is_named() {
        assert!(missing_keys(false, true).contains("no Claude token") && !missing_keys(false, true).contains("git token"));
        assert!(missing_keys(true, false).contains("no git token") && missing_keys(true, false).contains("sign in with GitHub"));
        assert!(missing_keys(false, false).contains("add both"));
    }

    #[test]
    fn an_ask_for_graphics_survives_an_approval_and_is_shown() -> Result<(), serde_json::Error> {
        let wanted = Ask { graphics: Some(true), ..ask("https://github.com/me/app") };
        let back: Ask = serde_json::from_str(&serde_json::to_string(&wanted)?)?;
        assert_eq!(back.graphics, Some(true));
        assert!(effects(&wanted, true).iter().any(|effect| effect.value.contains("Blender")));
        // An ask that says nothing leaves it to the repository's environment, and an older payload reads the same.
        let plain: Ask = serde_json::from_str(r#"{"task":"t","repo":"https://github.com/me/app"}"#)?;
        assert_eq!(plain.graphics, None);
        assert!(!effects(&plain, true).iter().any(|effect| effect.label == "Tools"));
        Ok(())
    }

    #[test]
    fn only_a_plain_https_repository_is_taken() {
        assert!(check(&ask("https://github.com/me/app.git")).is_ok());
        assert!(check(&ask("git@github.com:me/app.git")).is_err());
        assert!(check(&ask("https://me:secret@github.com/me/app.git")).is_err());
        assert!(check(&Ask { base: Some("--upload-pack=x".to_owned()), ..ask("https://github.com/me/app.git") }).is_err());
        assert!(check(&Ask { task: " ".to_owned(), ..ask("https://github.com/me/app.git") }).is_err());
    }

    #[test]
    fn the_github_token_goes_to_github_alone() {
        assert!(on_github("https://github.com/me/app.git"));
        assert!(on_github("https://GitHub.com/me/app"));
        for other in [
            "https://github.com.example.com/me/app",
            "https://github.example.com/me/app",
            "https://git.example.com/github.com/app",
            "https://github.com:8443/me/app",
            "http://github.com/me/app",
            "https://github.com",
        ] {
            assert!(!on_github(other), "{other}");
        }
    }

    #[test]
    fn the_owner_reads_where_an_agent_would_work() {
        let shown = effects(&ask("https://git.example.com/me/app"), false);
        assert!(shown[0].risk && shown[0].value.contains("not listed"));
        assert!(shown.iter().any(|effect| effect.value.contains("GitHub token is not used")));
        assert!(!effects(&ask("https://github.com/me/app"), true)[0].risk);
    }
}
