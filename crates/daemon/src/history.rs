//! `POST /v1/history`: a resource's readings over the last hour, day or week, from the samples the poller keeps, for
//! the charts on its page in the window.

use axum::Json;
use axum::extract::State;
use hestia_proto::{HISTORY_MAX_HOURS, HistoryRequest, HistoryResponse, Series};

use crate::api::{ApiError, AppState, blocking};
use crate::poller;

/// An hour, in milliseconds.
const HOUR_MS: u64 = 60 * 60 * 1000;
/// The most samples one series answers: about one for every two pixels of a wide chart.
const MAX_SAMPLES: usize = 240;

/// Answers every reading the resource has in the latest poll, each with its samples since `hours` ago.
pub async fn route(State(state): State<AppState>, Json(request): Json<HistoryRequest>) -> Result<Json<HistoryResponse>, ApiError> {
    let hours = request.hours.clamp(1, HISTORY_MAX_HOURS);
    let keys: Vec<String> = {
        let snapshot = state.snapshot.read().await;
        snapshot
            .providers
            .iter()
            .flat_map(|entry| &entry.metrics)
            .filter(|metric| metric.resource == request.resource)
            .map(|metric| metric.key.0.clone())
            .collect()
    };
    let since = poller::now_ms().saturating_sub(hours * HOUR_MS);
    let store = state.store.clone();
    let resource = request.resource;
    let series = blocking(move || {
        keys.into_iter()
            .map(|key| store.metric_history(&resource, &key, since, MAX_SAMPLES).map(|samples| Series { key, samples }))
            .collect::<Result<Vec<_>, _>>()
    })
    .await?;
    Ok(Json(HistoryResponse { series }))
}
