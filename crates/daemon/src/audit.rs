//! Audit rows for what the owner changes: who is let in, what is connected, what agents may do. Actions write theirs in
//! `run.rs`, reveals in `reveal.rs`. A row names what changed by its id and never carries a key.

use axum::http::HeaderMap;
use hestia_core::{ActionId, ResourceId, plain};
use hestia_proto::ACTOR;

use crate::api::AppState;
use crate::poller;
use crate::store::NewAudit;

/// Who a request that names no one acted as: every owner route takes the owner's token.
pub const OWNER: &str = "owner";
/// The longest name a client may give itself.
const MAX_ACTOR: usize = 80;

/// Who a request says it is, for its audit row.
pub fn actor(headers: &HeaderMap) -> String {
    let given = headers.get(ACTOR).and_then(|value| value.to_str().ok()).map(str::trim).filter(|value| !value.is_empty());
    given.map_or_else(|| OWNER.to_owned(), |name| plain(&name.chars().take(MAX_ACTOR).collect::<String>()))
}

/// Writes one row: `actor` did `action` to `kind:id`. The change is already made, so a failed write is logged, not
/// answered.
pub async fn record(state: &AppState, actor: &str, (kind, id): (&str, &str), action: &str, ok: bool, message: String) {
    let store = state.store.clone();
    let (actor, resource, action) = (actor.to_owned(), ResourceId::new(kind, id), ActionId(action.to_owned()));
    let written = tokio::task::spawn_blocking(move || {
        store.record_audit(&NewAudit { at: poller::now_ms(), actor: &actor, resource: &resource, action: &action, ok, message: &message })
    })
    .await;
    if !matches!(written, Ok(Ok(_))) {
        tracing::error!("an audit row could not be written");
    }
}
