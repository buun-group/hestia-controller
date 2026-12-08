//! Links: a reporter's machine whose own SSH server the daemon reaches through the gateway, for a machine with no port
//! open to the daemon. The `link` table keeps each linked machine's Noise key with its reporter connection, apart from
//! paired apps (`gateway_device`): a link key never reaches the API, and an app key never opens a link.
//!
//! The owner makes a one-time link code here, with the reveal code, and runs `hestia-reporter link` with it on the
//! machine itself, so a link is only ever switched on at the machine. Every link, refusal and unlink is audited.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use hestia_core::{ActionId, ResourceId};
use hestia_proto::{LinkCode, LinkStatus, TERMINAL_CODE};
use rusqlite::{OptionalExtension, params};

use super::{CODE_LIFE, Gateway, Pending};
use crate::api::{ApiError, AppState, blocking};
use crate::error::DaemonError;
use crate::store::{NewAudit, Store, from_sql_ms, to_sql_ms};
use crate::{poller, reveal, saved};

/// The audit log's resource and action for links.
const AUDIT_PROVIDER: &str = "gateway";
const AUDIT_ID: &str = "link";
const AUDIT_ACTION: &str = "gateway.link";
/// Who the owner's requests act as.
const OWNER: &str = "owner";

/// The reporter connection linked with Noise key `key`, if it is linked.
///
/// # Errors
/// When the read fails.
pub fn linked(store: &Store, key: &str) -> Result<Option<String>, DaemonError> {
    Ok(store.lock().query_row("SELECT connection FROM link WHERE key = ?1", params![key], |row| row.get(0)).optional()?)
}

/// When `connection` was linked, if it is.
///
/// # Errors
/// When the read fails.
pub fn linked_at(store: &Store, connection: &str) -> Result<Option<u64>, DaemonError> {
    let at: Option<i64> = store.lock().query_row("SELECT created_at FROM link WHERE connection = ?1", params![connection], |row| row.get(0)).optional()?;
    Ok(at.map(from_sql_ms))
}

/// Links `connection` with Noise key `key`, in place of any key it had: linking again replaces the old machine key.
///
/// # Errors
/// When the write fails.
pub fn put(store: &Store, key: &str, connection: &str) -> Result<(), DaemonError> {
    let mut lock = store.lock();
    let transaction = lock.transaction()?;
    transaction.execute("DELETE FROM link WHERE connection = ?1 OR key = ?2", params![connection, key])?;
    transaction.execute("INSERT INTO link (key, connection, created_at) VALUES (?1, ?2, ?3)", params![key, connection, to_sql_ms(poller::now_ms())])?;
    transaction.commit()?;
    Ok(())
}

/// Unlinks `connection`; answers whether it was linked.
///
/// # Errors
/// When the write fails.
pub fn remove(store: &Store, connection: &str) -> Result<bool, DaemonError> {
    Ok(store.lock().execute("DELETE FROM link WHERE connection = ?1", params![connection])? > 0)
}

/// Opens a stream to `connection`'s SSH server through its link, for an SSH login that goes through it.
#[must_use]
pub fn through(gateway: &Gateway, connection: &str) -> hestia_ssh::Through {
    let (gateway, connection) = (gateway.clone(), connection.to_owned());
    Arc::new(move || {
        let opened = gateway.open_link(&connection);
        let connection = connection.clone();
        Box::pin(async move {
            opened.ok_or_else(|| {
                std::io::Error::other(format!(
                    "{connection} is not linked, or its reporter is not holding the link open. Link it from its page, and check the reporter runs"
                ))
            })
        })
    })
}

/// `GET /v1/connections/{id}/link`.
///
/// # Errors
/// When the read fails.
pub async fn link_status(State(state): State<AppState>, Path(id): Path<String>) -> Result<Json<LinkStatus>, ApiError> {
    let (store, row) = (state.store.clone(), id.clone());
    let linked_at = blocking(move || linked_at(&store, &row)).await?;
    Ok(Json(LinkStatus { linked: linked_at.is_some(), online: linked_at.is_some() && state.gateway.link_online(&id), linked_at }))
}

/// `POST /v1/connections/{id}/link`: a one-time code that links one reporter machine, for the reveal code.
///
/// # Errors
/// When no gateway with a client token is set up, `id` is not a reporter connection, or the reveal code is missing or
/// wrong.
pub async fn link_code(State(state): State<AppState>, Path(id): Path<String>, headers: HeaderMap) -> Result<Json<LinkCode>, ApiError> {
    if state.gateway.for_reporters().is_none() {
        return Err(ApiError(StatusCode::CONFLICT, "linking needs a gateway with its client token: set one up in Settings, Remote access.".to_owned()));
    }
    let (store, row) = (state.store.clone(), id.clone());
    let reporter = blocking(move || Ok(saved::get(&store, &row)?.is_some_and(|info| info.adapter == hestia_provider_host::REPORTER_ADAPTER))).await?;
    if !reporter {
        return Err(ApiError(StatusCode::NOT_FOUND, format!("{id} is not a machine with the monitoring install, so it has no reporter to link.")));
    }
    let code = headers.get(TERMINAL_CODE).and_then(|value| value.to_str().ok()).unwrap_or_default();
    if let Err(refused) = reveal::check(&state, code) {
        audit(&state, OWNER.to_owned(), &id, false, format!("Refused to make a link code for {id}: {}", refused.1)).await;
        return Err(refused);
    }
    let shown = hestia_link::new_code().map_err(|error| ApiError(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
    let normal = hestia_link::normalise_code(&shown).unwrap_or_default();
    let expires_at = poller::now_ms() + u64::try_from(CODE_LIFE.as_millis()).unwrap_or(u64::MAX);
    let pending = Pending { code: normal, until: std::time::Instant::now() + CODE_LIFE, tries: 0 };
    state.gateway.with(|inner| inner.link_code = Some((pending, id.clone())));
    audit(&state, OWNER.to_owned(), &id, true, format!("Made a link code for {id}.")).await;
    Ok(Json(LinkCode { code: shown, expires_at }))
}

/// `DELETE /v1/connections/{id}/link`: unlinks the machine and closes its link at once.
///
/// # Errors
/// When the write fails, or it was not linked.
pub async fn unlink(State(state): State<AppState>, Path(id): Path<String>) -> Result<StatusCode, ApiError> {
    let (store, row) = (state.store.clone(), id.clone());
    if !blocking(move || remove(&store, &row)).await? {
        return Err(ApiError(StatusCode::NOT_FOUND, format!("{id} is not linked.")));
    }
    state.gateway.unpaired.notify_one();
    audit(&state, OWNER.to_owned(), &id, true, format!("Unlinked {id}.")).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Writes a link row to the audit log as `actor`.
pub(super) async fn audit(state: &AppState, actor: String, connection: &str, ok: bool, message: String) {
    let store = state.store.clone();
    let resource = ResourceId::new(AUDIT_PROVIDER, &format!("{AUDIT_ID}/{connection}"));
    let written = blocking(move || {
        let action = ActionId(AUDIT_ACTION.to_owned());
        store.record_audit(&NewAudit { at: poller::now_ms(), actor: &actor, resource: &resource, action: &action, ok, message: &message })
    })
    .await;
    if written.is_err() {
        tracing::warn!("link audit row not written");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_is_kept_replaced_and_removed() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        assert_eq!(linked(&store, "k1")?, None);
        put(&store, "k1", "desk")?;
        assert_eq!(linked(&store, "k1")?.as_deref(), Some("desk"));
        assert!(linked_at(&store, "desk")?.is_some());
        put(&store, "k2", "desk")?;
        assert_eq!(linked(&store, "k1")?, None, "linking again forgets the old machine key");
        assert_eq!(linked(&store, "k2")?.as_deref(), Some("desk"));
        assert!(remove(&store, "desk")?);
        assert!(!remove(&store, "desk")?);
        assert_eq!(linked(&store, "k2")?, None);
        Ok(())
    }

    #[test]
    fn a_link_key_is_never_a_paired_app() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        put(&store, "machine-key", "desk")?;
        assert!(!super::super::pairing::paired(&store, "machine-key")?, "a link key must not reach the API");
        super::super::pairing::add_device(&store, "app-key", "laptop")?;
        assert_eq!(linked(&store, "app-key")?, None, "an app key must not open a link");
        Ok(())
    }
}
