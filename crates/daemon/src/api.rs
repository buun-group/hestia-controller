//! The HTTP API, as `hestia-proto` defines it. Every `/v1` route but health needs the owner's token; `/mcp` needs an
//! agent's. Every action is written to the audit log, whatever its outcome, and a destructive one is refused unless
//! the caller says it was confirmed.

use std::sync::Arc;

use axum::extract::{Query, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use hestia_core::ResourceId;
use hestia_proto::{
    AUTHORIZATION, ActionsResponse, AuditResponse, BEARER, CHALLENGE, CHALLENGE_LEN, ErrorBody, ExecuteRequest, ExecuteResponse, HealthResponse, Snapshot,
    routes,
};
use serde::Deserialize;
use tokio::sync::Notify;

use crate::poller::Shared;
use crate::registry::Registry;
use crate::run::{self, RunError};
use crate::store::Store;
use crate::{admin, connections, credentials, icons, import, mcp, reveal, shells, terminal, token};

/// The audit entries answered when a request does not say.
const DEFAULT_AUDIT_LIMIT: u32 = 50;
/// The longest a refresh waits for its poll: past a Windows machine's patience, under the window's own minute.
const REFRESH_WAIT: std::time::Duration = std::time::Duration::from_secs(55);
/// How often a refresh looks for its poll.
const REFRESH_CHECK: std::time::Duration = std::time::Duration::from_millis(200);

/// What every handler can reach.
#[derive(Clone)]
pub struct AppState {
    /// The latest poll.
    pub snapshot: Shared,
    /// Every provider.
    pub providers: Registry,
    /// The database.
    pub store: Store,
    /// The owner's token, which every `/v1` request must carry.
    pub token: Arc<str>,
    /// Wakes the poller after an action, so the result shows at once.
    pub nudge: Arc<Notify>,
    /// The MCP endpoint's address, for the owner to hand to an agent.
    pub mcp_endpoint: Arc<str>,
    /// The keys of connections added in the app.
    pub secrets: crate::secrets::Secrets,
    /// The connections `config.toml` describes, without keys, for the connections list.
    pub configured: Arc<[hestia_proto::ConnectionInfo]>,
    /// The environment variables that hold Hestia's own keys, which no manifest may name.
    pub own_variables: Arc<[String]>,
    /// A newer release, when the update check found one.
    pub latest: crate::updates::Latest,
    /// SSH key pairs made and not yet kept by a login.
    pub made: crate::shells::Made,
    /// Wrong reveal codes so far, and the lock they set.
    pub reveal: crate::reveal::Guard,
    /// GitHub sign-in for compute agents: the OAuth client id and the sign-in waiting, if any.
    pub github: crate::fleet::github::Github,
    /// The reporter port, when the daemon listens for reporters.
    pub reporter: crate::reporters::Shared,
    /// The gateway link's state and pairing code.
    pub gateway: crate::gateway::Gateway,
}

/// The whole API.
pub fn router(state: AppState) -> Router {
    let owner = Router::new()
        .route(routes::SNAPSHOT, get(snapshot))
        .route(routes::REFRESH, post(refresh))
        .route(routes::ACTIONS, get(actions))
        .route(routes::EXECUTE, post(execute))
        .route(routes::AUDIT, get(audit))
        .route(routes::AGENTS, get(admin::agents).post(admin::new_agent))
        .route(routes::AGENT, delete(admin::revoke_agent))
        .route(routes::APPROVALS, get(admin::approvals))
        .route(routes::APPROVAL_DECIDE, post(admin::decide))
        .route(routes::ADAPTERS, get(connections::adapters))
        .route(routes::CONNECTIONS, get(connections::list).post(connections::add))
        .route(routes::CONNECTION_TEST, post(connections::test))
        .route(routes::CONNECTION, delete(connections::remove).patch(connections::rename))
        .route(routes::CONNECTION_TRUST, post(connections::trust))
        .route(routes::IMPORT, post(import::route))
        .route(routes::SHELLS, get(shells::list).post(shells::add))
        .route(routes::SHELL_TEST, post(shells::test))
        .route(routes::SHELL_KEYS, post(shells::new_key))
        .route(routes::SHELL, delete(shells::remove))
        .route(routes::CREDENTIALS, get(credentials::list).post(credentials::add))
        .route(routes::CREDENTIAL, delete(credentials::remove))
        .route(routes::TERMINAL, get(terminal::open))
        .route(routes::SHELL_MONITOR, post(crate::monitor::install))
        .route(routes::GATEWAY, get(crate::gateway::status).put(crate::gateway::set_up).delete(crate::gateway::turn_off))
        .route(routes::GATEWAY_ENROLL, post(crate::gateway::enroll_code))
        .route(routes::GATEWAY_PAIR, post(crate::gateway::pair))
        .route(routes::GATEWAY_DEVICE, delete(crate::gateway::unpair))
        .route(routes::CONNECTION_LINK, get(crate::gateway::link_status).post(crate::gateway::link_code).delete(crate::gateway::unlink))
        .route(routes::TERMINAL_LOCK, get(crate::quick::lock_status).put(crate::quick::set_lock))
        .route(routes::QUICK, get(crate::quick::list).post(crate::quick::add))
        .route(routes::QUICK_ONE, delete(crate::quick::remove))
        .route(routes::ICONS, put(icons::put))
        .route(routes::REVEAL, get(reveal::status).put(reveal::set_code))
        .route(routes::REVEAL_SECRET, post(reveal::secret))
        .route(routes::UPDATES_CHECK, post(crate::updates::check))
        .route(routes::UPDATES_DOWNLOAD, post(crate::download::route))
        .route(routes::HISTORY, post(crate::history::route))
        .route(routes::DASHBOARDS, get(crate::dashboards::list).post(crate::dashboards::create))
        .route(routes::DASHBOARD_CHECK, post(crate::dashboards::check))
        .route(routes::DASHBOARD, get(crate::dashboards::get).put(crate::dashboards::put).delete(crate::dashboards::remove))
        .route(routes::ALERTS, get(crate::alerts::list))
        .route(routes::ALERTS_ACK, post(crate::alerts::ack))
        .route(routes::CHANNELS, get(crate::channels::route_list).post(crate::channels::add))
        .route(routes::CHANNEL_TEST, post(crate::channels::test))
        .route(routes::CHANNEL, delete(crate::channels::remove))
        .route(routes::FLEET, get(crate::fleet::routes::get).put(crate::fleet::routes::put))
        .route(routes::FLEET_KEYS, put(crate::fleet::routes::put_key))
        .route(routes::FLEET_CANCEL, post(crate::fleet::routes::cancel))
        .route(routes::FLEET_SESSIONS, post(crate::fleet::attach::start))
        .route(routes::FLEET_TERMINAL, get(crate::fleet::attach::open))
        .route(routes::FLEET_ENVIRONMENTS, put(crate::fleet::environments::put))
        .route(routes::FLEET_GITHUB, get(crate::fleet::github::get).post(crate::fleet::github::start).delete(crate::fleet::github::sign_out))
        .route_layer(middleware::from_fn_with_state(state.clone(), require_token));
    let agents = Router::new()
        .route(routes::MCP, post(mcp::handle).get(mcp::no_stream).delete(mcp::no_stream))
        .route_layer(middleware::from_fn_with_state(state.clone(), mcp::require_agent));
    Router::new().route(routes::HEALTH, get(health)).merge(owner).merge(agents).with_state(state)
}

/// An error answer: a status and a sentence saying what to do.
pub struct ApiError(pub StatusCode, pub String);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(ErrorBody { error: self.1 })).into_response()
    }
}

impl From<RunError> for ApiError {
    fn from(error: RunError) -> Self {
        let status = match &error {
            RunError::NotFound(_) => StatusCode::NOT_FOUND,
            RunError::NotOffered(_) => StatusCode::CONFLICT,
            RunError::NeedsConfirmation(_) => StatusCode::PRECONDITION_REQUIRED,
            RunError::Provider(_) => StatusCode::BAD_GATEWAY,
            RunError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        Self(status, error.to_string())
    }
}

/// The bearer token a request carries, or empty.
pub fn bearer(headers: &HeaderMap) -> &str {
    headers.get(AUTHORIZATION).and_then(|value| value.to_str().ok()).and_then(|value| value.strip_prefix(BEARER)).unwrap_or_default()
}

async fn require_token(State(state): State<AppState>, request: Request, next: Next) -> Response {
    if token::matches(&state.token, bearer(request.headers())) {
        next.run(request).await
    } else {
        ApiError(StatusCode::UNAUTHORIZED, "missing or wrong API token. Send Authorization: Bearer <token> (see docs/security.md).".to_owned()).into_response()
    }
}

/// Liveness and version, for anyone. Given a challenge, it also proves this daemon holds the API token, so a window can
/// tell its own daemon from another program on the port before it sends the token.
pub async fn health(State(state): State<AppState>, headers: HeaderMap) -> Json<HealthResponse> {
    let challenge = headers
        .get(CHALLENGE)
        .and_then(|value| value.to_str().ok())
        .filter(|text| CHALLENGE_LEN.contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_hexdigit()));
    Json(HealthResponse { version: env!("CARGO_PKG_VERSION").to_owned(), proof: challenge.map(|text| hestia_link::proof::prove(&state.token, text)) })
}

async fn snapshot(State(state): State<AppState>) -> Json<Snapshot> {
    let mut snapshot = state.snapshot.read().await.clone();
    snapshot.update = crate::updates::current(&state.latest);
    Json(snapshot)
}

/// Wakes the poller and waits for a poll that finished after the ask, so the window shows what the devices say now.
/// A slow device can hold a poll for its patience; past [`REFRESH_WAIT`] the latest snapshot answers anyway.
async fn refresh(State(state): State<AppState>) -> Json<Snapshot> {
    let asked = crate::poller::now_ms();
    state.nudge.notify_one();
    let deadline = tokio::time::Instant::now() + REFRESH_WAIT;
    while state.snapshot.read().await.polled_at < asked && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(REFRESH_CHECK).await;
    }
    snapshot(State(state)).await
}

#[derive(Deserialize)]
struct ResourceQuery {
    resource: String,
}

/// Reads a resource id such as `lab:vm/101`.
///
/// # Errors
/// When the text has no provider prefix.
pub fn parse_resource(text: &str) -> Result<ResourceId, ApiError> {
    let (provider, local) =
        text.split_once(ResourceId::SEPARATOR).ok_or_else(|| ApiError(StatusCode::BAD_REQUEST, format!("{text:?} is not a resource id")))?;
    Ok(ResourceId::new(provider, local))
}

async fn actions(State(state): State<AppState>, Query(query): Query<ResourceQuery>) -> Result<Json<ActionsResponse>, ApiError> {
    let resource = parse_resource(&query.resource)?;
    let provider = state.providers.owner(resource.provider()).ok_or_else(|| ApiError(StatusCode::NOT_FOUND, format!("no provider owns {resource}")))?;
    let actions = provider.actions(&resource).await.map_err(|error| ApiError(StatusCode::NOT_FOUND, error.to_string()))?;
    Ok(Json(ActionsResponse { resource, actions }))
}

pub async fn execute(State(state): State<AppState>, headers: HeaderMap, Json(request): Json<ExecuteRequest>) -> Result<Json<ExecuteResponse>, ApiError> {
    let actor = crate::audit::actor(&headers);
    if request.confirmed && run::offered(&state, &request.resource, &request.action).await?.destructive {
        let what = format!("run {} on {}", request.action.0, request.resource);
        crate::quick::admit_change(&state, &headers, request.code.as_deref(), &what).await?;
    }
    let ran = run::run(&state, &request.resource, &request.action, &actor, request.confirmed).await?;
    Ok(Json(ExecuteResponse { result: ran.result, audit_id: ran.audit_id }))
}

#[derive(Deserialize)]
struct AuditQuery {
    limit: Option<u32>,
}

async fn audit(State(state): State<AppState>, Query(query): Query<AuditQuery>) -> Result<Json<AuditResponse>, ApiError> {
    let store = state.store.clone();
    let limit = query.limit.unwrap_or(DEFAULT_AUDIT_LIMIT);
    let entries = blocking(move || store.recent_audit(limit)).await?;
    Ok(Json(AuditResponse { entries }))
}

/// Runs a blocking store call off the async threads, turning its failures into answers.
///
/// # Errors
/// When the task panics or the store call fails.
pub async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T, crate::error::DaemonError> + Send + 'static) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| ApiError(StatusCode::INTERNAL_SERVER_ERROR, format!("store task failed: {error}")))?
        .map_err(|error| ApiError(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))
}
