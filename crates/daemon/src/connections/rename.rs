//! `PATCH /v1/connections/{id}`: renames a connection added in the app, as the sidebar's double click asks. Its id
//! stays, so its history, alerts and icon stay with it; the poller picks the new name up at once.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use hestia_core::plain;
use hestia_proto::{ConnectionInfo, RenameRequest};

use super::{CONNECTION, MAX_LABEL, find_saved, rebuild};
use crate::api::{ApiError, AppState, blocking};
use crate::{audit, saved};

/// Renames connection `id`, and rebuilds its provider under the new name.
pub async fn rename(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<RenameRequest>,
) -> Result<Json<ConnectionInfo>, ApiError> {
    let label = request.label.trim().to_owned();
    if label.is_empty() || label.chars().count() > MAX_LABEL {
        return Err(ApiError(StatusCode::BAD_REQUEST, format!("give a name of 1 to {MAX_LABEL} characters.")));
    }
    let mut info = find_saved(&state, &id).await?;
    info.label = label;
    let (store, secrets, renamed) = (state.store.clone(), state.secrets.clone(), info.clone());
    let provider = blocking(move || {
        saved::set_label(&store, &renamed.id, &renamed.label)?;
        rebuild(&store, &secrets, &renamed)
    })
    .await?;
    state.providers.put(provider);
    state.nudge.notify_one();
    audit::record(&state, &audit::actor(&headers), (CONNECTION, &id), "rename", true, format!("Renamed {id} to {}.", plain(&info.label))).await;
    Ok(Json(info))
}
