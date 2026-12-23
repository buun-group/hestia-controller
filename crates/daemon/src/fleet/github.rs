//! Signing in to GitHub for compute agents, with GitHub's device flow: the daemon asks GitHub for a code, the owner
//! types it at github.com/login/device and grants the organisations they want, and the daemon keeps the token it gets
//! as the git token (`fleet:git`). One sign-in covers every organisation granted, with no token to make by hand and no
//! GitHub App to install. The flow needs only the OAuth app's client id, which is public: no client secret, no
//! redirect. The token goes into `secrets.json` and never out; the account's login and organisations are kept in
//! `github_account` to show who agents push as.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use hestia_core::plain;
use hestia_proto::{DeviceCode, GithubAccount, GithubLink};

use super::account::{account, forget_account, save_account};
use super::oauth::{self, Next};
use crate::api::{ApiError, AppState, blocking};
use crate::audit;
use crate::poller::now_ms;

/// Overrides `[github] client_id`.
const CLIENT_ID_ENV: &str = "HESTIA_GITHUB_CLIENT_ID";
/// Buun Group's GitHub App, Hestia (Buun Group), used when neither the environment nor `config.toml` names another.
/// A client id is public: it names the app on GitHub's consent page and grants nothing by itself.
const DEFAULT_CLIENT_ID: &str = "Iv23lijOXYTkK5XgCEks";
/// The longest client id taken; GitHub's are 20 characters.
const MAX_CLIENT_ID: usize = 64;
/// Seconds between polls when GitHub names none.
const INTERVAL: u64 = 5;
/// Milliseconds in a second.
const MS: i64 = 1000;

/// GitHub sign-in: the OAuth client id, and the sign-in waiting for its code, if any. Cheap to clone.
#[derive(Clone, Default)]
pub struct Github {
    client_id: Option<Arc<str>>,
    flow: Arc<Mutex<Flow>>,
}

/// The sign-in in progress. Each start bumps the generation, so a superseded or cancelled one stops by itself.
#[derive(Default)]
struct Flow {
    generation: u64,
    waiting: Option<DeviceCode>,
    problem: Option<String>,
}

impl Github {
    /// Sign-in with the client id from the environment or `config.toml`, when one is set and well formed.
    #[must_use]
    pub fn new(configured: Option<String>) -> Self {
        let client_id = std::env::var(CLIENT_ID_ENV).ok().or(configured).unwrap_or_else(|| DEFAULT_CLIENT_ID.to_owned()).trim().to_owned();
        let client_id = usable(&client_id).then(|| Arc::from(client_id));
        Self { client_id, flow: Arc::default() }
    }

    fn flow(&self) -> std::sync::MutexGuard<'_, Flow> {
        self.flow.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts a new sign-in waiting for `code`, superseding any other; answers its generation.
    fn begin(&self, code: DeviceCode) -> u64 {
        let mut flow = self.flow();
        flow.generation += 1;
        flow.waiting = Some(code);
        flow.problem = None;
        flow.generation
    }

    fn current(&self, generation: u64) -> bool {
        self.flow().generation == generation
    }

    /// Ends sign-in `generation`, with why it failed if it did.
    fn settle(&self, generation: u64, problem: Option<String>) {
        let mut flow = self.flow();
        if flow.generation == generation {
            flow.waiting = None;
            flow.problem = problem;
        }
    }

    /// Stops any sign-in waiting.
    fn cancel(&self) {
        let mut flow = self.flow();
        flow.generation += 1;
        flow.waiting = None;
        flow.problem = None;
    }
}

/// True for a client id that looks like GitHub's: short, letters, digits, dots, dashes and underscores.
fn usable(id: &str) -> bool {
    !id.is_empty() && id.len() <= MAX_CLIENT_ID && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// `GET /v1/fleet/github`.
pub async fn get(State(state): State<AppState>) -> Result<Json<GithubLink>, ApiError> {
    link(&state).await.map(Json)
}

/// `POST /v1/fleet/github`: asks GitHub for a code and waits, in the background, for the owner to enter it.
pub async fn start(State(state): State<AppState>) -> Result<Json<GithubLink>, ApiError> {
    let Some(client_id) = state.github.client_id.clone() else {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Sign in with GitHub needs an OAuth app's client id: set [github] client_id in config.toml. Or paste a token instead.".to_owned(),
        ));
    };
    let id = Arc::clone(&client_id);
    let started = tokio::task::spawn_blocking(move || oauth::request_code(&id))
        .await
        .map_err(|error| ApiError(StatusCode::INTERNAL_SERVER_ERROR, format!("the sign-in stopped: {error}.")))?
        .map_err(|reason| ApiError(StatusCode::BAD_GATEWAY, reason))?;
    let expires_at = i64::try_from(now_ms()).unwrap_or(i64::MAX).saturating_add(started.expires_in.saturating_mul(MS));
    let code = DeviceCode { user_code: started.user_code, verification_uri: started.verification_uri, expires_at };
    let generation = state.github.begin(code);
    tokio::spawn(follow(state.clone(), client_id, started.device_code, started.interval.unwrap_or(INTERVAL), expires_at, generation));
    tracing::info!("github sign-in started");
    link(&state).await.map(Json)
}

/// `DELETE /v1/fleet/github`: stops a sign-in waiting, and forgets the signed-in account and its token.
pub async fn sign_out(State(state): State<AppState>, headers: HeaderMap) -> Result<Json<GithubLink>, ApiError> {
    state.github.cancel();
    let (store, secrets) = (state.store.clone(), state.secrets.clone());
    let signed_out = blocking(move || {
        let signed_in = account(&store)?.is_some();
        if signed_in {
            secrets.remove(super::GIT_SECRET)?;
            forget_account(&store)?;
        }
        Ok(signed_in)
    })
    .await?;
    if signed_out {
        audit::record(&state, &audit::actor(&headers), super::AUDITED, "github_sign_out", true, "Signed out of GitHub.".to_owned()).await;
    }
    link(&state).await.map(Json)
}

/// Where sign-in stands, for the owner.
pub async fn link(state: &AppState) -> Result<GithubLink, ApiError> {
    let (store, secrets) = (state.store.clone(), state.secrets.clone());
    let account = blocking(move || Ok(if secrets.get(super::GIT_SECRET).is_some() { account(&store)? } else { None })).await?;
    let flow = state.github.flow();
    Ok(GithubLink { available: state.github.client_id.is_some(), account, waiting: flow.waiting.clone(), problem: flow.problem.clone() })
}

/// Polls GitHub until the code is entered, refused or expired, or a newer sign-in supersedes this one; then keeps the
/// token and the account.
async fn follow(state: AppState, client_id: Arc<str>, device_code: String, mut interval: u64, expires_at: i64, generation: u64) {
    let outcome = loop {
        tokio::time::sleep(Duration::from_secs(interval)).await;
        if !state.github.current(generation) {
            return;
        }
        if i64::try_from(now_ms()).unwrap_or(i64::MAX) >= expires_at {
            break Err("The code expired before it was entered. Sign in again.".to_owned());
        }
        let (id, code) = (Arc::clone(&client_id), device_code.clone());
        let polled = tokio::task::spawn_blocking(move || oauth::poll(&id, &code, interval)).await;
        match polled {
            Ok(Ok(next)) => match next {
                Next::Token(token) => break Ok(token),
                Next::Wait => {}
                Next::Slower(slower) => interval = slower,
                Next::Stop(reason) => break Err(reason),
            },
            Ok(Err(error)) => tracing::warn!(%error, "github sign-in poll failed; trying again"),
            Err(error) => break Err(format!("the sign-in stopped: {error}.")),
        }
    };
    let problem = match outcome {
        Ok(token) => keep(&state, token, generation).await.err(),
        Err(reason) => Some(reason),
    };
    state.github.settle(generation, problem);
}

/// Reads who the token belongs to, then keeps it as the git token and the account beside it.
async fn keep(state: &AppState, token: String, generation: u64) -> Result<(), String> {
    let reader = token.clone();
    let (login, orgs) = tokio::task::spawn_blocking(move || oauth::whoami(&reader))
        .await
        .map_err(|error| format!("the sign-in stopped: {error}."))?
        .map_err(|error| format!("Signed in, but GitHub would not say who you are: {error}. Sign in again."))?;
    if !state.github.current(generation) {
        return Ok(());
    }
    let (store, secrets) = (state.store.clone(), state.secrets.clone());
    let kept = GithubAccount { login, orgs, linked_at: i64::try_from(now_ms()).unwrap_or(i64::MAX) };
    let login = kept.login.clone();
    blocking(move || {
        secrets.put(super::GIT_SECRET, &token)?;
        save_account(&store, &kept)
    })
    .await
    .map_err(|ApiError(_, reason)| reason)?;
    audit::record(state, audit::OWNER, super::AUDITED, "github_sign_in", true, format!("Signed in to GitHub as {} for compute agents.", plain(&login))).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_client_id_must_look_like_one() {
        assert!(usable("Iv23liAbCdEf01234567"));
        assert!(!usable(""));
        assert!(!usable("id; rm -rf /"));
        assert!(!usable(&"a".repeat(MAX_CLIENT_ID + 1)));
    }

    #[test]
    fn a_newer_sign_in_supersedes_an_older_one() {
        let github = Github::default();
        let code = DeviceCode { user_code: "ABCD-EFGH".to_owned(), verification_uri: "https://github.com/login/device".to_owned(), expires_at: 1 };
        let first = github.begin(code.clone());
        let second = github.begin(code);
        assert!(!github.current(first));
        github.settle(first, Some("old".to_owned()));
        assert!(github.flow().waiting.is_some());
        github.settle(second, None);
        assert!(github.flow().waiting.is_none());
    }
}
