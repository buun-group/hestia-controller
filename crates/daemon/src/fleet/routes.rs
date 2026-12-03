//! The owner's API for compute agents: read the limits, the runs and whether the keys are set; change the limits; keep
//! or forget the Claude and git tokens (they go in, never out); stop a run. Behind the owner's token only: an agent can
//! never reach these.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use hestia_proto::{AgentRun, FleetKey, FleetKeyRequest, FleetResponse, FleetSettings};

use super::runs;
use super::spawn::{self, FleetError};
use crate::api::{ApiError, AppState, blocking};

/// The most agents allowed across every machine, so a typo cannot start a hundred.
const MAX_TOTAL: u32 = 32;
/// The most cores and MiB an agent may be given.
const MAX_CPUS: f32 = 64.0;
const MAX_MEMORY_MIB: u32 = 256 * 1024;
/// The longest an agent may be allowed to run, in minutes (a day).
const MAX_MINUTES: u32 = 24 * 60;
/// The owner, as the audit log names them.
const OWNER: &str = "owner";

/// `GET /v1/fleet`.
pub async fn get(State(state): State<AppState>) -> Result<Json<FleetResponse>, ApiError> {
    let store = state.store.clone();
    let (settings, runs) = blocking(move || Ok((runs::settings(&store)?, runs::list(&store)?))).await?;
    Ok(Json(FleetResponse {
        settings,
        claude_key: state.secrets.get(super::CLAUDE_SECRET).is_some(),
        git_key: state.secrets.get(super::GIT_SECRET).is_some(),
        runs,
        github: Some(super::github::link(&state).await?),
        environments: {
            let store = state.store.clone();
            blocking(move || super::environments::list(&store)).await?
        },
    }))
}

/// `PUT /v1/fleet`: keeps the limits after checking them.
pub async fn put(State(state): State<AppState>, Json(settings): Json<FleetSettings>) -> Result<Json<FleetSettings>, ApiError> {
    let bad = |reason: &str| Err(ApiError(StatusCode::BAD_REQUEST, reason.to_owned()));
    if settings.max_total == 0 || settings.max_total > MAX_TOTAL {
        return bad("The most agents at once must be between 1 and 32.");
    }
    if !(settings.cpus > 0.0 && settings.cpus <= MAX_CPUS) || settings.memory_mib < 512 || settings.memory_mib > MAX_MEMORY_MIB {
        return bad("Give each agent between 0.1 and 64 cores, and between 512 MiB and 256 GiB of memory.");
    }
    if settings.max_minutes == 0 || settings.max_minutes > MAX_MINUTES {
        return bad("An agent may run between 1 minute and a day.");
    }
    if settings.workers.iter().any(|worker| worker.max == 0) {
        return bad("Each machine lent to agents must take at least one.");
    }
    for worker in &settings.workers {
        let can = state.providers.owner(&worker.provider).is_some_and(|provider| provider.sandboxes().is_some());
        if !can {
            return Err(ApiError(StatusCode::BAD_REQUEST, format!("{} cannot start sandboxes. Lend a Linux machine connection.", worker.provider)));
        }
    }
    let store = state.store.clone();
    let kept = settings.clone();
    blocking(move || runs::save_settings(&store, &kept)).await?;
    tracing::info!(machines = settings.workers.len(), max = settings.max_total, "compute agent limits changed");
    Ok(Json(settings))
}

/// `PUT /v1/fleet/keys`: keeps a key, or forgets it when the value is empty.
pub async fn put_key(State(state): State<AppState>, Json(request): Json<FleetKeyRequest>) -> Result<StatusCode, ApiError> {
    let id = match request.key {
        FleetKey::Claude => super::CLAUDE_SECRET,
        FleetKey::Git => super::GIT_SECRET,
    };
    let value = request.value.trim();
    if value.contains(['\n', '\r']) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "A token is one line. Paste it again without line breaks.".to_owned()));
    }
    let (secrets, store) = (state.secrets.clone(), state.store.clone());
    let (id, value, git) = (id.to_owned(), value.to_owned(), request.key == FleetKey::Git);
    blocking(move || {
        if git {
            super::account::forget_account(&store)?;
        }
        if value.is_empty() { secrets.remove(&id) } else { secrets.put(&id, &value) }
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /v1/fleet/runs/{id}/cancel`.
pub async fn cancel(State(state): State<AppState>, Path(id): Path<i64>) -> Result<Json<AgentRun>, ApiError> {
    spawn::cancel(&state, id, OWNER).await.map(Json).map_err(|error| match error {
        FleetError::Invalid(reason) => ApiError(StatusCode::CONFLICT, reason),
        FleetError::NoRoom(reason) | FleetError::Internal(reason) => ApiError(StatusCode::INTERNAL_SERVER_ERROR, reason),
    })
}
