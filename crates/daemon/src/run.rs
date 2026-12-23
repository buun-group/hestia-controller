//! Running an action, the one way every caller does it: the desktop client through `/v1/actions/execute`, an agent
//! through MCP, and the owner approving an agent's request. Checks the resource offers the action now, refuses a
//! destructive one without confirmation, writes the
//! audit row, runs it, writes the outcome into the row, and wakes the poller.

use hestia_core::{Action, ActionId, ActionResult, ActionSpec, ResourceId, plain};
use serde_json::Value;
use thiserror::Error;

use crate::api::AppState;
use crate::poller;
use crate::store::NewAudit;

/// The action id a deploy is audited under.
pub const APPLY: &str = "apply";
/// What an audit row says from before an action runs until its outcome is known.
const STARTED: &str = "Started. No outcome was recorded.";

/// Why an action did not run, each saying what to do.
#[derive(Debug, Error)]
pub enum RunError {
    /// No provider owns the resource, or it is gone.
    #[error("{0}")]
    NotFound(String),
    /// The resource does not offer that action now.
    #[error("{0}")]
    NotOffered(String),
    /// The action is destructive and was not confirmed.
    #[error("{0}")]
    NeedsConfirmation(String),
    /// The provider failed; the audit row says so.
    #[error("{0}")]
    Provider(String),
    /// The daemon itself failed, such as the audit write.
    #[error("{0}")]
    Internal(String),
}

/// An action that ran: what came of it and its audit row.
pub struct Ran {
    /// What came of it.
    pub result: ActionResult,
    /// The audit row written.
    pub audit_id: i64,
}

/// The action `action` offers on `resource` now, if it does.
///
/// # Errors
/// When no provider owns the resource, or it does not offer the action now.
pub async fn offered(state: &AppState, resource: &ResourceId, action: &ActionId) -> Result<ActionSpec, RunError> {
    let provider = state.providers.owner(resource.provider()).ok_or_else(|| RunError::NotFound(format!("no provider owns {resource}")))?;
    let offered = provider.actions(resource).await.map_err(|error| RunError::NotFound(error.to_string()))?;
    offered.into_iter().find(|spec| &spec.id == action).ok_or_else(|| RunError::NotOffered(format!("{resource} does not offer {:?} now", action.0)))
}

/// Runs `action` on `resource` for `actor`. `confirmed` must be true for a destructive action.
///
/// # Errors
/// See [`RunError`]. A provider failure is still audited before it is answered.
pub async fn run(state: &AppState, resource: &ResourceId, action: &ActionId, actor: &str, confirmed: bool) -> Result<Ran, RunError> {
    let spec = offered(state, resource, action).await?;
    if spec.destructive && !confirmed {
        return Err(RunError::NeedsConfirmation(format!("{} is destructive: confirm it and send confirmed: true", spec.label)));
    }
    let provider = state.providers.owner(resource.provider()).ok_or_else(|| RunError::NotFound(format!("no provider owns {resource}")))?;
    let asked = Action { resource: resource.clone(), action: action.clone() };
    audited(state, resource, action, actor, provider.execute(asked)).await
}

/// Runs `work` between two writes of its audit row. The row is there before anything changes, so a daemon that stops
/// half way, or a caller that hangs up, still leaves a line; when it cannot be written, nothing runs.
async fn audited(
    state: &AppState,
    resource: &ResourceId,
    action: &ActionId,
    actor: &str,
    work: impl Future<Output = hestia_core::Result<ActionResult>>,
) -> Result<Ran, RunError> {
    let store = state.store.clone();
    let (row_resource, row_action, row_actor) = (resource.clone(), action.clone(), actor.to_owned());
    let audit_id = tokio::task::spawn_blocking(move || {
        store.record_audit(&NewAudit { at: poller::now_ms(), actor: &row_actor, resource: &row_resource, action: &row_action, ok: false, message: STARTED })
    })
    .await
    .map_err(|error| RunError::Internal(format!("nothing was run: the audit task failed: {error}")))?
    .map_err(|error| RunError::Internal(format!("nothing was run: its audit row could not be written: {error}")))?;

    let outcome = work.await;
    let (ok, message) = match &outcome {
        Ok(result) => (result.ok, result.message.clone()),
        Err(error) => (false, error.to_string()),
    };
    let store = state.store.clone();
    let closed = tokio::task::spawn_blocking(move || store.close_audit(audit_id, ok, &message)).await;
    if !matches!(closed, Ok(Ok(()))) {
        tracing::error!(audit_id, ok, "what came of an action could not be written to its audit row");
    }
    tracing::info!(audit_id, %resource, action = %action.0, actor, ok, "action run");
    state.nudge.notify_one();

    let result = outcome.map_err(|error| RunError::Provider(error.to_string()))?;
    Ok(Ran { result, audit_id })
}

/// What a manifest object is, for the audit log and for people: `Deployment/shop/web`.
pub fn object_name(object: &Value) -> String {
    let text = |pointer: &str| object.pointer(pointer).and_then(Value::as_str).unwrap_or_default().to_owned();
    [text("/kind"), text("/metadata/namespace"), text("/metadata/name")]
        .into_iter()
        .filter(|part| !part.is_empty())
        .map(|part| plain(&part))
        .collect::<Vec<_>>()
        .join("/")
}

/// Creates or updates `object` on provider `provider_id` for `actor`, the way a manifest deploys. It changes what runs,
/// so it always needs `confirmed`. Audited like an action, as `apply` on `<provider>:apply/<object>`.
///
/// # Errors
/// See [`RunError`]. A provider failure is still audited before it is answered.
pub async fn apply(state: &AppState, provider_id: &str, object: &Value, actor: &str, confirmed: bool) -> Result<Ran, RunError> {
    if !confirmed {
        return Err(RunError::NeedsConfirmation("deploying changes what runs: confirm it and send confirmed: true".to_owned()));
    }
    let provider = state.providers.owner(provider_id).ok_or_else(|| RunError::NotFound(format!("there is no connection {provider_id}")))?;
    let resource = ResourceId::new(provider_id, &format!("{APPLY}/{}", object_name(object)));
    audited(state, &resource, &ActionId(APPLY.to_owned()), actor, provider.apply(object)).await
}
