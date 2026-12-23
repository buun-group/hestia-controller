//! The terminal's owner routes beyond the shell itself. The terminal lock: while on, every terminal open must carry
//! the owner's reveal code, checked like a reveal (wrong tries count toward the same lock, every answer is audited);
//! turning it on or off takes the code too, so someone at an unlocked window cannot simply switch it off. Quick
//! commands: lines the owner saves once and the terminal's menu types in one click. They are kept as typed, so they
//! must never hold a secret.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use hestia_core::ResourceId;
use hestia_proto::{
    QUICK_COMMAND_MAX, QUICK_LABEL_MAX, QuickCommand, QuickRequest, QuickResponse, TERMINAL_CODE, TerminalLock, TerminalLockRequest, valid_icon,
};
use rusqlite::{OptionalExtension, params};

use crate::api::{ApiError, AppState, blocking};
use crate::error::DaemonError;
use crate::store::{Store, from_sql_ms, to_sql_ms};
use crate::{connections, poller, reveal};

/// The resource the lock's audit rows name.
const LOCK_PROVIDER: &str = "settings";
const LOCK_ID: &str = "terminal-lock";
/// The provider a quick command's id is made under, when its name makes no id.
const QUICK_KIND: &str = "quick";

/// True while terminals ask for the code.
///
/// # Errors
/// When the read fails.
pub fn locked(store: &Store) -> Result<bool, DaemonError> {
    let found: Option<i64> = store.lock().query_row("SELECT locked FROM terminal_lock WHERE id = 1", [], |row| row.get(0)).optional()?;
    Ok(found.is_some_and(|value| value != 0))
}

fn set_locked(store: &Store, on: bool) -> Result<(), DaemonError> {
    store
        .lock()
        .execute("INSERT INTO terminal_lock (id, locked) VALUES (1, ?1) ON CONFLICT(id) DO UPDATE SET locked = excluded.locked", params![i64::from(on)])?;
    Ok(())
}

/// Lets a terminal open, or answers why not: with the lock on, the request must carry the right code. `what` names
/// the terminal for the audit row.
///
/// # Errors
/// `423 Locked` when the code is missing or wrong, saying why.
pub async fn admit(state: &AppState, headers: &HeaderMap, what: &str) -> Result<(), ApiError> {
    let store = state.store.clone();
    if !blocking(move || locked(&store)).await? {
        return Ok(());
    }
    // Spelled out here for its own words; `reveal::require` is the same rule.
    let code = headers.get(TERMINAL_CODE).and_then(|value| value.to_str().ok()).unwrap_or_default();
    if code.is_empty() {
        return Err(ApiError(StatusCode::LOCKED, "terminals are locked: enter the reveal code to open one.".to_owned()));
    }
    if let Err(refused) = reveal::check(state, code) {
        reveal::audit(state, headers, ResourceId::new(LOCK_PROVIDER, LOCK_ID), false, format!("Refused to unlock a terminal on {what}: {}", refused.1)).await;
        // Still locked: the window keeps its prompt open and shows why.
        return Err(ApiError(StatusCode::LOCKED, refused.1));
    }
    Ok(())
}

/// Lets a change the owner confirmed go ahead. With the lock on it takes the reveal code too, since the API token alone
/// is in reach of any program that runs as the owner. `what` is what it does, such as `run Reboot on pve:qemu/101`.
///
/// # Errors
/// `423 Locked` when the lock is on and the code is missing or wrong, saying why.
pub async fn admit_change(state: &AppState, headers: &HeaderMap, code: Option<&str>, what: &str) -> Result<(), ApiError> {
    let store = state.store.clone();
    if !blocking(move || locked(&store)).await? {
        return Ok(());
    }
    reveal::require(state, headers, code, &ResourceId::new(LOCK_PROVIDER, LOCK_ID), what).await
}

/// `GET /v1/terminal/lock`.
pub async fn lock_status(State(state): State<AppState>) -> Result<Json<TerminalLock>, ApiError> {
    let store = state.store.clone();
    Ok(Json(TerminalLock { locked: blocking(move || locked(&store)).await? }))
}

/// `PUT /v1/terminal/lock`: turns the lock on or off, for the reveal code.
pub async fn set_lock(State(state): State<AppState>, headers: HeaderMap, Json(request): Json<TerminalLockRequest>) -> Result<Json<TerminalLock>, ApiError> {
    let resource = ResourceId::new(LOCK_PROVIDER, LOCK_ID);
    if let Err(refused) = reveal::check(&state, &request.code) {
        reveal::audit(&state, &headers, resource, false, format!("Refused to change the terminal lock: {}", refused.1)).await;
        return Err(refused);
    }
    let (store, on) = (state.store.clone(), request.locked);
    blocking(move || set_locked(&store, on)).await?;
    let message = if on { "Locked terminals behind the reveal code." } else { "Unlocked terminals." };
    reveal::audit(&state, &headers, resource, true, message.to_owned()).await;
    Ok(Json(TerminalLock { locked: on }))
}

fn row(row: &rusqlite::Row<'_>) -> rusqlite::Result<QuickCommand> {
    Ok(QuickCommand { id: row.get(0)?, label: row.get(1)?, command: row.get(2)?, icon: row.get(3)?, created_at: from_sql_ms(row.get(4)?) })
}

/// Every quick command, oldest first.
///
/// # Errors
/// When the read fails.
pub fn all(store: &Store) -> Result<Vec<QuickCommand>, DaemonError> {
    let connection = store.lock();
    let mut statement = connection.prepare("SELECT id, label, command, icon, created_at FROM quick_command ORDER BY created_at, id")?;
    let rows = statement.query_map([], row)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

/// `GET /v1/quick`.
pub async fn list(State(state): State<AppState>) -> Result<Json<QuickResponse>, ApiError> {
    let store = state.store.clone();
    Ok(Json(QuickResponse { commands: blocking(move || all(&store)).await? }))
}

/// `POST /v1/quick`: keeps a quick command.
pub async fn add(State(state): State<AppState>, Json(request): Json<QuickRequest>) -> Result<Json<QuickCommand>, ApiError> {
    let bad = |reason: String| ApiError(StatusCode::BAD_REQUEST, reason);
    let label = request.label.trim();
    if label.is_empty() || label.chars().count() > QUICK_LABEL_MAX {
        return Err(bad(format!("a quick command's name must be 1 to {QUICK_LABEL_MAX} characters.")));
    }
    let command = request.command.trim_end();
    if command.trim().is_empty() || command.len() > QUICK_COMMAND_MAX {
        return Err(bad(format!("the command must be 1 to {QUICK_COMMAND_MAX} characters.")));
    }
    if let Some(icon) = request.icon.as_deref()
        && !valid_icon(icon)
    {
        return Err(bad(format!("{icon:?} is not an icon Hestia knows.")));
    }
    let store = state.store.clone();
    let taken: Vec<String> = blocking(move || all(&store)).await?.into_iter().map(|command| command.id).collect();
    let quick = QuickCommand {
        id: connections::unique_id(label, QUICK_KIND, &taken),
        label: label.to_owned(),
        command: command.to_owned(),
        icon: request.icon.clone(),
        created_at: poller::now_ms(),
    };
    let (store, kept) = (state.store.clone(), quick.clone());
    blocking(move || {
        store.lock().execute(
            "INSERT INTO quick_command (id, label, command, icon, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![kept.id, kept.label, kept.command, kept.icon, to_sql_ms(kept.created_at)],
        )?;
        Ok(())
    })
    .await?;
    Ok(Json(quick))
}

/// `DELETE /v1/quick/{id}`.
pub async fn remove(State(state): State<AppState>, Path(id): Path<String>) -> Result<StatusCode, ApiError> {
    let (store, row_id) = (state.store.clone(), id.clone());
    let gone = blocking(move || Ok(store.lock().execute("DELETE FROM quick_command WHERE id = ?1", [row_id])? > 0)).await?;
    if gone { Ok(StatusCode::NO_CONTENT) } else { Err(ApiError(StatusCode::NOT_FOUND, format!("there is no quick command {id}."))) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lock_is_off_until_turned_on() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        assert!(!locked(&store)?);
        set_locked(&store, true)?;
        assert!(locked(&store)?);
        set_locked(&store, false)?;
        assert!(!locked(&store)?);
        Ok(())
    }
}
