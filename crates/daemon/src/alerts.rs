//! Alerts. After each poll the daemon works out what is wrong now (a provider not answering, a resource down or
//! degraded, a reading near its limit), opens an alert for each new problem, updates one whose severity changed, and
//! resolves those that ended. `GET /v1/alerts` lists them; `POST /v1/alerts/ack` marks them seen. The snapshot carries
//! the open ones, so the window's bell needs no second request.

use axum::Json;
use axum::extract::{Query, State};
use hestia_proto::{AckRequest, Alert, AlertsResponse, Severity, Snapshot};
use rusqlite::{OptionalExtension, Row, params};
use serde::Deserialize;

use crate::api::{ApiError, AppState, blocking};
use crate::error::DaemonError;
use crate::store::{Store, from_sql_ms, serde_resource, to_sql_ms};

mod rules;
mod settle;

use rules::problems;
pub use settle::Settle;

/// How long a resolved alert is kept, in milliseconds (30 days).
const KEEP_MS: u64 = 30 * 24 * 60 * 60 * 1000;
/// How many resolved alerts the list answers by default, and the most it answers.
const DEFAULT_RESOLVED: u32 = 50;
const MAX_RESOLVED: u32 = 500;
const COLUMNS: &str = "id, subject, resource, severity, title, detail, opened_at, resolved_at, acknowledged";

fn severity_text(severity: Severity) -> &'static str {
    match severity {
        Severity::Warning => "warning",
        Severity::Critical => "critical",
    }
}

fn from_row(row: &Row<'_>) -> rusqlite::Result<Alert> {
    let severity: String = row.get(3)?;
    Ok(Alert {
        id: row.get(0)?,
        subject: row.get(1)?,
        resource: row.get::<_, Option<String>>(2)?.map(|text| serde_resource(&text)),
        severity: if severity == "critical" { Severity::Critical } else { Severity::Warning },
        title: row.get(4)?,
        detail: row.get(5)?,
        opened_at: from_sql_ms(row.get(6)?),
        resolved_at: row.get::<_, Option<i64>>(7)?.map(from_sql_ms),
        acknowledged: row.get::<_, i64>(8)? != 0,
    })
}

/// What changed about an alert at this poll, for the notification channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// It opened.
    Opened,
    /// It turned critical.
    Worse,
    /// It resolved.
    Resolved,
}

/// One alert and what just happened to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// The alert, as it stands after the change.
    pub alert: Alert,
    /// What happened.
    pub change: Change,
}

/// The open alerts after a poll, and what changed.
#[derive(Debug, Default)]
pub struct Evaluated {
    /// The open alerts, worst and newest first.
    pub open: Vec<Alert>,
    /// Alerts that opened, turned critical or resolved at this poll.
    pub events: Vec<Event>,
}

/// Brings the alert table in line with `snapshot` at `at`: answers the open alerts and what changed. A problem opens
/// an alert only once it has lasted `settle`'s hold, and an alert resolves only once its problem has been gone as long.
///
/// # Errors
/// When the database cannot be read or written.
pub fn evaluate(store: &Store, settle: &mut Settle, snapshot: &Snapshot, at: u64) -> Result<Evaluated, DaemonError> {
    let seen = problems(snapshot);
    let mut events = Vec::new();
    let mut connection = store.lock();
    let transaction = connection.transaction()?;
    let open: Vec<Alert> = {
        let mut statement = transaction.prepare(&format!("SELECT {COLUMNS} FROM alert WHERE resolved_at IS NULL"))?;
        statement.query_map([], from_row)?.collect::<Result<_, _>>()?
    };
    let present: Vec<String> = seen.iter().map(|problem| problem.subject.clone()).collect();
    let now = settle.ready(seen, &open, at);
    for problem in &now {
        match open.iter().find(|alert| alert.subject == problem.subject) {
            Some(alert) if alert.severity != problem.severity || alert.title != problem.title || alert.detail != problem.detail => {
                // Worse than when the owner saw it: ask again.
                let seen = alert.acknowledged && problem.severity <= alert.severity;
                transaction.execute(
                    "UPDATE alert SET severity = ?1, title = ?2, detail = ?3, acknowledged = ?4 WHERE id = ?5",
                    params![severity_text(problem.severity), problem.title, problem.detail, seen, alert.id],
                )?;
                if problem.severity > alert.severity {
                    let alert = Alert {
                        severity: problem.severity,
                        title: problem.title.clone(),
                        detail: problem.detail.clone(),
                        acknowledged: false,
                        ..alert.clone()
                    };
                    events.push(Event { alert, change: Change::Worse });
                }
            }
            Some(_) => {}
            None if reopened(&transaction, settle, problem, at, &mut events)? => {}
            None => {
                transaction.execute(
                    "INSERT INTO alert (subject, resource, severity, title, detail, opened_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        problem.subject,
                        problem.resource.as_ref().map(ToString::to_string),
                        severity_text(problem.severity),
                        problem.title,
                        problem.detail,
                        to_sql_ms(at)
                    ],
                )?;
                tracing::warn!(alert = %problem.title, "alert opened");
                let alert = Alert {
                    id: transaction.last_insert_rowid(),
                    subject: problem.subject.clone(),
                    resource: problem.resource.clone(),
                    severity: problem.severity,
                    title: problem.title.clone(),
                    detail: problem.detail.clone(),
                    opened_at: at,
                    resolved_at: None,
                    acknowledged: false,
                };
                events.push(Event { alert, change: Change::Opened });
            }
        }
    }
    settle.gone.retain(|subject, _| open.iter().any(|alert| &alert.subject == subject));
    for alert in open.iter().filter(|alert| !present.contains(&alert.subject)) {
        if !settle.ended(&alert.subject, at) {
            continue;
        }
        transaction.execute("UPDATE alert SET resolved_at = ?1 WHERE id = ?2", params![to_sql_ms(at), alert.id])?;
        if settle.quiet.remove(&alert.subject) {
            // It has come and gone before: no word until it stays gone.
            tracing::info!(alert = %alert.title, "alert resolved again, quietly");
            continue;
        }
        tracing::info!(alert = %alert.title, "alert resolved");
        events.push(Event { alert: Alert { resolved_at: Some(at), ..alert.clone() }, change: Change::Resolved });
    }
    transaction.execute("DELETE FROM alert WHERE resolved_at IS NOT NULL AND resolved_at < ?1", [to_sql_ms(at.saturating_sub(KEEP_MS))])?;
    let alerts = {
        let mut statement =
            transaction.prepare(&format!("SELECT {COLUMNS} FROM alert WHERE resolved_at IS NULL ORDER BY severity = 'critical' DESC, opened_at DESC"))?;
        statement.query_map([], from_row)?.collect::<Result<Vec<_>, _>>()?
    };
    transaction.commit()?;
    Ok(Evaluated { open: alerts, events })
}

/// Reopens the alert `problem` had, when it resolved within `settle`'s flap window: the same trouble back, so no new
/// alert and no word, unless it came back worse. Answers whether it reopened one.
fn reopened(
    transaction: &rusqlite::Transaction<'_>,
    settle: &mut Settle,
    problem: &rules::Problem,
    at: u64,
    events: &mut Vec<Event>,
) -> Result<bool, DaemonError> {
    let since = to_sql_ms(at.saturating_sub(settle.flap_ms));
    let recent = transaction
        .query_row(
            &format!("SELECT {COLUMNS} FROM alert WHERE subject = ?1 AND resolved_at >= ?2 ORDER BY resolved_at DESC LIMIT 1"),
            params![problem.subject, since],
            from_row,
        )
        .optional()?;
    let Some(old) = recent else { return Ok(false) };
    let seen = old.acknowledged && problem.severity <= old.severity;
    transaction.execute(
        "UPDATE alert SET resolved_at = NULL, severity = ?1, title = ?2, detail = ?3, acknowledged = ?4 WHERE id = ?5",
        params![severity_text(problem.severity), problem.title, problem.detail, seen, old.id],
    )?;
    settle.quiet.insert(problem.subject.clone());
    tracing::info!(alert = %problem.title, "alert back soon after it resolved, reopened quietly");
    if problem.severity > old.severity {
        let alert =
            Alert { severity: problem.severity, title: problem.title.clone(), detail: problem.detail.clone(), resolved_at: None, acknowledged: false, ..old };
        events.push(Event { alert, change: Change::Worse });
    }
    Ok(true)
}

#[derive(Deserialize)]
pub struct ListQuery {
    limit: Option<u32>,
}

/// `GET /v1/alerts`: the open alerts, then the latest resolved ones.
pub async fn list(State(state): State<AppState>, Query(query): Query<ListQuery>) -> Result<Json<AlertsResponse>, ApiError> {
    let store = state.store.clone();
    let limit = query.limit.unwrap_or(DEFAULT_RESOLVED).min(MAX_RESOLVED);
    let alerts = blocking(move || {
        let connection = store.lock();
        let mut statement = connection.prepare(&format!(
            "SELECT {COLUMNS} FROM alert WHERE resolved_at IS NULL UNION ALL SELECT * FROM (SELECT {COLUMNS} FROM alert WHERE resolved_at IS NOT NULL ORDER BY resolved_at DESC LIMIT ?1)"
        ))?;
        Ok(statement.query_map([limit], from_row)?.collect::<Result<Vec<_>, _>>()?)
    })
    .await?;
    Ok(Json(AlertsResponse { alerts }))
}

/// `POST /v1/alerts/ack`: marks one open alert, or all of them, seen.
pub async fn ack(State(state): State<AppState>, Json(request): Json<AckRequest>) -> Result<Json<AlertsResponse>, ApiError> {
    let store = state.store.clone();
    let alerts = blocking(move || {
        let connection = store.lock();
        match request.id {
            Some(id) => connection.execute("UPDATE alert SET acknowledged = 1 WHERE id = ?1", [id])?,
            None => connection.execute("UPDATE alert SET acknowledged = 1 WHERE resolved_at IS NULL", [])?,
        };
        let mut statement = connection.prepare(&format!("SELECT {COLUMNS} FROM alert WHERE resolved_at IS NULL ORDER BY opened_at DESC"))?;
        Ok(statement.query_map([], from_row)?.collect::<Result<Vec<_>, _>>()?)
    })
    .await?;
    // The snapshot's copy catches up at the next poll; nudge one now so the window's bell does not wait.
    state.nudge.notify_one();
    Ok(Json(AlertsResponse { alerts }))
}

#[cfg(test)]
mod tests {
    use hestia_core::Health;

    use super::rules::lab;
    use super::*;

    fn changes(evaluated: &Evaluated) -> Vec<Change> {
        evaluated.events.iter().map(|event| event.change).collect()
    }

    #[test]
    fn a_problem_opens_once_and_resolves_when_it_ends() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        let mut settle = Settle::new(0, 0);
        let first = evaluate(&store, &mut settle, &lab(Health::Down, 20.0), 1)?;
        assert_eq!(first.open.len(), 1);
        assert_eq!(first.open[0].title, "k3s-01 is down");
        assert_eq!(changes(&first), [Change::Opened]);
        let again = evaluate(&store, &mut settle, &lab(Health::Down, 20.0), 2)?;
        assert_eq!((&again.open, again.events.len()), (&first.open, 0));
        let fixed = evaluate(&store, &mut settle, &lab(Health::Healthy, 20.0), 3)?;
        assert_eq!((fixed.open.len(), changes(&fixed)), (0, vec![Change::Resolved]));
        Ok(())
    }

    #[test]
    fn a_reading_turning_critical_asks_again() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        let mut settle = Settle::new(0, 0);
        evaluate(&store, &mut settle, &lab(Health::Healthy, 91.0), 1)?;
        store.lock().execute("UPDATE alert SET acknowledged = 1", [])?;
        let worse = evaluate(&store, &mut settle, &lab(Health::Healthy, 97.0), 2)?;
        assert_eq!((worse.open[0].severity, worse.open[0].acknowledged), (Severity::Critical, false));
        assert_eq!(changes(&worse), [Change::Worse]);
        Ok(())
    }

    #[test]
    fn a_flapping_problem_rings_once_it_lasts_and_ends_once_it_stays_gone() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        let mut settle = Settle::new(100, 0);
        // Down for one poll, back, down again: never long enough to open.
        assert_eq!(changes(&evaluate(&store, &mut settle, &lab(Health::Down, 20.0), 0)?), []);
        assert_eq!(changes(&evaluate(&store, &mut settle, &lab(Health::Healthy, 20.0), 50)?), []);
        assert_eq!(changes(&evaluate(&store, &mut settle, &lab(Health::Down, 20.0), 60)?), []);
        // Still down past the hold: it opens.
        assert_eq!(changes(&evaluate(&store, &mut settle, &lab(Health::Down, 20.0), 160)?), [Change::Opened]);
        // Back for a moment, then down: the alert stays open, no new event.
        assert_eq!(changes(&evaluate(&store, &mut settle, &lab(Health::Healthy, 20.0), 170)?), []);
        let still = evaluate(&store, &mut settle, &lab(Health::Down, 20.0), 200)?;
        assert_eq!((still.open.len(), still.events.len()), (1, 0));
        // Healthy past the hold: it resolves.
        assert_eq!(changes(&evaluate(&store, &mut settle, &lab(Health::Healthy, 20.0), 210)?), []);
        assert_eq!(changes(&evaluate(&store, &mut settle, &lab(Health::Healthy, 20.0), 320)?), [Change::Resolved]);
        Ok(())
    }

    #[test]
    fn a_problem_back_soon_after_it_resolved_reopens_quietly() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        let mut settle = Settle::new(0, 1000);
        // The first time rings, and so does the first end.
        assert_eq!(changes(&evaluate(&store, &mut settle, &lab(Health::Down, 20.0), 1)?), [Change::Opened]);
        assert_eq!(changes(&evaluate(&store, &mut settle, &lab(Health::Healthy, 20.0), 2)?), [Change::Resolved]);
        // Back within the window, again and again: the same alert, and not a word.
        for at in [100, 300, 500] {
            let back = evaluate(&store, &mut settle, &lab(Health::Down, 20.0), at)?;
            assert_eq!((back.open.len(), back.events.len()), (1, 0));
            assert_eq!(changes(&evaluate(&store, &mut settle, &lab(Health::Healthy, 20.0), at + 1)?), []);
        }
        let rows: i64 = store.lock().query_row("SELECT COUNT(*) FROM alert", [], |row| row.get(0))?;
        assert_eq!(rows, 1);
        // Gone longer than the window: the next time rings again.
        assert_eq!(changes(&evaluate(&store, &mut settle, &lab(Health::Down, 20.0), 2000)?), [Change::Opened]);
        Ok(())
    }
}
