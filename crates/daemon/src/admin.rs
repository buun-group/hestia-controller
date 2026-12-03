//! The owner's routes for agents and approvals: allow an agent in (its token shown once), revoke it, list approvals,
//! and approve or deny one. Approving runs the action as confirmed, with both names in the audit log.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use hestia_proto::{AgentsResponse, Approval, ApprovalStatus, ApprovalsResponse, DecideRequest, NewAgentRequest, NewAgentResponse};

use crate::api::{ApiError, AppState, blocking};
use crate::error::DaemonError;
use crate::run;
use crate::{agents, approvals};

/// `GET /v1/agents`.
pub async fn agents(State(state): State<AppState>) -> Result<Json<AgentsResponse>, ApiError> {
    let store = state.store.clone();
    let agents = blocking(move || agents::list(&store)).await?;
    Ok(Json(AgentsResponse { agents, endpoint: state.mcp_endpoint.to_string() }))
}

/// `POST /v1/agents`.
pub async fn new_agent(State(state): State<AppState>, Json(request): Json<NewAgentRequest>) -> Result<Json<NewAgentResponse>, ApiError> {
    let store = state.store.clone();
    let made = tokio::task::spawn_blocking(move || agents::create(&store, &request.name))
        .await
        .map_err(|error| ApiError(StatusCode::INTERNAL_SERVER_ERROR, format!("store task failed: {error}")))?;
    let (agent, token) = made.map_err(invalid)?;
    tracing::info!(agent = %agent.name, id = agent.id, "agent allowed in");
    Ok(Json(NewAgentResponse { agent, token, endpoint: state.mcp_endpoint.to_string() }))
}

/// `DELETE /v1/agents/{id}`.
pub async fn revoke_agent(State(state): State<AppState>, Path(id): Path<i64>) -> Result<StatusCode, ApiError> {
    let store = state.store.clone();
    if blocking(move || agents::revoke(&store, id)).await? {
        tracing::info!(id, "agent revoked");
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError(StatusCode::NOT_FOUND, format!("there is no agent {id} to revoke")))
    }
}

/// `GET /v1/approvals`.
pub async fn approvals(State(state): State<AppState>) -> Result<Json<ApprovalsResponse>, ApiError> {
    let store = state.store.clone();
    Ok(Json(ApprovalsResponse { approvals: blocking(move || approvals::list(&store)).await? }))
}

/// `POST /v1/approvals/{id}`: approve and run, or deny.
pub async fn decide(State(state): State<AppState>, Path(id): Path<i64>, Json(request): Json<DecideRequest>) -> Result<Json<Approval>, ApiError> {
    let status = if request.approve { ApprovalStatus::Approved } else { ApprovalStatus::Denied };
    let store = state.store.clone();
    let claimed = tokio::task::spawn_blocking(move || approvals::claim(&store, id, status))
        .await
        .map_err(|error| ApiError(StatusCode::INTERNAL_SERVER_ERROR, format!("store task failed: {error}")))?
        .map_err(|error| ApiError(StatusCode::CONFLICT, error.to_string()))?;
    if !request.approve {
        tracing::info!(id, agent = %claimed.agent, "approval denied");
        return Ok(Json(claimed));
    }

    let actor = format!("agent: {}, approved by the owner", claimed.agent);
    let store = state.store.clone();
    let payload = blocking(move || approvals::payload(&store, id)).await?;
    let ran = match payload.as_deref().map(serde_json::from_str::<serde_json::Value>) {
        Some(Ok(object)) if object.get(crate::fleet::spawn::PAYLOAD_KEY).is_some() => spawn_approved(&state, &object, &actor).await,
        Some(Ok(object)) => run::apply(&state, claimed.resource.provider(), &object, &actor, true).await,
        Some(Err(error)) => Err(run::RunError::Internal(format!("the approval's object could not be read: {error}"))),
        None => run::run(&state, &claimed.resource, &claimed.action, &actor, true).await,
    };
    let (ok, outcome) = match ran {
        Ok(ran) => (ran.result.ok, ran.result.message),
        Err(error) => (false, error.to_string()),
    };
    let store = state.store.clone();
    let finished = blocking(move || approvals::finish(&store, id, ok, &outcome)).await?;
    finished.map(Json).ok_or_else(|| ApiError(StatusCode::NOT_FOUND, format!("approval {id} vanished while it ran")))
}

/// Starts the agent run an approval asked for, now the owner said yes. It is placed as any other, but never files a
/// second approval: with every slot still busy it fails, and the owner sees why.
async fn spawn_approved(state: &AppState, object: &serde_json::Value, actor: &str) -> Result<run::Ran, run::RunError> {
    use crate::fleet::spawn::{self, Ask, Spawned};
    let ask: Ask = serde_json::from_value(object[spawn::PAYLOAD_KEY].clone())
        .map_err(|error| run::RunError::Internal(format!("the approval's ask could not be read: {error}")))?;
    match spawn::spawn(state, &ask, actor, false).await {
        Ok(Spawned::Started(started)) => Ok(run::Ran {
            result: hestia_core::ActionResult { ok: true, message: format!("Agent run {} is starting on {}.", started.id, started.provider) },
            audit_id: 0,
        }),
        Ok(Spawned::Filed(_)) => Err(run::RunError::Internal("the run was filed again instead of started".to_owned())),
        Err(error) => Err(run::RunError::Provider(error.to_string())),
    }
}

/// A refusal the owner can fix, such as a blank name, as 400; anything else as 500.
fn invalid(error: DaemonError) -> ApiError {
    match error {
        DaemonError::Invalid(reason) => ApiError(StatusCode::BAD_REQUEST, reason),
        other => ApiError(StatusCode::INTERNAL_SERVER_ERROR, other.to_string()),
    }
}
