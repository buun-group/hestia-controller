//! The agents the owner allowed in (Claude, or any MCP client), each with its own token. Only a token's SHA-256 is
//! kept, so a copy of the database lets nobody in; the token itself is shown to the owner once, when made.

use std::fmt::Write as _;

use hestia_proto::AgentInfo;
use rusqlite::{OptionalExtension, params};

use crate::error::DaemonError;
use crate::poller;
use crate::store::{Store, from_sql_ms, to_sql_ms};
use crate::token;

/// What every agent token starts with, so one pasted in the wrong place is recognisable.
pub const TOKEN_PREFIX: &str = "hst_";
/// The longest agent name, so the audit log stays readable.
pub const MAX_NAME: usize = 60;
/// Writes `last_used_at` at most this often per agent, in milliseconds, so a busy agent does not write on every call.
const TOUCH_EVERY_MS: u64 = 60_000;

/// An agent that presented a valid token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agent {
    /// Its id.
    pub id: i64,
    /// Its name.
    pub name: String,
}

impl Agent {
    /// How it shows in the audit log: `agent: Claude on my laptop`.
    pub fn actor(&self) -> String {
        format!("agent: {}", self.name)
    }
}

/// The SHA-256 of a token, as hex.
fn hash(token: &str) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, token.as_bytes());
    digest.as_ref().iter().fold(String::with_capacity(64), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// Makes an agent named `name` and answers it with its token, which is never stored.
///
/// # Errors
/// When the name is empty or too long, no random bytes are available, or the write fails.
pub fn create(store: &Store, name: &str) -> Result<(AgentInfo, String), DaemonError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return Err(DaemonError::Invalid(format!("an agent's name must be 1 to {MAX_NAME} characters, such as \"Claude on my laptop\".")));
    }
    let token = format!("{TOKEN_PREFIX}{}", token::generate()?);
    let created_at = poller::now_ms();
    let connection = store.lock();
    connection.execute("INSERT INTO agent (name, token_hash, created_at) VALUES (?1, ?2, ?3)", params![name, hash(&token), to_sql_ms(created_at)])?;
    let info = AgentInfo { id: connection.last_insert_rowid(), name: name.to_owned(), created_at, last_used_at: 0 };
    Ok((info, token))
}

/// Every agent not revoked, oldest first.
///
/// # Errors
/// When the read fails.
pub fn list(store: &Store) -> Result<Vec<AgentInfo>, DaemonError> {
    let connection = store.lock();
    let mut statement = connection.prepare("SELECT id, name, created_at, last_used_at FROM agent WHERE revoked = 0 ORDER BY id")?;
    let rows = statement.query_map([], |row| {
        Ok(AgentInfo { id: row.get(0)?, name: row.get(1)?, created_at: from_sql_ms(row.get(2)?), last_used_at: from_sql_ms(row.get(3)?) })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

/// Revokes an agent. Answers false when there was none to revoke.
///
/// # Errors
/// When the write fails.
pub fn revoke(store: &Store, id: i64) -> Result<bool, DaemonError> {
    Ok(store.lock().execute("UPDATE agent SET revoked = 1 WHERE id = ?1 AND revoked = 0", [id])? > 0)
}

/// The agent a presented token belongs to, if it is valid and not revoked; notes when it was last used.
///
/// # Errors
/// When the read fails.
pub fn authenticate(store: &Store, presented: &str) -> Result<Option<Agent>, DaemonError> {
    if !presented.starts_with(TOKEN_PREFIX) {
        return Ok(None);
    }
    let connection = store.lock();
    let found = connection
        .query_row("SELECT id, name, last_used_at FROM agent WHERE token_hash = ?1 AND revoked = 0", [hash(presented)], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?, from_sql_ms(row.get(2)?)))
        })
        .optional()?;
    let Some((id, name, last_used_at)) = found else { return Ok(None) };
    let now = poller::now_ms();
    if now.saturating_sub(last_used_at) > TOUCH_EVERY_MS {
        connection.execute("UPDATE agent SET last_used_at = ?1 WHERE id = ?2", params![to_sql_ms(now), id])?;
    }
    Ok(Some(Agent { id, name }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_lets_its_agent_in_until_it_is_revoked() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        let (info, token) = create(&store, "Claude")?;
        assert!(token.starts_with(TOKEN_PREFIX));
        assert_eq!(authenticate(&store, &token)?.map(|agent| agent.name), Some("Claude".to_owned()));
        assert_eq!(authenticate(&store, "hst_wrong")?, None);
        assert!(revoke(&store, info.id)?);
        assert_eq!(authenticate(&store, &token)?, None);
        assert_eq!(list(&store)?.len(), 0);
        Ok(())
    }

    #[test]
    fn the_token_itself_is_never_stored() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        let (_, token) = create(&store, "Claude")?;
        let kept: String = store.lock().query_row("SELECT token_hash FROM agent", [], |row| row.get(0))?;
        assert_ne!(kept, token);
        assert_eq!(kept, hash(&token));
        Ok(())
    }

    #[test]
    fn a_blank_name_is_refused() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        assert!(matches!(create(&store, "   "), Err(DaemonError::Invalid(_))));
        Ok(())
    }
}
