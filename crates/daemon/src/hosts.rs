//! The `shell` table: SSH logins saved in the app, without their secrets (those are in `secrets.rs`, under
//! [`secret_id`]). Calls block.

use hestia_proto::{LoginKind, ShellInfo};
use rusqlite::{OptionalExtension, params};

use crate::error::DaemonError;
use crate::store::{Store, from_sql_ms, serde_resource, to_sql_ms};

const COLUMNS: &str = "id, label, host, port, user, login, fingerprint, resource, public_key, created_at, through";

/// The name a login's secret is kept under in `secrets.json`, apart from connection keys.
#[must_use]
pub fn secret_id(id: &str) -> String {
    format!("shell:{id}")
}

/// Every saved login, oldest first.
///
/// # Errors
/// When the read fails.
pub fn list(store: &Store) -> Result<Vec<ShellInfo>, DaemonError> {
    let connection = store.lock();
    let mut statement = connection.prepare(&format!("SELECT {COLUMNS} FROM shell ORDER BY created_at, id"))?;
    let rows = statement.query_map([], row)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

/// The login with id `id`.
///
/// # Errors
/// When the read fails.
pub fn get(store: &Store, id: &str) -> Result<Option<ShellInfo>, DaemonError> {
    Ok(store.lock().query_row(&format!("SELECT {COLUMNS} FROM shell WHERE id = ?1"), [id], row).optional()?)
}

/// Keeps a new login.
///
/// # Errors
/// When the write fails, such as when the id is taken.
pub fn insert(store: &Store, info: &ShellInfo) -> Result<(), DaemonError> {
    store.lock().execute(
        &format!("INSERT INTO shell ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)"),
        params![
            info.id,
            info.label,
            info.host,
            info.port,
            info.user,
            login_text(info.login),
            info.fingerprint,
            info.resource.as_ref().map(ToString::to_string),
            info.public_key,
            to_sql_ms(info.created_at),
            info.through
        ],
    )?;
    Ok(())
}

/// Forgets login `id`; answers whether there was one.
///
/// # Errors
/// When the write fails.
pub fn delete(store: &Store, id: &str) -> Result<bool, DaemonError> {
    Ok(store.lock().execute("DELETE FROM shell WHERE id = ?1", [id])? > 0)
}

fn login_text(login: LoginKind) -> &'static str {
    match login {
        LoginKind::Key => "key",
        LoginKind::Password => "password",
    }
}

fn row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ShellInfo> {
    let login: String = row.get(5)?;
    let resource: Option<String> = row.get(7)?;
    Ok(ShellInfo {
        id: row.get(0)?,
        label: row.get(1)?,
        host: row.get(2)?,
        port: row.get(3)?,
        user: row.get(4)?,
        login: if login == "password" { LoginKind::Password } else { LoginKind::Key },
        fingerprint: row.get(6)?,
        resource: resource.as_deref().map(serde_resource),
        public_key: row.get(8)?,
        created_at: from_sql_ms(row.get(9)?),
        icon: None,
        through: row.get(10)?,
    })
}

#[cfg(test)]
mod tests {
    use hestia_core::ResourceId;

    use super::*;

    #[test]
    fn a_login_is_kept_read_back_and_forgotten() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        let info = ShellInfo {
            id: "docker-01".to_owned(),
            label: "docker-01".to_owned(),
            host: "10.0.30.5".to_owned(),
            port: 22,
            user: "root".to_owned(),
            login: LoginKind::Key,
            fingerprint: "SHA256:abc".to_owned(),
            resource: Some(ResourceId::new("pve", "vm/101")),
            public_key: Some("ssh-ed25519 AAAA hestia".to_owned()),
            created_at: 1,
            icon: None,
            through: Some("desk".to_owned()),
        };
        insert(&store, &info)?;
        assert!(insert(&store, &info).is_err());
        assert_eq!(get(&store, "docker-01")?, Some(info));
        assert!(delete(&store, "docker-01")?);
        assert_eq!(list(&store)?, vec![]);
        assert_eq!(secret_id("docker-01"), "shell:docker-01");
        Ok(())
    }
}
