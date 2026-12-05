//! Saved credentials: a user and a key the owner keeps once, by name, and picks when adding a connection. The row in
//! the `credential` table holds the name and user; the key goes to `secrets.rs` under [`secret_id`] and no answer ever
//! carries it. A test or add that names a credential gets its user and key here, filling an empty account and secret,
//! so the key never travels to the window. A connection added that way keeps its own copy of the key.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use hestia_proto::{ConnectionRequest, CredentialInfo, CredentialRequest, CredentialsResponse};
use rusqlite::{OptionalExtension, params};

use crate::api::{ApiError, AppState, blocking};
use crate::error::DaemonError;
use crate::store::{Store, from_sql_ms, to_sql_ms};
use crate::{connections, poller};

/// The longest name.
const MAX_LABEL: usize = 60;
/// The id prefix when a name makes no slug.
const ID_FALLBACK: &str = "credential";

/// The name a credential's key is kept under in `secrets.json`, apart from connection keys.
#[must_use]
pub fn secret_id(id: &str) -> String {
    format!("credential:{id}")
}

/// `GET /v1/credentials`: every saved credential, without its key.
pub async fn list(State(state): State<AppState>) -> Result<Json<CredentialsResponse>, ApiError> {
    let store = state.store.clone();
    let credentials = blocking(move || all(&store)).await?;
    Ok(Json(CredentialsResponse { credentials }))
}

/// `POST /v1/credentials`: keeps a credential: its row, and its key sealed.
pub async fn add(State(state): State<AppState>, Json(request): Json<CredentialRequest>) -> Result<Json<CredentialInfo>, ApiError> {
    let label = request.label.trim().to_owned();
    if label.is_empty() || label.chars().count() > MAX_LABEL {
        return Err(ApiError(StatusCode::BAD_REQUEST, format!("give the credential a name of 1 to {MAX_LABEL} characters.")));
    }
    let secret = request.secret.trim().to_owned();
    if secret.is_empty() {
        return Err(ApiError(StatusCode::BAD_REQUEST, "type the key or password to keep.".to_owned()));
    }
    let user = request.user.as_deref().map(str::trim).filter(|user| !user.is_empty()).map(str::to_owned);
    let (store, secrets) = (state.store.clone(), state.secrets.clone());
    let info = blocking(move || {
        let taken: Vec<String> = all(&store)?.into_iter().map(|info| info.id).collect();
        let info = CredentialInfo { id: connections::unique_id(&label, ID_FALLBACK, &taken), label, user, created_at: poller::now_ms() };
        secrets.put(&secret_id(&info.id), &secret)?;
        insert(&store, &info).inspect_err(|_| {
            let _ = secrets.remove(&secret_id(&info.id));
        })?;
        Ok(info)
    })
    .await?;
    tracing::info!(id = %info.id, "credential saved");
    Ok(Json(info))
}

/// `DELETE /v1/credentials/{id}`: forgets the credential and its key. Connections added with it keep their copy.
pub async fn remove(State(state): State<AppState>, Path(id): Path<String>) -> Result<StatusCode, ApiError> {
    let (store, secrets, row_id) = (state.store.clone(), state.secrets.clone(), id.clone());
    let found = blocking(move || {
        let found = store.lock().execute("DELETE FROM credential WHERE id = ?1", [&row_id])? > 0;
        secrets.remove(&secret_id(&row_id))?;
        Ok(found)
    })
    .await?;
    if !found {
        return Err(ApiError(StatusCode::NOT_FOUND, format!("there is no saved credential {id}.")));
    }
    tracing::info!(%id, "credential removed");
    Ok(StatusCode::NO_CONTENT)
}

/// Fills `request`'s empty account and secret from the credential it names; one that names none comes back as it was.
///
/// # Errors
/// When the credential is gone or its key cannot be read.
pub async fn fill(state: &AppState, mut request: ConnectionRequest) -> Result<ConnectionRequest, ApiError> {
    let Some(id) = request.credential.clone() else { return Ok(request) };
    let (store, secrets, row_id) = (state.store.clone(), state.secrets.clone(), id.clone());
    let found = blocking(move || Ok(get(&store, &row_id)?.map(|info| (info, secrets.get(&secret_id(&row_id)))))).await?;
    let Some((info, Some(secret))) = found else {
        return Err(ApiError(StatusCode::BAD_REQUEST, format!("the saved credential {id} is gone. Pick another, or type the key.")));
    };
    if request.secret.trim().is_empty() {
        request.secret = secret;
    }
    if request.account.as_deref().is_none_or(|account| account.trim().is_empty()) {
        request.account = info.user;
    }
    Ok(request)
}

/// Every credential, oldest first.
fn all(store: &Store) -> Result<Vec<CredentialInfo>, DaemonError> {
    let connection = store.lock();
    let mut statement = connection.prepare("SELECT id, label, user, created_at FROM credential ORDER BY created_at, id")?;
    let rows = statement.query_map([], row)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

/// The credential with id `id`.
fn get(store: &Store, id: &str) -> Result<Option<CredentialInfo>, DaemonError> {
    Ok(store.lock().query_row("SELECT id, label, user, created_at FROM credential WHERE id = ?1", [id], row).optional()?)
}

/// Keeps a new credential's row.
fn insert(store: &Store, info: &CredentialInfo) -> Result<(), DaemonError> {
    store.lock().execute(
        "INSERT INTO credential (id, label, user, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![info.id, info.label, info.user, to_sql_ms(info.created_at)],
    )?;
    Ok(())
}

fn row(row: &rusqlite::Row<'_>) -> rusqlite::Result<CredentialInfo> {
    Ok(CredentialInfo { id: row.get(0)?, label: row.get(1)?, user: row.get(2)?, created_at: from_sql_ms(row.get(3)?) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_credential_is_kept_read_and_forgotten() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        let info = CredentialInfo { id: "office".to_owned(), label: "Office".to_owned(), user: Some("sacha".to_owned()), created_at: 5 };
        insert(&store, &info)?;
        assert_eq!(all(&store)?, vec![info.clone()]);
        assert_eq!(get(&store, "office")?, Some(info));
        assert_eq!(get(&store, "other")?, None);
        Ok(())
    }
}
