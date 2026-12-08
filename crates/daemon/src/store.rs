//! The daemon's SQLite database: the audit log, the metric history, and the tables for agents, approvals,
//! connections and SSH logins. Owns the disk and nothing else. Calls block, so
//! async code runs them on `spawn_blocking`.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use hestia_core::{ActionId, Metric, ResourceId};
use hestia_proto::AuditEntry;
use rusqlite::{Connection, params};

use crate::error::DaemonError;

/// The database file's name inside the storage directory.
pub const DB_FILE: &str = "hestia.db";
/// How long metric history is kept, in milliseconds (seven days).
const HISTORY_MS: u64 = 7 * 24 * 60 * 60 * 1000;
/// The most audit entries one request may ask for.
pub const MAX_AUDIT: u32 = 500;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS audit (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    at INTEGER NOT NULL,
    actor TEXT NOT NULL,
    resource TEXT NOT NULL,
    action TEXT NOT NULL,
    ok INTEGER NOT NULL,
    message TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS metric_sample (
    at INTEGER NOT NULL,
    resource TEXT NOT NULL,
    key TEXT NOT NULL,
    value REAL NOT NULL
);
CREATE INDEX IF NOT EXISTS metric_sample_by_resource ON metric_sample (resource, key, at);
CREATE TABLE IF NOT EXISTS agent (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    created_at INTEGER NOT NULL,
    last_used_at INTEGER NOT NULL DEFAULT 0,
    revoked INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS approval (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    agent TEXT NOT NULL,
    resource TEXT NOT NULL,
    resource_name TEXT NOT NULL,
    action TEXT NOT NULL,
    label TEXT NOT NULL,
    description TEXT NOT NULL,
    reason TEXT NOT NULL,
    requested_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    status TEXT NOT NULL,
    ok INTEGER,
    outcome TEXT
);
CREATE TABLE IF NOT EXISTS connection (
    id TEXT PRIMARY KEY,
    adapter TEXT NOT NULL,
    label TEXT NOT NULL,
    url TEXT NOT NULL,
    account TEXT,
    fingerprint TEXT,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS shell (
    id TEXT PRIMARY KEY,
    label TEXT NOT NULL,
    host TEXT NOT NULL,
    port INTEGER NOT NULL,
    user TEXT NOT NULL,
    login TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    resource TEXT,
    public_key TEXT,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS credential (
    id TEXT PRIMARY KEY,
    label TEXT NOT NULL,
    user TEXT,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS icon (
    target TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS alert (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    subject TEXT NOT NULL,
    resource TEXT,
    severity TEXT NOT NULL,
    title TEXT NOT NULL,
    detail TEXT NOT NULL,
    opened_at INTEGER NOT NULL,
    resolved_at INTEGER,
    acknowledged INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS alert_open ON alert (resolved_at, subject);
CREATE TABLE IF NOT EXISTS dashboard (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    source TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS notify_channel (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    label TEXT NOT NULL,
    host TEXT NOT NULL,
    level TEXT NOT NULL,
    resolved INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    last_sent_at INTEGER,
    last_error TEXT
);
CREATE TABLE IF NOT EXISTS quick_command (
    id TEXT PRIMARY KEY,
    label TEXT NOT NULL,
    command TEXT NOT NULL,
    icon TEXT,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS gateway_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    url TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS gateway_device (
    key TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS link (
    key TEXT PRIMARY KEY,
    connection TEXT NOT NULL UNIQUE,
    created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS terminal_lock (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    locked INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS fleet_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    settings TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS github_account (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    login TEXT NOT NULL,
    orgs TEXT NOT NULL,
    linked_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS fleet_environment (
    repo TEXT PRIMARY KEY,
    setup TEXT NOT NULL,
    env_keys TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS agent_run (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    provider TEXT NOT NULL,
    repo TEXT NOT NULL,
    branch TEXT NOT NULL,
    task TEXT NOT NULL,
    requested_by TEXT NOT NULL,
    status TEXT NOT NULL,
    started_at INTEGER NOT NULL,
    finished_at INTEGER,
    exit_code INTEGER,
    pushed INTEGER NOT NULL DEFAULT 0,
    commits INTEGER NOT NULL DEFAULT 0,
    report TEXT,
    interactive INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS agent_run_status ON agent_run (status);
";

/// One audit line to write.
pub struct NewAudit<'a> {
    /// When, in Unix milliseconds.
    pub at: u64,
    /// Who.
    pub actor: &'a str,
    /// The resource acted on.
    pub resource: &'a ResourceId,
    /// The action run.
    pub action: &'a ActionId,
    /// Whether it worked.
    pub ok: bool,
    /// What happened.
    pub message: &'a str,
}

/// Columns added after a table first shipped: table, column, type. Each is added to a database that lacks it.
const ADDED_COLUMNS: [(&str, &str, &str); 4] =
    [("approval", "payload", "TEXT"), ("agent_run", "interactive", "INTEGER NOT NULL DEFAULT 0"), ("connection", "via", "TEXT"), ("shell", "through", "TEXT")];

/// Brings an older database up to the current schema.
fn migrate(connection: &Connection) -> Result<(), DaemonError> {
    for (table, column, kind) in ADDED_COLUMNS {
        let mut columns = connection.prepare(&format!("SELECT name FROM pragma_table_info('{table}')"))?;
        let present = columns.query_map([], |row| row.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
        if !present.iter().any(|name| name == column) {
            connection.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {kind};"))?;
        }
    }
    Ok(())
}

/// A handle to the database, cheap to clone.
#[derive(Clone)]
pub struct Store {
    connection: Arc<Mutex<Connection>>,
}

impl Store {
    /// Opens (or creates) the database in `dir`.
    ///
    /// # Errors
    /// When the file cannot be opened or the schema cannot be applied.
    pub fn open(dir: &Path) -> Result<Self, DaemonError> {
        Self::from_connection(Connection::open(dir.join(DB_FILE))?)
    }

    /// An in-memory database, for tests.
    ///
    /// # Errors
    /// When SQLite cannot start.
    #[cfg(test)]
    pub fn in_memory() -> Result<Self, DaemonError> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    fn from_connection(connection: Connection) -> Result<Self, DaemonError> {
        connection.execute_batch("PRAGMA journal_mode = WAL;")?;
        connection.execute_batch(SCHEMA)?;
        migrate(&connection)?;
        Ok(Self { connection: Arc::new(Mutex::new(connection)) })
    }

    /// The connection, for the modules that own a table (`agents.rs`, `approvals.rs`). Calls block.
    pub(crate) fn lock(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.connection.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes one audit line and answers its id.
    ///
    /// # Errors
    /// When the write fails.
    pub fn record_audit(&self, entry: &NewAudit<'_>) -> Result<i64, DaemonError> {
        let connection = self.lock();
        connection.execute(
            "INSERT INTO audit (at, actor, resource, action, ok, message) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![to_sql_ms(entry.at), entry.actor, entry.resource.as_str(), entry.action.0, entry.ok, entry.message],
        )?;
        Ok(connection.last_insert_rowid())
    }

    /// The newest audit lines, newest first, at most `limit` (capped at [`MAX_AUDIT`]).
    ///
    /// # Errors
    /// When the read fails.
    pub fn recent_audit(&self, limit: u32) -> Result<Vec<AuditEntry>, DaemonError> {
        let connection = self.lock();
        let mut statement = connection.prepare("SELECT id, at, actor, resource, action, ok, message FROM audit ORDER BY id DESC LIMIT ?1")?;
        let rows = statement.query_map([limit.min(MAX_AUDIT)], |row| {
            Ok(AuditEntry {
                id: row.get(0)?,
                at: u64::try_from(row.get::<_, i64>(1)?).unwrap_or_default(),
                actor: row.get(2)?,
                resource: serde_resource(&row.get::<_, String>(3)?),
                action: ActionId(row.get(4)?),
                ok: row.get(5)?,
                message: row.get(6)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Keeps one poll's readings and drops history older than seven days.
    ///
    /// # Errors
    /// When the write fails.
    pub fn record_metrics(&self, at: u64, metrics: &[Metric]) -> Result<(), DaemonError> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        {
            let mut insert = transaction.prepare_cached("INSERT INTO metric_sample (at, resource, key, value) VALUES (?1, ?2, ?3, ?4)")?;
            for metric in metrics {
                insert.execute(params![to_sql_ms(at), metric.resource.as_str(), metric.key.0, metric.value])?;
            }
        }
        transaction.execute("DELETE FROM metric_sample WHERE at < ?1", [to_sql_ms(at.saturating_sub(HISTORY_MS))])?;
        transaction.commit()?;
        Ok(())
    }
}

impl Store {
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

/// A Unix-millisecond time as SQLite's signed integer.
pub(crate) fn to_sql_ms(at: u64) -> i64 {
    i64::try_from(at).unwrap_or(i64::MAX)
}

/// A Unix-millisecond time read back from SQLite.
pub(crate) fn from_sql_ms(at: i64) -> u64 {
    u64::try_from(at).unwrap_or_default()
}

/// A resource id read back from the database, which only ever holds ids the daemon wrote.
pub(crate) fn serde_resource(text: &str) -> ResourceId {
    let (provider, local) = text.split_once(ResourceId::SEPARATOR).unwrap_or((text, ""));
    ResourceId::new(provider, local)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_lines_come_back_newest_first() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        let resource = ResourceId::new("lab", "vm/101");
        for (at, action) in [(1, "start"), (2, "shutdown")] {
            let action = ActionId(action.to_owned());
            store.record_audit(&NewAudit { at, actor: "tester", resource: &resource, action: &action, ok: true, message: "done" })?;
        }
        let entries = store.recent_audit(10)?;
        assert_eq!(entries.iter().map(|entry| entry.action.0.as_str()).collect::<Vec<_>>(), ["shutdown", "start"]);
        assert_eq!(entries.first().map(|entry| entry.resource.clone()), Some(resource));
        Ok(())
    }
}
