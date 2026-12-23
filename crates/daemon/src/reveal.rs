//! The reveal code: the one way a kept secret goes back out. The owner sets a code in the app; the daemon keeps only
//! an HMAC of it, under the secrets key and inside the sealed `secrets.json`. Every reveal is audited, five wrong
//! codes lock it for fifteen minutes, and the routes sit with the owner's token only, so an agent can never reach them.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use hestia_core::{ActionId, ResourceId};
use hestia_proto::{ACTOR, REVEAL_CODE_MIN, RevealCodeRequest, RevealRequest, RevealResponse, RevealStatus, Saved};
use ring::rand::{SecureRandom, SystemRandom};

use crate::api::{ApiError, AppState, blocking};
use crate::seal::{Key, from_hex, to_hex};
use crate::store::NewAudit;
use crate::{hosts, poller};

/// Where the code's HMAC is kept in `secrets.json`.
pub const CODE_ID: &str = "reveal:code";
/// The most characters a code has.
const CODE_MAX: usize = 64;
/// The salt's length in bytes.
const SALT_LEN: usize = 16;
/// Wrong codes in a row before it locks.
const MAX_FAILURES: u32 = 5;
/// How long it stays locked.
const LOCKOUT: Duration = Duration::from_mins(15);
/// The audit log's action for reveals and code changes.
const ACTION: &str = "reveal";
/// The actor when the client names none.
const UNKNOWN_ACTOR: &str = "unknown";
/// The audit log's provider part for a connection, an SSH login and the code itself.
const CONNECTION_PROVIDER: &str = "connection";
const SSH_PROVIDER: &str = "ssh";
const SETTINGS_PROVIDER: &str = "settings";

/// Wrong codes so far, and the lock they set. Shared by every request.
#[derive(Clone, Default)]
pub struct Guard(Arc<Mutex<Tries>>);

#[derive(Default)]
struct Tries {
    failures: u32,
    locked_until: Option<Instant>,
}

impl Guard {
    /// Seconds left on the lock, when it is locked.
    fn locked(&self) -> Option<u64> {
        let tries = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        tries.locked_until.and_then(|until| until.checked_duration_since(Instant::now())).map(|left| left.as_secs().max(1))
    }

    /// Spends one try before the code is looked at; answers how many are left before the lock, or the seconds left when
    /// it is locked. Checking the lock and counting are one step, so guesses sent at once get no more tries than
    /// guesses sent in turn. A right code gives the tries back ([`Guard::passed`]).
    fn spend(&self) -> Result<u32, u64> {
        let mut tries = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(left) = tries.locked_until.and_then(|until| until.checked_duration_since(Instant::now())) {
            return Err(left.as_secs().max(1));
        }
        tries.failures += 1;
        if tries.failures >= MAX_FAILURES {
            *tries = Tries { failures: 0, locked_until: Some(Instant::now() + LOCKOUT) };
            return Ok(0);
        }
        Ok(MAX_FAILURES - tries.failures)
    }

    fn passed(&self) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Tries::default();
    }
}

/// The kept form of `code`: a fresh salt and the HMAC of salt and code, in hex.
fn kept(key: &Key, code: &str) -> Result<String, ApiError> {
    let mut salt = [0u8; SALT_LEN];
    SystemRandom::new().fill(&mut salt).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "the system gave no randomness.".to_owned()))?;
    Ok(format!("{}:{}", to_hex(&salt), to_hex(&key.sign(&[&salt[..], code.as_bytes()].concat()))))
}

/// True when `code` matches the kept form.
fn matches(key: &Key, kept: &str, code: &str) -> bool {
    let Some((salt, tag)) = kept.split_once(':') else { return false };
    let (Some(salt), Some(tag)) = (from_hex(salt), from_hex(tag)) else { return false };
    key.verify(&[&salt[..], code.as_bytes()].concat(), &tag)
}

/// Checks `code` against the kept one, refusing while locked. The try is spent before the code is compared.
pub(crate) fn check(state: &AppState, code: &str) -> Result<(), ApiError> {
    let kept = state.secrets.get(CODE_ID).ok_or_else(|| ApiError(StatusCode::CONFLICT, "no reveal code is set. Set one in Settings first.".to_owned()))?;
    let left = state
        .reveal
        .spend()
        .map_err(|left| ApiError(StatusCode::TOO_MANY_REQUESTS, format!("too many wrong codes. Try again in {} min.", left.div_ceil(60))))?;
    if matches(state.secrets.key(), &kept, code) {
        state.reveal.passed();
        return Ok(());
    }
    match left {
        0 => Err(ApiError(StatusCode::TOO_MANY_REQUESTS, format!("wrong code. Locked for {} min.", LOCKOUT.as_secs() / 60))),
        1 => Err(ApiError(StatusCode::FORBIDDEN, "wrong code. 1 try left before it locks.".to_owned())),
        left => Err(ApiError(StatusCode::FORBIDDEN, format!("wrong code. {left} tries left before it locks."))),
    }
}

/// Asks for the owner's code before `what`, such as `approve this`: the API token alone does not do. A missing code
/// spends no try, so a window that does not send one yet can ask for it.
///
/// # Errors
/// `423 Locked` when the code is missing, not set yet or wrong, saying which.
pub(crate) async fn require(state: &AppState, headers: &HeaderMap, code: Option<&str>, resource: &ResourceId, what: &str) -> Result<(), ApiError> {
    if state.secrets.get(CODE_ID).is_none() {
        return Err(ApiError(StatusCode::LOCKED, format!("set a reveal code in Settings first: it is needed to {what}.")));
    }
    let code = code.map(str::trim).unwrap_or_default();
    if code.is_empty() {
        return Err(ApiError(StatusCode::LOCKED, format!("enter the reveal code to {what}.")));
    }
    if let Err(refused) = check(state, code) {
        audit(state, headers, resource.clone(), false, format!("Refused to {what}: {}", refused.1)).await;
        return Err(ApiError(StatusCode::LOCKED, refused.1));
    }
    Ok(())
}

pub(crate) async fn audit(state: &AppState, headers: &HeaderMap, resource: ResourceId, ok: bool, message: String) {
    let actor = headers.get(ACTOR).and_then(|value| value.to_str().ok()).filter(|value| !value.is_empty()).unwrap_or(UNKNOWN_ACTOR).to_owned();
    let store = state.store.clone();
    let written = blocking(move || {
        let action = ActionId(ACTION.to_owned());
        store.record_audit(&NewAudit { at: poller::now_ms(), actor: &actor, resource: &resource, action: &action, ok, message: &message })
    })
    .await;
    if written.is_err() {
        tracing::warn!("reveal audit row not written");
    }
}

/// `GET /v1/reveal`: whether a code is set, and the lock.
pub async fn status(State(state): State<AppState>) -> Json<RevealStatus> {
    Json(RevealStatus { set: state.secrets.get(CODE_ID).is_some(), locked_seconds: state.reveal.locked() })
}

/// `PUT /v1/reveal`: sets the code, or changes it when the current one is given.
pub async fn set_code(State(state): State<AppState>, headers: HeaderMap, Json(request): Json<RevealCodeRequest>) -> Result<StatusCode, ApiError> {
    let length = request.code.chars().count();
    if !(REVEAL_CODE_MIN..=CODE_MAX).contains(&length) {
        return Err(ApiError(StatusCode::BAD_REQUEST, format!("the code must be {REVEAL_CODE_MIN} to {CODE_MAX} characters.")));
    }
    let changing = state.secrets.get(CODE_ID).is_some();
    if changing && let Err(refused) = check(&state, request.current.as_deref().unwrap_or_default()) {
        audit(&state, &headers, ResourceId::new(SETTINGS_PROVIDER, CODE_ID), false, format!("Refused to change the reveal code: {}", refused.1)).await;
        return Err(refused);
    }
    let value = kept(state.secrets.key(), &request.code)?;
    let secrets = state.secrets.clone();
    blocking(move || secrets.put(CODE_ID, &value)).await?;
    let message = if changing { "Changed the reveal code." } else { "Set the reveal code." };
    audit(&state, &headers, ResourceId::new(SETTINGS_PROVIDER, CODE_ID), true, message.to_owned()).await;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /v1/reveal/secret`: a kept secret, for the code.
pub async fn secret(State(state): State<AppState>, headers: HeaderMap, Json(request): Json<RevealRequest>) -> Result<Json<RevealResponse>, ApiError> {
    let (resource, kept_as, what) = match &request.target {
        Saved::Connection(id) => (ResourceId::new(CONNECTION_PROVIDER, id), id.clone(), format!("connection {id}")),
        Saved::Shell(id) => (ResourceId::new(SSH_PROVIDER, id), hosts::secret_id(id), format!("SSH login {id}")),
    };
    if let Err(refused) = check(&state, &request.code) {
        audit(&state, &headers, resource, false, format!("Refused to reveal the secret of {what}: {}", refused.1)).await;
        return Err(refused);
    }
    let Some(secret) = state.secrets.get(&kept_as) else {
        let from_config = matches!(&request.target, Saved::Connection(id) if state.configured.iter().any(|info| &info.id == id));
        let why = if from_config {
            format!("{what} takes its key from an environment variable; the daemon keeps no copy.")
        } else {
            format!("{what} has no secret kept.")
        };
        return Err(ApiError(StatusCode::NOT_FOUND, why));
    };
    audit(&state, &headers, resource, true, format!("Revealed the secret of {what}.")).await;
    Ok(Json(RevealResponse { secret }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kept_code_matches_only_itself_and_never_holds_it() -> Result<(), crate::error::DaemonError> {
        let key = Key::new()?;
        let value = kept(&key, "246810").map_err(|error| crate::error::DaemonError::Invalid(error.1))?;
        assert!(!value.contains("246810"));
        assert!(matches(&key, &value, "246810"));
        assert!(!matches(&key, &value, "246811"));
        assert!(!matches(&Key::new()?, &value, "246810"));
        Ok(())
    }

    #[test]
    fn five_wrong_codes_lock_it() {
        let guard = Guard::default();
        let left: Vec<Result<u32, u64>> = (0..5).map(|_| guard.spend()).collect();
        assert_eq!(left, vec![Ok(4), Ok(3), Ok(2), Ok(1), Ok(0)]);
        assert!(guard.locked().is_some());
        assert!(guard.spend().is_err());
        guard.passed();
        assert_eq!(guard.spend(), Ok(4));
    }

    #[test]
    fn guesses_sent_at_once_get_no_more_tries() {
        let guard = Guard::default();
        let start = std::sync::Barrier::new(32);
        let looked_at = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..32)
                .map(|_| {
                    scope.spawn(|| {
                        start.wait();
                        guard.spend().is_ok()
                    })
                })
                .collect();
            threads.into_iter().filter_map(|thread| thread.join().ok()).filter(|spent| *spent).count()
        });
        assert_eq!(looked_at, 5, "only five codes may ever be compared");
    }
}
