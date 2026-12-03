//! Alerts. After each poll the daemon works out what is wrong now (a provider not answering, a resource down or
//! degraded, a reading near its limit), opens an alert for each new problem, updates one whose severity changed, and
//! resolves those that ended. `GET /v1/alerts` lists them; `POST /v1/alerts/ack` marks them seen. The snapshot carries
//! the open ones, so the window's bell needs no second request.

use axum::Json;
use axum::extract::{Query, State};
use hestia_core::{Health, Metric, Unit};
use hestia_proto::{AckRequest, Alert, AlertsResponse, Severity, Snapshot};
use rusqlite::{Row, params};
use serde::Deserialize;

use crate::api::{ApiError, AppState, blocking};
use crate::error::DaemonError;
use crate::store::{Store, from_sql_ms, serde_resource, to_sql_ms};

/// A share of a reading's most at which it warns, and at which it is critical.
const WARN_SHARE: f64 = 0.90;
const CRITICAL_SHARE: f64 = 0.95;
/// Temperatures, in degrees Celsius, at which a reading warns and is critical.
const WARN_CELSIUS: f64 = 80.0;
const CRITICAL_CELSIUS: f64 = 90.0;
/// How long a resolved alert is kept, in milliseconds (30 days).
const KEEP_MS: u64 = 30 * 24 * 60 * 60 * 1000;
/// How many resolved alerts the list answers by default, and the most it answers.
const DEFAULT_RESOLVED: u32 = 50;
const MAX_RESOLVED: u32 = 500;
/// A percent's whole.
const PERCENT: f64 = 100.0;

const COLUMNS: &str = "id, subject, resource, severity, title, detail, opened_at, resolved_at, acknowledged";

/// A problem the latest poll shows.
#[derive(Debug, Clone, PartialEq)]
struct Problem {
    subject: String,
    resource: Option<hestia_core::ResourceId>,
    severity: Severity,
    title: String,
    detail: String,
}

/// Every problem in `snapshot`.
fn problems(snapshot: &Snapshot) -> Vec<Problem> {
    let mut found = Vec::new();
    for provider in &snapshot.providers {
        if let Some(error) = &provider.error {
            found.push(Problem {
                subject: format!("provider:{}", provider.info.id),
                resource: None,
                severity: Severity::Critical,
                title: format!("{} is not answering", provider.info.label),
                detail: error.clone(),
            });
            continue;
        }
        for resource in &provider.resources {
            let (severity, words) = match resource.health {
                Health::Down => (Severity::Critical, "is down"),
                Health::Degraded => (Severity::Warning, "needs a look"),
                Health::Healthy | Health::Stopped | Health::Unknown => continue,
            };
            found.push(Problem {
                subject: format!("health:{}", resource.id),
                resource: Some(resource.id.clone()),
                severity,
                title: format!("{} {words}", resource.name),
                detail: provider.info.label.clone(),
            });
        }
        for metric in &provider.metrics {
            let Some(severity) = reading_severity(metric) else { continue };
            let name = provider
                .resources
                .iter()
                .find(|resource| resource.id == metric.resource)
                .map_or_else(|| metric.resource.to_string(), |resource| resource.name.clone());
            found.push(Problem {
                subject: format!("metric:{}:{}", metric.resource, metric.key.0),
                resource: Some(metric.resource.clone()),
                severity,
                title: format!("{name}: {} is high", metric.label),
                detail: reading_words(metric),
            });
        }
    }
    found
}

/// How bad a reading is, when it is near its limit.
fn reading_severity(metric: &Metric) -> Option<Severity> {
    let (value, warn, critical) = match (metric.unit, metric.max) {
        (Unit::Celsius, _) => (metric.value, WARN_CELSIUS, CRITICAL_CELSIUS),
        (Unit::Percent, _) => (metric.value / PERCENT, WARN_SHARE, CRITICAL_SHARE),
        (Unit::Bytes | Unit::BytesPerSecond, Some(max)) if max > 0.0 => (metric.value / max, WARN_SHARE, CRITICAL_SHARE),
        _ => return None,
    };
    if value >= critical {
        Some(Severity::Critical)
    } else if value >= warn {
        Some(Severity::Warning)
    } else {
        None
    }
}

/// The reading, as the alert's detail.
fn reading_words(metric: &Metric) -> String {
    match (metric.unit, metric.max) {
        (Unit::Celsius, _) => format!("{:.0} °C", metric.value),
        (Unit::Percent, _) => format!("{:.0}%", metric.value),
        (_, Some(max)) => format!("{:.0}% of its limit", metric.value / max * PERCENT),
        _ => format!("{}", metric.value),
    }
}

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

/// Brings the alert table in line with `snapshot` at `at`, and answers the open alerts, worst and newest first.
///
/// # Errors
/// When the database cannot be read or written.
pub fn evaluate(store: &Store, snapshot: &Snapshot, at: u64) -> Result<Vec<Alert>, DaemonError> {
    let now = problems(snapshot);
    let mut connection = store.lock();
    let transaction = connection.transaction()?;
    let open: Vec<Alert> = {
        let mut statement = transaction.prepare(&format!("SELECT {COLUMNS} FROM alert WHERE resolved_at IS NULL"))?;
        statement.query_map([], from_row)?.collect::<Result<_, _>>()?
    };
    for problem in &now {
        match open.iter().find(|alert| alert.subject == problem.subject) {
            Some(alert) if alert.severity != problem.severity || alert.title != problem.title || alert.detail != problem.detail => {
                // Worse than when the owner saw it: ask again.
                let seen = alert.acknowledged && problem.severity <= alert.severity;
                transaction.execute(
                    "UPDATE alert SET severity = ?1, title = ?2, detail = ?3, acknowledged = ?4 WHERE id = ?5",
                    params![severity_text(problem.severity), problem.title, problem.detail, seen, alert.id],
                )?;
            }
            Some(_) => {}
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
            }
        }
    }
    for alert in open.iter().filter(|alert| !now.iter().any(|problem| problem.subject == alert.subject)) {
        transaction.execute("UPDATE alert SET resolved_at = ?1 WHERE id = ?2", params![to_sql_ms(at), alert.id])?;
        tracing::info!(alert = %alert.title, "alert resolved");
    }
    transaction.execute("DELETE FROM alert WHERE resolved_at IS NOT NULL AND resolved_at < ?1", [to_sql_ms(at.saturating_sub(KEEP_MS))])?;
    let alerts = {
        let mut statement =
            transaction.prepare(&format!("SELECT {COLUMNS} FROM alert WHERE resolved_at IS NULL ORDER BY severity = 'critical' DESC, opened_at DESC"))?;
        statement.query_map([], from_row)?.collect::<Result<Vec<_>, _>>()?
    };
    transaction.commit()?;
    Ok(alerts)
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
    use std::collections::BTreeMap;

    use hestia_core::{MetricKey, ProviderInfo, ProviderKind, Resource, ResourceId, ResourceKind};
    use hestia_proto::ProviderSnapshot;

    use super::*;

    fn lab(health: Health, cpu: f64) -> Snapshot {
        let id = ResourceId::new("pve", "vm/101");
        let info = ProviderInfo { id: "pve".to_owned(), kind: ProviderKind::Compute, label: "Proxmox".to_owned(), adapter: "mock".to_owned(), brand: None };
        let resource = Resource { id: id.clone(), parent: None, kind: ResourceKind::Vm, name: "k3s-01".to_owned(), health, properties: BTreeMap::new() };
        let metric = Metric { resource: id, key: MetricKey("cpu".to_owned()), label: "CPU".to_owned(), value: cpu, unit: Unit::Percent, max: None };
        let provider = ProviderSnapshot { info, health: Health::Healthy, error: None, resources: vec![resource], metrics: vec![metric] };
        Snapshot { providers: vec![provider], ..Snapshot::default() }
    }

    #[test]
    fn a_problem_opens_once_and_resolves_when_it_ends() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        let open = evaluate(&store, &lab(Health::Down, 20.0), 1)?;
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].title, "k3s-01 is down");
        assert_eq!(evaluate(&store, &lab(Health::Down, 20.0), 2)?, open);
        assert_eq!(evaluate(&store, &lab(Health::Healthy, 20.0), 3)?.len(), 0);
        Ok(())
    }

    #[test]
    fn a_reading_warns_then_turns_critical_and_asks_again() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        let warned = evaluate(&store, &lab(Health::Healthy, 91.0), 1)?;
        assert_eq!(warned[0].severity, Severity::Warning);
        store.lock().execute("UPDATE alert SET acknowledged = 1", [])?;
        let worse = evaluate(&store, &lab(Health::Healthy, 97.0), 2)?;
        assert_eq!((worse[0].severity, worse[0].acknowledged), (Severity::Critical, false));
        Ok(())
    }

    #[test]
    fn calm_readings_raise_nothing() {
        assert_eq!(problems(&lab(Health::Stopped, 50.0)).len(), 0);
    }
}
