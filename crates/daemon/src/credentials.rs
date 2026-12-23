//! Saved credentials: a user and a key the owner keeps once, by name, and picks when adding a connection. The row in
//! the `credential` table holds the name and user; the key goes to `secrets.rs` under [`secret_id`] and no answer ever
//! carries it. A test or add that names a credential gets its user and key here, filling an empty account and secret,
//! so the key never travels to the window. A connection added that way keeps its own copy of the key.
//!
//! A kept key goes only to addresses the owner sent it to. The first use at an address takes the reveal code, and the
//! `credential_address` table remembers it, so whoever holds the API token alone cannot point a key at their own machine.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use hestia_core::{ResourceId, plain};
use hestia_proto::{ConnectionRequest, CredentialInfo, CredentialRequest, CredentialsResponse};
use rusqlite::{OptionalExtension, params};

use crate::api::{ApiError, AppState, blocking};
use crate::error::DaemonError;
use crate::store::{Store, from_sql_ms, to_sql_ms};
use crate::{audit, connections, poller, reveal};

/// The longest name.
const MAX_LABEL: usize = 60;
/// The id prefix when a name makes no slug.
const ID_FALLBACK: &str = "credential";
/// What the audit rows here are about.
const CREDENTIAL: &str = "credential";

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
pub async fn add(State(state): State<AppState>, headers: HeaderMap, Json(request): Json<CredentialRequest>) -> Result<Json<CredentialInfo>, ApiError> {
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
        // An id is free again once its credential is gone; the addresses of the one before never pass to this one.
        forget_addresses(&store, &info.id)?;
        secrets.put(&secret_id(&info.id), &secret)?;
        insert(&store, &info).inspect_err(|_| {
            let _ = secrets.remove(&secret_id(&info.id));
        })?;
        Ok(info)
    })
    .await?;
    audit::record(&state, &audit::actor(&headers), (CREDENTIAL, &info.id), "add", true, format!("Saved the credential {}.", plain(&info.label))).await;
    Ok(Json(info))
}

/// `DELETE /v1/credentials/{id}`: forgets the credential and its key. Connections added with it keep their copy.
pub async fn remove(State(state): State<AppState>, headers: HeaderMap, Path(id): Path<String>) -> Result<StatusCode, ApiError> {
    let (store, secrets, row_id) = (state.store.clone(), state.secrets.clone(), id.clone());
    let found = blocking(move || {
        let found = store.lock().execute("DELETE FROM credential WHERE id = ?1", [&row_id])? > 0;
        forget_addresses(&store, &row_id)?;
        secrets.remove(&secret_id(&row_id))?;
        Ok(found)
    })
    .await?;
    if !found {
        return Err(ApiError(StatusCode::NOT_FOUND, format!("there is no saved credential {id}.")));
    }
    audit::record(&state, &audit::actor(&headers), (CREDENTIAL, &id), "remove", true, format!("Removed the credential {id}.")).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Fills `request`'s empty account and secret from the credential it names; one that names none comes back as it was. Its
/// key is given to an address it was not given to before only with the reveal code.
///
/// # Errors
/// When the credential is gone, its key cannot be read, or the address is new and the code is missing or wrong (`423`).
pub async fn fill(state: &AppState, headers: &HeaderMap, mut request: ConnectionRequest) -> Result<ConnectionRequest, ApiError> {
    let Some(id) = request.credential.clone() else { return Ok(request) };
    let (store, secrets, row_id) = (state.store.clone(), state.secrets.clone(), id.clone());
    let found = blocking(move || Ok(get(&store, &row_id)?.map(|info| (info, secrets.get(&secret_id(&row_id)))))).await?;
    let Some((info, Some(secret))) = found else {
        return Err(ApiError(StatusCode::BAD_REQUEST, format!("the saved credential {id} is gone. Pick another, or type the key.")));
    };
    if request.secret.trim().is_empty() {
        let address = address(&request.url, request.via.as_deref());
        let (store, row_id, row_address) = (state.store.clone(), id.clone(), address.clone());
        if !blocking(move || used_at(&store, &row_id, &row_address)).await? {
            let resource = ResourceId::new(CREDENTIAL, &id);
            let what = format!("use {} at {}, where it was not used before", plain(&info.label), plain(&address));
            reveal::require(state, headers, request.code.as_deref(), &resource, &what).await?;
            let (store, row_id, row_address) = (state.store.clone(), id.clone(), address.clone());
            blocking(move || remember(&store, &row_id, &row_address)).await?;
            let message = format!("Allowed the credential {} at {}.", plain(&info.label), plain(&address));
            audit::record(state, &audit::actor(headers), (CREDENTIAL, &id), "allow_address", true, message).await;
        }
        request.secret = secret;
    }
    if request.account.as_deref().is_none_or(|account| account.trim().is_empty()) {
        request.account = info.user;
    }
    Ok(request)
}

/// The place a key is sent to: scheme, host and port, and the login it goes through. The path is left out, since the
/// same machine answers every path. Anything unusual in the address makes it another place, which only asks again.
fn address(url: &str, via: Option<&str>) -> String {
    let url = url.trim().to_ascii_lowercase();
    let (scheme, rest) = url.split_once("://").unwrap_or(("", url.as_str()));
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let port = match scheme {
        "https" => ":443",
        "http" => ":80",
        "ssh" => ":22",
        _ => "",
    };
    let authority = if port.is_empty() { authority } else { authority.strip_suffix(port).unwrap_or(authority) };
    let through = via.map(str::trim).filter(|via| !via.is_empty()).map(|via| format!(" through {via}")).unwrap_or_default();
    format!("{scheme}://{authority}{through}")
}

/// True when credential `id` was sent to `address` before, with the owner's code.
fn used_at(store: &Store, id: &str, address: &str) -> Result<bool, DaemonError> {
    let found: i64 =
        store.lock().query_row("SELECT COUNT(*) FROM credential_address WHERE credential = ?1 AND address = ?2", params![id, address], |row| row.get(0))?;
    Ok(found > 0)
}

/// Remembers that credential `id` may be sent to `address`.
fn remember(store: &Store, id: &str, address: &str) -> Result<(), DaemonError> {
    store.lock().execute(
        "INSERT OR IGNORE INTO credential_address (credential, address, created_at) VALUES (?1, ?2, ?3)",
        params![id, address, to_sql_ms(poller::now_ms())],
    )?;
    Ok(())
}

/// Forgets every address credential `id` was sent to.
fn forget_addresses(store: &Store, id: &str) -> Result<(), DaemonError> {
    store.lock().execute("DELETE FROM credential_address WHERE credential = ?1", [id])?;
    Ok(())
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
    fn an_address_is_the_machine_not_the_page() {
        assert_eq!(address("https://pve.lan:8006/api2", None), address(" HTTPS://PVE.lan:8006", None));
        assert_eq!(address("https://pve.lan:443", None), address("https://pve.lan/", None));
        assert_eq!(address("https://[2001:db8::1]:443", None), "https://[2001:db8::1]");
        for other in ["https://pve.lan:8007", "http://pve.lan:8006", "https://pve.lan.example.com:8006", "https://pve.lan:8006@evil.example.com"] {
            assert_ne!(address("https://pve.lan:8006", None), address(other, None), "{other}");
        }
        assert_ne!(address("https://pve.lan:8006", None), address("https://pve.lan:8006", Some("bastion")), "another machine is in the middle");
    }

    #[test]
    fn a_key_is_remembered_at_each_address_and_never_passed_on() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        remember(&store, "office", "https://pve.lan")?;
        remember(&store, "office", "https://pve.lan")?;
        assert!(used_at(&store, "office", "https://pve.lan")?);
        assert!(!used_at(&store, "office", "https://other.lan")? && !used_at(&store, "home", "https://pve.lan")?);
        forget_addresses(&store, "office")?;
        assert!(!used_at(&store, "office", "https://pve.lan")?);
        Ok(())
    }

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
