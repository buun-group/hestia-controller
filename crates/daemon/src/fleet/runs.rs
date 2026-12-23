//! The `agent_run` and `fleet_settings` tables: every agent run, and the owner's limits. Calls block; callers run them
//! on the blocking pool.

use hestia_proto::{AgentRun, FleetSettings, RunStatus};
use rusqlite::{OptionalExtension, Row, params};

use crate::error::DaemonError;
use crate::poller;
use crate::store::{Store, to_sql_ms};

/// The runs listed for the owner.
const LISTED: u32 = 50;
/// The longest report kept.
const MAX_REPORT: usize = 8000;

const COLUMNS: &str = "id, provider, repo, branch, task, requested_by, status, started_at, finished_at, exit_code, pushed, commits, report, interactive";

fn status_text(status: RunStatus) -> &'static str {
    match status {
        RunStatus::Preparing => "preparing",
        RunStatus::Running => "running",
        RunStatus::Finished => "finished",
        RunStatus::Failed => "failed",
        RunStatus::Cancelled => "cancelled",
    }
}

fn status_from(text: &str) -> RunStatus {
    match text {
        "preparing" => RunStatus::Preparing,
        "running" => RunStatus::Running,
        "finished" => RunStatus::Finished,
        "cancelled" => RunStatus::Cancelled,
        _ => RunStatus::Failed,
    }
}

fn from_row(row: &Row<'_>) -> rusqlite::Result<AgentRun> {
    Ok(AgentRun {
        id: row.get(0)?,
        provider: row.get(1)?,
        repo: row.get(2)?,
        branch: row.get(3)?,
        task: row.get(4)?,
        requested_by: row.get(5)?,
        status: status_from(&row.get::<_, String>(6)?),
        started_at: row.get(7)?,
        finished_at: row.get(8)?,
        exit_code: row.get(9)?,
        pushed: row.get(10)?,
        commits: row.get(11)?,
        report: row.get(12)?,
        interactive: row.get(13)?,
    })
}

/// The owner's limits, or the defaults when none are set.
///
/// # Errors
/// When the read fails.
pub fn settings(store: &Store) -> Result<FleetSettings, DaemonError> {
    let text: Option<String> = store.lock().query_row("SELECT settings FROM fleet_settings WHERE id = 1", [], |row| row.get(0)).optional()?;
    let mut settings: FleetSettings = text.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    settings.repos.get_or_insert_default();
    Ok(settings)
}

/// Keeps the owner's limits. Settings without a list of repositories, from an older window, keep the list there is.
///
/// # Errors
/// When the write fails.
pub fn save_settings(store: &Store, settings: &FleetSettings) -> Result<FleetSettings, DaemonError> {
    let mut kept = settings.clone();
    if kept.repos.is_none() {
        kept.repos = self::settings(store)?.repos;
    }
    let text = serde_json::to_string(&kept).map_err(|error| DaemonError::Invalid(error.to_string()))?;
    store.lock().execute("INSERT INTO fleet_settings (id, settings) VALUES (1, ?1) ON CONFLICT(id) DO UPDATE SET settings = ?1", [text])?;
    Ok(kept)
}

/// What a new run is.
pub struct NewRun<'a> {
    /// The machine.
    pub provider: &'a str,
    /// The repository.
    pub repo: &'a str,
    /// The task.
    pub task: &'a str,
    /// Who asked.
    pub requested_by: &'a str,
    /// True for an interactive session.
    pub interactive: bool,
}

/// Records a run as preparing, names its branch after its id, and answers it.
///
/// # Errors
/// When the write fails.
pub fn insert(store: &Store, run: &NewRun<'_>) -> Result<AgentRun, DaemonError> {
    let id = {
        let connection = store.lock();
        connection.execute(
            "INSERT INTO agent_run (provider, repo, branch, task, requested_by, status, started_at, interactive) VALUES (?1, ?2, '', ?3, ?4, 'preparing', ?5, ?6)",
            params![run.provider, run.repo, run.task, run.requested_by, to_sql_ms(poller::now_ms()), run.interactive],
        )?;
        let id = connection.last_insert_rowid();
        connection.execute("UPDATE agent_run SET branch = ?1 WHERE id = ?2", params![super::branch(id), id])?;
        id
    };
    get(store, id)?.ok_or_else(|| DaemonError::Invalid(format!("agent run {id} vanished as it was made")))
}

/// One run.
///
/// # Errors
/// When the read fails.
pub fn get(store: &Store, id: i64) -> Result<Option<AgentRun>, DaemonError> {
    Ok(store.lock().query_row(&format!("SELECT {COLUMNS} FROM agent_run WHERE id = ?1"), [id], from_row).optional()?)
}

/// The latest runs, newest first.
///
/// # Errors
/// When the read fails.
pub fn list(store: &Store) -> Result<Vec<AgentRun>, DaemonError> {
    let connection = store.lock();
    let mut query = connection.prepare(&format!("SELECT {COLUMNS} FROM agent_run ORDER BY id DESC LIMIT ?1"))?;
    Ok(query.query_map([LISTED], from_row)?.collect::<Result<Vec<_>, _>>()?)
}

/// Runs still preparing or running.
///
/// # Errors
/// When the read fails.
pub fn live(store: &Store) -> Result<Vec<AgentRun>, DaemonError> {
    let connection = store.lock();
    let mut query = connection.prepare(&format!("SELECT {COLUMNS} FROM agent_run WHERE status IN ('preparing', 'running') ORDER BY id"))?;
    Ok(query.query_map([], from_row)?.collect::<Result<Vec<_>, _>>()?)
}

/// Moves a run that is still live to `status`. Answers false when it had already ended, so a late update never
/// undoes a cancel.
///
/// # Errors
/// When the write fails.
pub fn set_status(store: &Store, id: i64, status: RunStatus) -> Result<bool, DaemonError> {
    let changed =
        store.lock().execute("UPDATE agent_run SET status = ?1 WHERE id = ?2 AND status IN ('preparing', 'running')", params![status_text(status), id])?;
    Ok(changed > 0)
}

/// How a run ended.
pub struct Ending<'a> {
    /// Finished, failed or cancelled.
    pub status: RunStatus,
    /// Claude's exit code.
    pub exit_code: Option<i32>,
    /// True when it pushed.
    pub pushed: bool,
    /// Commits it made.
    pub commits: u32,
    /// The report, or why it failed.
    pub report: &'a str,
}

/// Records how a live run ended. Answers false when it had already ended.
///
/// # Errors
/// When the write fails.
pub fn finish(store: &Store, id: i64, ending: &Ending<'_>) -> Result<bool, DaemonError> {
    let report: String = ending.report.chars().take(MAX_REPORT).collect();
    let changed = store.lock().execute(
        "UPDATE agent_run SET status = ?1, finished_at = ?2, exit_code = ?3, pushed = ?4, commits = ?5, report = ?6 \
         WHERE id = ?7 AND status IN ('preparing', 'running')",
        params![status_text(ending.status), to_sql_ms(poller::now_ms()), ending.exit_code, ending.pushed, ending.commits, report, id],
    )?;
    Ok(changed > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_is_named_kept_and_ended_once() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        let run =
            insert(&store, &NewRun { provider: "box", repo: "https://github.com/me/app", task: "Fix the tests", requested_by: "Claude", interactive: false })?;
        assert_eq!(run.status, RunStatus::Preparing);
        assert_eq!(run.branch, format!("hestia/agent-{}", run.id));
        assert!(set_status(&store, run.id, RunStatus::Running)?);
        assert_eq!(live(&store)?.len(), 1);
        let ending = Ending { status: RunStatus::Cancelled, exit_code: None, pushed: false, commits: 0, report: "Stopped." };
        assert!(finish(&store, run.id, &ending)?);
        assert!(!finish(&store, run.id, &Ending { status: RunStatus::Finished, ..ending })?);
        assert_eq!(live(&store)?, Vec::new());
        Ok(())
    }

    #[test]
    fn limits_default_until_saved() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        let fresh = FleetSettings { repos: Some(Vec::new()), ..FleetSettings::default() };
        assert_eq!(settings(&store)?, fresh);
        let mine = FleetSettings { max_total: 8, ..fresh };
        save_settings(&store, &mine)?;
        assert_eq!(settings(&store)?, mine);
        Ok(())
    }
}
