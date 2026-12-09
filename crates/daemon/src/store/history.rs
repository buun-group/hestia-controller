//! The metric history: one poll's readings written, thinned to a minute's grain, kept for a week, and read back for a
//! chart. Every API call waits on the same database connection, so a write holds it briefly and old history is
//! dropped through the `at` index every [`PRUNE_MS`], never by scanning the table on every poll. Part of `store.rs`.

use std::collections::HashMap;
use std::sync::PoisonError;

use hestia_core::{Metric, ResourceId};
use rusqlite::params;

use super::{Store, to_sql_ms};
use crate::error::DaemonError;

/// How long metric history is kept, in milliseconds (seven days).
const HISTORY_MS: u64 = 7 * 24 * 60 * 60 * 1000;
/// The closest two kept samples of one reading may be, in milliseconds. Polls run every few seconds, but a chart needs
/// no more than a minute's grain, and a reporter sends once a minute anyway.
const SAMPLE_MS: u64 = 60 * 1000;
/// How often history older than [`HISTORY_MS`] is dropped, in milliseconds.
const PRUNE_MS: u64 = 15 * 60 * 1000;

/// What `record_metrics` remembers between polls.
#[derive(Default)]
pub(super) struct Sampling {
    /// When each `(resource, key)` was last written.
    written: HashMap<(String, String), u64>,
    /// When history older than [`HISTORY_MS`] was last dropped.
    pruned: u64,
}

impl Store {
    /// Keeps one poll's readings, at most one per reading per [`SAMPLE_MS`], and every [`PRUNE_MS`] drops history
    /// older than seven days.
    ///
    /// # Errors
    /// When the write fails.
    pub fn record_metrics(&self, at: u64, metrics: &[Metric]) -> Result<(), DaemonError> {
        let (due, prune) = {
            let mut sampling = self.sampling.lock().unwrap_or_else(PoisonError::into_inner);
            let due: Vec<&Metric> = metrics
                .iter()
                .filter(|metric| {
                    let last = sampling.written.entry((metric.resource.as_str().to_owned(), metric.key.0.clone())).or_insert(0);
                    let keep = at.saturating_sub(*last) >= SAMPLE_MS;
                    if keep {
                        *last = at;
                    }
                    keep
                })
                .collect();
            let prune = at.saturating_sub(sampling.pruned) >= PRUNE_MS;
            if prune {
                sampling.pruned = at;
                sampling.written.retain(|_, last| at.saturating_sub(*last) < HISTORY_MS);
            }
            (due, prune)
        };
        if due.is_empty() && !prune {
            return Ok(());
        }
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        {
            let mut insert = transaction.prepare_cached("INSERT INTO metric_sample (at, resource, key, value) VALUES (?1, ?2, ?3, ?4)")?;
            for metric in due {
                insert.execute(params![to_sql_ms(at), metric.resource.as_str(), metric.key.0, metric.value])?;
            }
        }
        if prune {
            transaction.execute("DELETE FROM metric_sample WHERE at < ?1", [to_sql_ms(at.saturating_sub(HISTORY_MS))])?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// One metric's samples for a resource since `since`, oldest first, at most `limit` evenly spread.
    ///
    /// # Errors
    /// When the read fails.
    pub fn metric_history(&self, resource: &ResourceId, key: &str, since: u64, limit: usize) -> Result<Vec<(u64, f64)>, DaemonError> {
        let connection = self.lock();
        let mut statement = connection.prepare("SELECT at, value FROM metric_sample WHERE resource = ?1 AND key = ?2 AND at >= ?3 ORDER BY at")?;
        let rows = statement.query_map(params![resource.as_str(), key, to_sql_ms(since)], |row| {
            Ok((u64::try_from(row.get::<_, i64>(0)?).unwrap_or_default(), row.get::<_, f64>(1)?))
        })?;
        let all = rows.collect::<Result<Vec<_>, _>>()?;
        let step = all.len().div_ceil(limit.max(1)).max(1);
        Ok(all.into_iter().step_by(step).collect())
    }
}

#[cfg(test)]
mod tests {
    use hestia_core::{MetricKey, Unit};

    use super::*;

    fn reading(value: f64) -> Metric {
        Metric { resource: ResourceId::new("lab", "host"), key: MetricKey("cpu".to_owned()), label: String::new(), value, unit: Unit::Percent, max: None }
    }

    fn kept(store: &Store) -> Result<i64, DaemonError> {
        Ok(store.lock().query_row("SELECT COUNT(*) FROM metric_sample", [], |row| row.get(0))?)
    }

    #[test]
    fn a_reading_is_kept_at_most_once_a_minute() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        let start = HISTORY_MS * 2;
        for poll in 0..12 {
            store.record_metrics(start + poll * 5_000, &[reading(1.0)])?;
        }
        assert_eq!(kept(&store)?, 1, "twelve polls five seconds apart keep one sample");
        store.record_metrics(start + SAMPLE_MS, &[reading(2.0)])?;
        assert_eq!(kept(&store)?, 2);
        Ok(())
    }

    #[test]
    fn history_older_than_a_week_is_dropped_on_the_next_prune() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        let start = HISTORY_MS * 2;
        store.record_metrics(start, &[reading(1.0)])?;
        store.record_metrics(start + HISTORY_MS + PRUNE_MS, &[reading(2.0)])?;
        assert_eq!(kept(&store)?, 1, "the week-old sample is gone, the new one kept");
        Ok(())
    }

    #[test]
    fn pruning_uses_the_time_index() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        let plan: String = store.lock().query_row("EXPLAIN QUERY PLAN DELETE FROM metric_sample WHERE at < 1", [], |row| row.get(3))?;
        assert!(plan.contains("metric_sample_by_at"), "pruning must not scan the whole table: {plan}");
        Ok(())
    }
}
