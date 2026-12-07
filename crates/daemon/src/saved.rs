//! The `connection` table: devices added in the app, without their keys (those are in `secrets.rs`). Calls block.

use hestia_proto::{ConnectionInfo, ConnectionSource};
use rusqlite::{OptionalExtension, params};

use crate::error::DaemonError;
use crate::store::{Store, from_sql_ms, to_sql_ms};

/// Every connection added in the app, oldest first.
///
/// # Errors
/// When the read fails.
pub fn list(store: &Store) -> Result<Vec<ConnectionInfo>, DaemonError> {
    let connection = store.lock();
    let mut statement = connection.prepare("SELECT id, adapter, label, url, account, fingerprint, created_at, via FROM connection ORDER BY created_at, id")?;
    let rows = statement.query_map([], row)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

/// The connection with id `id`.
///
/// # Errors
/// When the read fails.
pub fn get(store: &Store, id: &str) -> Result<Option<ConnectionInfo>, DaemonError> {
    let connection = store.lock();
    Ok(connection.query_row("SELECT id, adapter, label, url, account, fingerprint, created_at, via FROM connection WHERE id = ?1", [id], row).optional()?)
}

/// Keeps a new connection.
///
/// # Errors
/// When the write fails, such as when the id is taken.
pub fn insert(store: &Store, info: &ConnectionInfo) -> Result<(), DaemonError> {
    store.lock().execute(
        "INSERT INTO connection (id, adapter, label, url, account, fingerprint, created_at, via) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![info.id, info.adapter, info.label, info.url, info.account, info.fingerprint, to_sql_ms(info.created_at), info.via],
    )?;
    Ok(())
}

/// Pins a new certificate for connection `id`.
///
/// # Errors
/// When the write fails.
pub fn set_fingerprint(store: &Store, id: &str, fingerprint: &str) -> Result<(), DaemonError> {
    store.lock().execute("UPDATE connection SET fingerprint = ?2 WHERE id = ?1", params![id, fingerprint])?;
    Ok(())
}

/// Names connection `id` `label`.
///
/// # Errors
/// When the write fails.
pub fn set_label(store: &Store, id: &str, label: &str) -> Result<(), DaemonError> {
    store.lock().execute("UPDATE connection SET label = ?2 WHERE id = ?1", params![id, label])?;
    Ok(())
}

/// Forgets connection `id`; answers whether there was one.
///
/// # Errors
/// When the write fails.
pub fn delete(store: &Store, id: &str) -> Result<bool, DaemonError> {
    Ok(store.lock().execute("DELETE FROM connection WHERE id = ?1", [id])? > 0)
}

fn row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ConnectionInfo> {
    Ok(ConnectionInfo {
        id: row.get(0)?,
        adapter: row.get(1)?,
        label: row.get(2)?,
        url: Some(row.get(3)?),
        account: row.get(4)?,
        fingerprint: row.get(5)?,
        source: ConnectionSource::App,
        created_at: from_sql_ms(row.get(6)?),
        icon: None,
        via: row.get(7)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_connection_is_kept_repinned_and_forgotten() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        let info = ConnectionInfo {
            id: "pve".to_owned(),
            adapter: "proxmox".to_owned(),
            label: "Proxmox".to_owned(),
            url: Some("https://pve.lan:8006".to_owned()),
            account: Some("hestia@pve!controller".to_owned()),
            fingerprint: Some("AA".to_owned()),
            source: ConnectionSource::App,
            created_at: 1,
            icon: None,
            via: None,
        };
        insert(&store, &info)?;
        assert!(insert(&store, &info).is_err());
        set_fingerprint(&store, "pve", "BB")?;
        assert_eq!(get(&store, "pve")?.and_then(|saved| saved.fingerprint).as_deref(), Some("BB"));
        assert!(delete(&store, "pve")?);
        assert_eq!(list(&store)?.len(), 0);
        Ok(())
    }
}
