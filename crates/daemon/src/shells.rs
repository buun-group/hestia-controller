//! The owner's routes for SSH logins: make a key pair, test a login, keep it, and forget it. A login is always tested
//! before it is kept, with the host key the owner chose to trust. Its secret (a private key or a password) goes to
//! `secrets.rs`; no answer ever carries it. A key pair the daemon makes waits here, in memory, until a login keeps it.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use hestia_core::plain;
use hestia_proto::{LoginKind, NewKeyResponse, ShellInfo, ShellLogin, ShellRequest, ShellTestResponse, ShellsResponse};
use hestia_ssh::{Login, SshError, Target};

use crate::api::{ApiError, AppState, blocking};
use crate::gateway::{self, Gateway};
use crate::{audit, connections, hosts, icons, poller};

/// How long a made key waits for a login to keep it.
const MADE_FOR: Duration = Duration::from_mins(30);
/// The most made keys waiting at once.
const MAX_MADE: usize = 20;
/// The longest label.
const MAX_LABEL: usize = 60;
/// The bytes of a made key's id.
const KEY_ID_BYTES: usize = 12;
/// The comment on a made key's public line, so the owner can tell it apart in `authorized_keys`.
const KEY_COMMENT: &str = "hestia";
/// What the audit rows here are about.
const SSH: &str = "ssh";

/// A made key: when it was made, its private and public halves.
struct MadeKey {
    at: Instant,
    private: String,
    public: String,
}

/// Key pairs made and not yet kept, by id. Cheap to clone.
#[derive(Clone, Default)]
pub struct Made(Arc<Mutex<HashMap<String, MadeKey>>>);

impl Made {
    fn put(&self, id: String, private: String, public: String) {
        let mut keys = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        keys.retain(|_, key| key.at.elapsed() < MADE_FOR);
        if keys.len() >= MAX_MADE
            && let Some(oldest) = keys.iter().min_by_key(|(_, key)| key.at).map(|(id, _)| id.clone())
        {
            keys.remove(&oldest);
        }
        keys.insert(id, MadeKey { at: Instant::now(), private, public });
    }

    fn get(&self, id: &str) -> Option<(String, String)> {
        let keys = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        keys.get(id).filter(|key| key.at.elapsed() < MADE_FOR).map(|key| (key.private.clone(), key.public.clone()))
    }

    fn take(&self, id: &str) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
    }
}

/// The answer an SSH failure becomes. A refused login is 403, never 401, which means the API token.
pub fn refused(error: &SshError) -> ApiError {
    let status = match error {
        SshError::Unreachable { .. } | SshError::Session(_) => StatusCode::BAD_GATEWAY,
        SshError::HostKeyChanged { .. } => StatusCode::CONFLICT,
        SshError::Refused { .. } => StatusCode::FORBIDDEN,
        SshError::BadKey(_) => StatusCode::BAD_REQUEST,
    };
    ApiError(status, error.to_string())
}

/// `GET /v1/shells`.
pub async fn list(State(state): State<AppState>) -> Result<Json<ShellsResponse>, ApiError> {
    let store = state.store.clone();
    let (mut shells, icons) = blocking(move || Ok((hosts::list(&store)?, icons::all(&store)?))).await?;
    icons::fill_shells(&mut shells, &icons);
    shells.extend(crate::linked::list(&state).await?);
    Ok(Json(ShellsResponse { shells }))
}

/// `POST /v1/shells/keys`: makes an Ed25519 key pair and holds it for half an hour.
pub async fn new_key(State(state): State<AppState>) -> Result<Json<NewKeyResponse>, ApiError> {
    let pair = hestia_ssh::new_key(KEY_COMMENT).map_err(|error| refused(&error))?;
    let mut bytes = [0u8; KEY_ID_BYTES];
    getrandom::fill(&mut bytes).map_err(|error| ApiError(StatusCode::INTERNAL_SERVER_ERROR, format!("no randomness: {error}")))?;
    let key = bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    });
    state.made.put(key.clone(), pair.private, pair.public.clone());
    Ok(Json(NewKeyResponse { key, public: pair.public }))
}

/// `POST /v1/shells/test`: without a host key, reads the one the machine shows and does not log in, so no password goes
/// to a machine the owner has not recognised; with the one the owner trusts, logs in.
pub async fn test(State(state): State<AppState>, Json(request): Json<ShellRequest>) -> Result<Json<ShellTestResponse>, ApiError> {
    let (target, _) = target(&state, &request)?;
    let fingerprint = if target.fingerprint.is_none() { hestia_ssh::host_key(&target).await } else { hestia_ssh::probe(&target).await };
    let fingerprint = fingerprint.map_err(|error| refused(&error))?;
    Ok(Json(ShellTestResponse { fingerprint }))
}

/// `POST /v1/shells`: logs in with the trusted host key, then keeps the login.
pub async fn add(State(state): State<AppState>, headers: HeaderMap, Json(request): Json<ShellRequest>) -> Result<Json<ShellInfo>, ApiError> {
    if request.fingerprint.as_deref().is_none_or(|text| text.trim().is_empty()) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "test the login first, then trust the host key it shows.".to_owned()));
    }
    let (target, public_key) = target(&state, &request)?;
    let fingerprint = hestia_ssh::probe(&target).await.map_err(|error| refused(&error))?;
    let store = state.store.clone();
    let taken: Vec<String> = blocking(move || hosts::list(&store)).await?.into_iter().map(|info| info.id).collect();
    let info = ShellInfo {
        id: connections::unique_id(&request.label, "ssh", &taken),
        label: request.label.trim().to_owned(),
        host: target.host.clone(),
        port: target.port,
        user: target.user.clone(),
        login: if matches!(target.login, Login::Password(_)) { LoginKind::Password } else { LoginKind::Key },
        fingerprint,
        resource: request.resource.clone(),
        public_key,
        created_at: poller::now_ms(),
        icon: None,
        through: request.through.as_deref().map(str::trim).filter(|connection| !connection.is_empty()).map(str::to_owned),
    };
    let secret = match &target.login {
        Login::Key(private) => private.clone(),
        Login::Password(password) => password.clone(),
    };
    let (store, secrets, row) = (state.store.clone(), state.secrets.clone(), info.clone());
    blocking(move || {
        secrets.put(&hosts::secret_id(&row.id), &secret)?;
        hosts::insert(&store, &row).inspect_err(|_| {
            let _ = secrets.remove(&hosts::secret_id(&row.id));
        })
    })
    .await?;
    if let ShellLogin::Made { key } = &request.login {
        state.made.take(key);
    }
    let message = format!("Added the SSH login {} for {}@{}.", plain(&info.label), plain(&info.user), plain(&info.host));
    audit::record(&state, &audit::actor(&headers), (SSH, &info.id), "add", true, message).await;
    Ok(Json(info))
}

/// `DELETE /v1/shells/{id}`: forgets the login and its secret.
pub async fn remove(State(state): State<AppState>, Path(id): Path<String>, headers: HeaderMap) -> Result<StatusCode, ApiError> {
    if id.starts_with(crate::linked::PREFIX) {
        return Err(ApiError(StatusCode::CONFLICT, "this login is the connection's own: remove the connection to remove it.".to_owned()));
    }
    let (store, secrets, row_id) = (state.store.clone(), state.secrets.clone(), id.clone());
    let found = blocking(move || {
        let found = hosts::delete(&store, &row_id)?;
        secrets.remove(&hosts::secret_id(&row_id))?;
        icons::set(&store, &hestia_proto::Saved::Shell(row_id.clone()), None)?;
        Ok(found)
    })
    .await?;
    if !found {
        return Err(ApiError(StatusCode::NOT_FOUND, format!("there is no SSH login {id}.")));
    }
    audit::record(&state, &audit::actor(&headers), (SSH, &id), "remove", true, format!("Removed the SSH login {id}.")).await;
    Ok(StatusCode::NO_CONTENT)
}

/// The machine to log in to for a saved login and its kept secret.
#[must_use]
pub fn saved_target(info: &ShellInfo, secret: String) -> Target {
    let login = match info.login {
        LoginKind::Key => Login::Key(secret),
        LoginKind::Password => Login::Password(secret),
    };
    Target { host: info.host.clone(), port: info.port, user: info.user.clone(), login, fingerprint: Some(info.fingerprint.clone()), through: None }
}

/// The machine to open a terminal on for a saved login: through its machine's link when it goes through one, else
/// over TCP to its address.
#[must_use]
pub fn reach(gateway: &Gateway, info: &ShellInfo, secret: String) -> Target {
    Target { through: info.through.as_deref().map(|connection| gateway::through(gateway, connection)), ..saved_target(info, secret) }
}

/// The machine a request names, with the public line of its key when it logs in with one.
fn target(state: &AppState, request: &ShellRequest) -> Result<(Target, Option<String>), ApiError> {
    let bad = |reason: String| ApiError(StatusCode::BAD_REQUEST, reason);
    let label = request.label.trim();
    if label.is_empty() || label.chars().count() > MAX_LABEL {
        return Err(bad(format!("a login's name must be 1 to {MAX_LABEL} characters.")));
    }
    // Through a link the stream always ends at the machine's own SSH server, so the address is only its name.
    let through = request.through.as_deref().map(str::trim).filter(|connection| !connection.is_empty());
    let host = through.unwrap_or_else(|| request.host.trim());
    if host.is_empty() || host.contains(char::is_whitespace) {
        return Err(bad("the machine's address is missing.".to_owned()));
    }
    if request.port == 0 || request.user.trim().is_empty() {
        return Err(bad("the port and the user are both needed.".to_owned()));
    }
    let (login, public) = match &request.login {
        ShellLogin::Made { key } => {
            let (private, public) =
                state.made.get(key).ok_or_else(|| bad("that key was made over half an hour ago, or by another daemon. Make a new one.".to_owned()))?;
            (Login::Key(private), Some(public))
        }
        ShellLogin::Key { private } => {
            let public = hestia_ssh::public_key(private).map_err(|error| refused(&error))?;
            (Login::Key(private.trim().to_owned()), Some(public))
        }
        ShellLogin::Password { password } if password.is_empty() => return Err(bad("the password is missing.".to_owned())),
        ShellLogin::Password { password } => (Login::Password(password.clone()), None),
    };
    let fingerprint = request.fingerprint.as_deref().map(str::trim).filter(|text| !text.is_empty()).map(str::to_owned);
    let through = through.map(|connection| gateway::through(&state.gateway, connection));
    Ok((Target { host: host.to_owned(), port: request.port, user: request.user.trim().to_owned(), login, fingerprint, through }, public))
}
