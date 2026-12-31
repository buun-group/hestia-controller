//! Interactive sessions, Hestia's own cloud sessions on the owner's machines: the owner starts one from the window
//! (`POST /v1/fleet/sessions`), and attaches to it (`GET /v1/fleet/runs/{id}/terminal`), to watch Claude work and talk
//! to it in a terminal. The sandbox runs Claude Code interactive inside tmux, so leaving the terminal leaves the
//! session running, and attaching again picks it up. Each attach and detach writes an audit row.

use std::time::Instant;

use axum::Json;
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use hestia_proto::{ACTOR, AgentRun, RunStatus, SessionRequest, frame};
use hyper_util::rt::TokioIo;

use super::runs;
use super::spawn::{self, Ask, FleetError, Spawned};
use crate::api::{ApiError, AppState, blocking};
use crate::terminal::{SizeQuery, carry, clamp};

/// The owner, as the audit log names them when the window names no one.
const OWNER: &str = "owner";
/// The audit actions.
const ATTACH_ACTION: &str = "attach_session";

/// `POST /v1/fleet/sessions`: starts an interactive session on the idlest lent machine, or the one asked for.
pub async fn start(State(state): State<AppState>, headers: HeaderMap, Json(request): Json<SessionRequest>) -> Result<Json<AgentRun>, ApiError> {
    let who = actor(&headers);
    let ask = Ask {
        task: request.task,
        repo: request.repo,
        base: request.base.filter(|base| !base.trim().is_empty()),
        machine: request.machine.filter(|machine| !machine.trim().is_empty()),
        reason: String::new(),
        graphics: None,
        interactive: true,
    };
    match spawn::spawn(&state, &ask, &who, false).await {
        Ok(Spawned::Started(run)) => Ok(Json(run)),
        Ok(Spawned::Filed(_)) => Err(ApiError(StatusCode::CONFLICT, "Every slot is busy. Stop a run or raise the limit.".to_owned())),
        Err(FleetError::Invalid(reason)) => Err(ApiError(StatusCode::BAD_REQUEST, reason)),
        Err(FleetError::NoRoom(reason)) => Err(ApiError(StatusCode::CONFLICT, reason)),
        Err(FleetError::Internal(reason)) => Err(ApiError(StatusCode::INTERNAL_SERVER_ERROR, reason)),
    }
}

/// `GET /v1/fleet/runs/{id}/terminal`: attaches to a running session.
pub async fn open(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(size): Query<SizeQuery>,
    headers: HeaderMap,
    mut request: Request,
) -> Result<Response, ApiError> {
    let upgrade = headers.get(header::UPGRADE).and_then(|value| value.to_str().ok()).unwrap_or_default();
    if !upgrade.eq_ignore_ascii_case(frame::PROTOCOL) {
        return Err(ApiError(StatusCode::UPGRADE_REQUIRED, format!("open a terminal with Upgrade: {}.", frame::PROTOCOL)));
    }
    crate::quick::admit(&state, &headers, &format!("session {id}")).await?;
    let store = state.store.clone();
    let run = blocking(move || runs::get(&store, id)).await?.ok_or_else(|| ApiError(StatusCode::NOT_FOUND, format!("there is no run {id}.")))?;
    if !run.interactive {
        return Err(ApiError(StatusCode::CONFLICT, "This run is an agent working alone, with no session to attach to.".to_owned()));
    }
    if run.status != RunStatus::Running {
        let words = if run.status == RunStatus::Preparing { "is still starting; try again in a moment" } else { "has ended" };
        return Err(ApiError(StatusCode::CONFLICT, format!("Session {id} {words}.")));
    }
    let sandboxes = state
        .providers
        .owner(&run.provider)
        .filter(|provider| provider.sandboxes().is_some())
        .ok_or_else(|| ApiError(StatusCode::CONFLICT, format!("{} is no longer connected.", run.provider)))?;
    let Some(sandboxes) = sandboxes.sandboxes() else {
        return Err(ApiError(StatusCode::CONFLICT, format!("{} can no longer run sandboxes.", run.provider)));
    };
    let size = clamp(size.cols, size.rows);
    let (reader, writer) = sandboxes
        .attach(&super::sandbox(id), size.cols, size.rows)
        .await
        .map_err(|error| ApiError(StatusCode::BAD_GATEWAY, format!("Could not attach to session {id}: {error}")))?;
    let who = actor(&headers);
    spawn::audit(&state, &who, &run.provider, ATTACH_ACTION, &format!("Attached to session {id} on {}", run.branch)).await;
    let upgraded = hyper::upgrade::on(&mut request);
    tokio::spawn(async move {
        let started = Instant::now();
        let ended = match upgraded.await {
            Ok(upgraded) => carry(reader, writer, TokioIo::new(upgraded)).await,
            Err(error) => format!("the window left before the terminal opened ({error})"),
        };
        let minutes = started.elapsed().as_secs() / 60;
        spawn::audit(&state, &who, &run.provider, ATTACH_ACTION, &format!("Left session {id} after {minutes} min: {ended}")).await;
        super::watch::refresh(&state).await;
    });
    let mut response = StatusCode::SWITCHING_PROTOCOLS.into_response();
    response.headers_mut().insert(header::CONNECTION, HeaderValue::from_static("upgrade"));
    response.headers_mut().insert(header::UPGRADE, HeaderValue::from_static(frame::PROTOCOL));
    Ok(response)
}

/// Who the window says is at it, or the owner.
fn actor(headers: &HeaderMap) -> String {
    headers.get(ACTOR).and_then(|value| value.to_str().ok()).filter(|value| !value.is_empty()).unwrap_or(OWNER).to_owned()
}
