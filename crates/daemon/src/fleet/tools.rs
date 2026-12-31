//! The MCP tools for compute agents: see the machines lent to agents, start a Claude agent on the idlest one, follow
//! it, wait for it, stop it. Every name, schema and description here is what the calling agent reads, so they say
//! how to use the tools as sub-agents.

use std::time::{Duration, Instant};

use hestia_core::{ProviderKind, ResourceKind};
use hestia_proto::{AgentRun, RunStatus};
use serde_json::{Value, json};

use super::runs;
use super::spawn::{self, Ask, Spawned, blocking};
use super::watch;
use crate::agents::Agent;
use crate::api::AppState;

/// The longest `wait_agent` holds the call, in seconds, and the default.
const MAX_WAIT: u64 = 300;
const DEFAULT_WAIT: u64 = 240;
/// How often `wait_agent` looks while it waits.
const WAIT_STEP: Duration = Duration::from_secs(5);
/// The facts a machine's page shows, as the host adapter names them.
const CPU_FACT: &str = "CPU";
const THREADS_FACT: &str = "CPU threads";
const MEMORY_FACT: &str = "Memory";
const GPU_FACT: &str = "GPU";
/// The adapters that are one machine: over SSH, a Windows one over SSH, and one that only sends its readings.
const MACHINE_ADAPTERS: [&str; 3] = [hestia_provider_host::ADAPTER, hestia_provider_host::WINDOWS_ADAPTER, hestia_provider_host::REPORTER_ADAPTER];
/// What the owner does to lend a machine that can start sandboxes, and one Hestia only reads.
const LEND_IT: &str = "Ask the owner to turn it on in Settings, Compute agents.";
const CONNECT_IT: &str = "Hestia only reads this machine, so it cannot start sandboxes there. Ask the owner to add it in Connections as a Linux or Windows machine over SSH, with Docker on it (in WSL on Windows), then turn it on in Settings, Compute agents.";

/// The compute agent tools, as `tools/list` answers them.
pub fn catalogue() -> Vec<Value> {
    let id = json!({ "type": "integer", "description": "The run id spawn_agent answered." });
    vec![
        json!({
            "name": "list_compute",
            "title": "List compute for agents",
            "description": "The machines the owner lent to Claude agents: cores, CPU in use, free memory, graphics card, agents running and the cap on each, plus the limits per agent, the repositories agents may work in without asking the owner, and which of those get graphics tools. not_lent lists the owner's other machines and what each needs before it can take agents; claude_token_set and git_token_set say which key is missing. Call before spawn_agent to see what room there is.",
            "inputSchema": { "type": "object", "properties": {} },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "spawn_agent",
            "title": "Start a Claude agent on another machine",
            "description": "Starts a Claude Code sub-agent in a sandbox on the idlest machine the owner lent, so its builds and tests use that machine's CPU, not this one's. It clones repo, works on its own branch (hestia/agent-<id>), commits, pushes the branch and writes a report. It knows only the task you give: write a complete brief (goal, files, how to check the work, what not to touch). Answers at once with a run id; then call wait_agent. Several can run at once on independent tasks. When every slot is busy, or the owner has not listed the repository, the ask waits for the owner's approval.",
            "inputSchema": { "type": "object", "properties": {
                "task": { "type": "string", "description": "The full brief for the agent." },
                "repo": { "type": "string", "description": "The repository's https address, such as https://github.com/me/app.git." },
                "base": { "type": "string", "description": "The branch to start from. Default: the repository's default branch. Push your own work first if the agent needs it." },
                "machine": { "type": "string", "description": "A machine's provider id from list_compute, to pick it. Default: the idlest that fits." },
                "graphics": { "type": "boolean", "description": "True for a sandbox with Chromium and Blender, more shared memory, and the machine's graphics card when it has one: for headless browser work, rendering and 3D. Its image is bigger and takes longer to build the first time. Default: what the owner set for the repository." },
                "reason": { "type": "string", "description": "Why, in a sentence the owner reads in the audit log." }
            }, "required": ["task", "repo"] },
            "annotations": { "destructiveHint": false, "openWorldHint": true }
        }),
        json!({
            "name": "wait_agent",
            "title": "Wait for a Claude agent",
            "description": "Waits until the run finishes or the time runs out (up to 300 seconds), then answers its state: on finish, its report, whether it pushed its branch and how many commits. While it still runs, answers what it said last; call again to keep waiting. Then review the branch (git fetch, diff) before merging it.",
            "inputSchema": { "type": "object", "properties": {
                "id": id,
                "seconds": { "type": "integer", "minimum": 1, "maximum": MAX_WAIT, "description": "How long to wait. Default 240." }
            }, "required": ["id"] },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "agent_status",
            "title": "Check a Claude agent",
            "description": "One run's state now, without waiting: preparing (its machine builds the sandbox image, the first time only, a few minutes), running (with what it said last), finished, failed or cancelled.",
            "inputSchema": { "type": "object", "properties": { "id": id }, "required": ["id"] },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "list_agents",
            "title": "List Claude agent runs",
            "description": "The latest agent runs, newest first, with their state.",
            "inputSchema": { "type": "object", "properties": {} },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "cancel_agent",
            "title": "Stop a Claude agent",
            "description": "Stops a run and removes its sandbox. Work it already pushed stays on its branch.",
            "inputSchema": { "type": "object", "properties": { "id": id }, "required": ["id"] },
            "annotations": { "destructiveHint": true }
        }),
    ]
}

/// Runs a compute agent tool for `agent`, or answers none when `name` is not one of them.
pub async fn run(state: &AppState, agent: &Agent, name: &str, arguments: &Value) -> Option<Result<Value, String>> {
    Some(match name {
        "list_compute" => list_compute(state).await,
        "spawn_agent" => spawn_agent(state, agent, arguments).await,
        "wait_agent" => wait_agent(state, arguments).await,
        "agent_status" => agent_status(state, arguments).await,
        "list_agents" => list_agents(state).await,
        "cancel_agent" => cancel_agent(state, agent, arguments).await,
        _ => return None,
    })
}

async fn list_compute(state: &AppState) -> Result<Value, String> {
    let store = state.store.clone();
    let (settings, live, repositories, graphics) = blocking(move || {
        let settings = runs::settings(&store)?;
        let repositories = super::environments::allowed(&store, &settings)?;
        let graphics: Vec<String> = super::environments::list(&store)?.into_iter().filter(|kept| kept.graphics).map(|kept| kept.repo).collect();
        Ok((settings, runs::live(&store)?, repositories, graphics))
    })
    .await
    .map_err(|error| error.to_string())?;
    let facts = host_facts(state).await;
    let fact = |provider: &str, name: &str| facts.iter().find(|(id, _)| id == provider).and_then(|(_, facts)| facts.get(name).cloned());
    let mut machines = Vec::new();
    for worker in &settings.workers {
        let provider = state.providers.owner(&worker.provider);
        let label = provider.as_ref().map(|provider| provider.info().label);
        let room = match provider.as_ref().and_then(|provider| provider.sandboxes()) {
            Some(sandboxes) => sandboxes.room().await.ok(),
            None => None,
        };
        let running = live.iter().filter(|run| run.provider == worker.provider).count();
        machines.push(json!({
            "machine": worker.provider,
            "label": label,
            "answering": room.is_some(),
            "cores": room.map(|room| room.cores),
            "cpu_used_percent": room.map(|room| room.cpu_used.round()),
            "memory_free_mib": room.map(|room| room.memory_free_mib),
            "gpu": fact(&worker.provider, GPU_FACT),
            "agents_running": running,
            "max_agents": worker.max,
        }));
    }
    // The owner's other machines, so the agent can say what one more would add and what it still needs.
    let not_lent: Vec<Value> = state
        .providers
        .current()
        .iter()
        .map(|provider| (provider.info(), provider.sandboxes().is_some()))
        .filter(|(info, _)| info.kind == ProviderKind::Compute && !settings.workers.iter().any(|worker| worker.provider == info.id))
        .filter(|(info, _)| MACHINE_ADAPTERS.contains(&info.adapter.as_str()))
        .map(|(info, can)| {
            json!({
                "machine": info.id,
                "label": info.label,
                "cpu": fact(&info.id, CPU_FACT),
                "threads": fact(&info.id, THREADS_FACT),
                "memory": fact(&info.id, MEMORY_FACT),
                "gpu": fact(&info.id, GPU_FACT),
                "to_lend": if can { LEND_IT } else { CONNECT_IT },
            })
        })
        .collect();
    let (claude, git) = (state.secrets.get(super::CLAUDE_SECRET).is_some(), state.secrets.get(super::GIT_SECRET).is_some());
    Ok(json!({
        "machines": machines,
        "not_lent": not_lent,
        "repositories": repositories,
        "graphics_repositories": graphics,
        "agents_running": live.len(),
        "max_agents_total": settings.max_total,
        "per_agent": { "cpus": settings.cpus, "memory_mib": settings.memory_mib, "max_minutes": settings.max_minutes },
        "keys_set": claude && git,
        "claude_token_set": claude,
        "git_token_set": git,
    }))
}

/// Each machine's facts as the last poll read them, by provider id: its processor, threads, memory and graphics card.
async fn host_facts(state: &AppState) -> Vec<(String, std::collections::BTreeMap<String, String>)> {
    let snapshot = state.snapshot.read().await;
    snapshot
        .providers
        .iter()
        .filter_map(|provider| {
            let host = provider.resources.iter().find(|resource| resource.kind == ResourceKind::Host && resource.parent.is_none())?;
            Some((provider.info.id.clone(), host.properties.clone()))
        })
        .collect()
}

async fn spawn_agent(state: &AppState, agent: &Agent, arguments: &Value) -> Result<Value, String> {
    let ask: Ask = serde_json::from_value(arguments.clone()).map_err(|error| format!("task and repo are required: {error}"))?;
    match spawn::spawn(state, &ask, &agent.actor(), true).await.map_err(|error| error.to_string())? {
        Spawned::Started(run) => Ok(json!({
            "status": "started",
            "id": run.id,
            "machine": run.provider,
            "branch": run.branch,
            "message": format!("Agent run {} is starting on {}. The first run on a machine builds its sandbox image, which takes a few minutes. Call wait_agent with id {}.", run.id, run.provider, run.id),
        })),
        Spawned::Filed(approval) => Ok(json!({
            "status": "pending_approval",
            "approval_id": approval.id,
            "message": format!("{} It waits for the owner to approve it in the Hestia app. Tell the owner, then check get_approval with id {}.", approval.description, approval.id),
        })),
    }
}

async fn wait_agent(state: &AppState, arguments: &Value) -> Result<Value, String> {
    let id = run_id(arguments)?;
    let seconds = arguments.get("seconds").and_then(Value::as_u64).unwrap_or(DEFAULT_WAIT).clamp(1, MAX_WAIT);
    let until = Instant::now() + Duration::from_secs(seconds);
    loop {
        watch::refresh(state).await;
        let run = fetch(state, id).await?;
        let live = matches!(run.status, RunStatus::Preparing | RunStatus::Running);
        if !live || Instant::now() >= until {
            return Ok(describe(state, &run).await);
        }
        tokio::time::sleep(WAIT_STEP).await;
    }
}

async fn agent_status(state: &AppState, arguments: &Value) -> Result<Value, String> {
    let id = run_id(arguments)?;
    watch::refresh(state).await;
    let run = fetch(state, id).await?;
    Ok(describe(state, &run).await)
}

async fn list_agents(state: &AppState) -> Result<Value, String> {
    let store = state.store.clone();
    let runs = blocking(move || runs::list(&store)).await.map_err(|error| error.to_string())?;
    let runs: Vec<Value> = runs
        .iter()
        .map(|run| json!({ "id": run.id, "status": run.status, "machine": run.provider, "branch": run.branch, "task": run.task.lines().next().unwrap_or_default(), "requested_by": run.requested_by }))
        .collect();
    Ok(json!({ "runs": runs }))
}

async fn cancel_agent(state: &AppState, agent: &Agent, arguments: &Value) -> Result<Value, String> {
    let id = run_id(arguments)?;
    let run = spawn::cancel(state, id, &agent.actor()).await.map_err(|error| error.to_string())?;
    Ok(json!({ "status": run.status, "id": run.id, "message": format!("Agent run {id} stopped.") }))
}

/// One run as an agent reads it, with what it said last while it runs.
async fn describe(state: &AppState, run: &AgentRun) -> Value {
    let progress = watch::progress(state, run).await;
    json!({
        "id": run.id,
        "status": run.status,
        "machine": run.provider,
        "repo": run.repo,
        "branch": run.branch,
        "pushed": run.pushed,
        "commits": run.commits,
        "exit_code": run.exit_code,
        "report": run.report,
        "latest": progress,
        "started_at": run.started_at,
        "finished_at": run.finished_at,
    })
}

async fn fetch(state: &AppState, id: i64) -> Result<AgentRun, String> {
    let store = state.store.clone();
    blocking(move || runs::get(&store, id)).await.map_err(|error| error.to_string())?.ok_or_else(|| format!("There is no agent run {id}. Call list_agents."))
}

fn run_id(arguments: &Value) -> Result<i64, String> {
    arguments.get("id").and_then(Value::as_i64).ok_or_else(|| "id is required: the run id spawn_agent answered".to_owned())
}
