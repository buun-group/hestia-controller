//! Approvals: a destructive action an agent asked for, waiting for the owner. The owner approves it in the desktop
//! client, which runs it as confirmed and records both names in the audit log, or denies it. Unanswered, it lapses.

use hestia_core::{ActionId, ActionSpec, ResourceId};
use hestia_proto::{Approval, ApprovalStatus};
use rusqlite::{OptionalExtension, Row, params};

use crate::error::DaemonError;
use crate::poller;
use crate::store::{Store, from_sql_ms, serde_resource, to_sql_ms};

/// How long an approval waits for the owner, in milliseconds (thirty minutes).
pub const TTL_MS: u64 = 30 * 60 * 1000;
/// The decided approvals listed after the pending ones.
const RECENT_DECIDED: u32 = 20;
/// The longest reason kept, so a runaway agent cannot fill the screen.
const MAX_REASON: usize = 500;

const COLUMNS: &str = "id, agent, resource, resource_name, action, label, description, reason, requested_at, expires_at, status, ok, outcome";

/// What an agent asks for.
pub struct Request<'a> {
    /// The agent's name.
    pub agent: &'a str,
    /// The resource.
    pub resource: &'a ResourceId,
    /// The resource's name, for people.
    pub resource_name: &'a str,
    /// The action, as the provider offers it.
    pub spec: &'a ActionSpec,
    /// Why, in the agent's words.
    pub reason: &'a str,
    /// What to run when it is approved, beyond the action: a manifest object to deploy, as JSON. None for an action.
    pub payload: Option<&'a str>,
}

fn status_text(status: ApprovalStatus) -> &'static str {
    match status {
        ApprovalStatus::Pending => "pending",
        ApprovalStatus::Approved => "approved",
        ApprovalStatus::Denied => "denied",
        ApprovalStatus::Expired => "expired",
    }
}

fn status_from(text: &str) -> ApprovalStatus {
    match text {
        "approved" => ApprovalStatus::Approved,
        "denied" => ApprovalStatus::Denied,
        "expired" => ApprovalStatus::Expired,
        _ => ApprovalStatus::Pending,
    }
}

fn from_row(row: &Row<'_>) -> rusqlite::Result<Approval> {
    Ok(Approval {
        id: row.get(0)?,
        agent: row.get(1)?,
        resource: serde_resource(&row.get::<_, String>(2)?),
        resource_name: row.get(3)?,
        action: ActionId(row.get(4)?),
        label: row.get(5)?,
        description: row.get(6)?,
        reason: row.get(7)?,
        requested_at: from_sql_ms(row.get(8)?),
        expires_at: from_sql_ms(row.get(9)?),
        status: status_from(&row.get::<_, String>(10)?),
        ok: row.get(11)?,
        outcome: row.get(12)?,
    })
}

/// Marks every pending approval past its time as expired.
fn expire(store: &Store) -> Result<(), DaemonError> {
    store.lock().execute("UPDATE approval SET status = 'expired' WHERE status = 'pending' AND expires_at < ?1", [to_sql_ms(poller::now_ms())])?;
    Ok(())
}

/// Files a request and answers it, pending.
///
/// # Errors
/// When the write fails.
pub fn create(store: &Store, request: &Request<'_>) -> Result<Approval, DaemonError> {
    let now = poller::now_ms();
    let reason: String = request.reason.trim().chars().take(MAX_REASON).collect();
    let id = {
        let connection = store.lock();
        connection.execute(
            "INSERT INTO approval (agent, resource, resource_name, action, label, description, reason, requested_at, expires_at, status, payload) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'pending', ?10)",
            params![
                request.agent,
                request.resource.as_str(),
                request.resource_name,
                request.spec.id.0,
                request.spec.label,
                request.spec.description,
                reason,
                to_sql_ms(now),
                to_sql_ms(now + TTL_MS),
                request.payload
            ],
        )?;
        connection.last_insert_rowid()
    };
    get(store, id)?.ok_or_else(|| DaemonError::Invalid(format!("approval {id} vanished as it was made")))
}

/// One approval, brought up to date.
///
/// # Errors
/// When the read fails.
pub fn get(store: &Store, id: i64) -> Result<Option<Approval>, DaemonError> {
    expire(store)?;
    Ok(store.lock().query_row(&format!("SELECT {COLUMNS} FROM approval WHERE id = ?1"), [id], from_row).optional()?)
}

/// What an approval runs beyond its action, such as a manifest object to deploy.
///
/// # Errors
/// When the read fails.
pub fn payload(store: &Store, id: i64) -> Result<Option<String>, DaemonError> {
    Ok(store.lock().query_row("SELECT payload FROM approval WHERE id = ?1", [id], |row| row.get(0)).optional()?.flatten())
}

/// Pending approvals, oldest first, then the latest decided, newest first.
///
/// # Errors
/// When the read fails.
pub fn list(store: &Store) -> Result<Vec<Approval>, DaemonError> {
    expire(store)?;
    let connection = store.lock();
    let mut pending = connection.prepare(&format!("SELECT {COLUMNS} FROM approval WHERE status = 'pending' ORDER BY id"))?;
    let mut all = pending.query_map([], from_row)?.collect::<Result<Vec<_>, _>>()?;
    let mut decided = connection.prepare(&format!("SELECT {COLUMNS} FROM approval WHERE status != 'pending' ORDER BY id DESC LIMIT ?1"))?;
    all.extend(decided.query_map([RECENT_DECIDED], from_row)?.collect::<Result<Vec<_>, _>>()?);
    Ok(all)
}

/// Claims a pending approval for deciding, so two clicks cannot run it twice. Answers it, or why it cannot be decided.
///
/// # Errors
/// When it does not exist, is no longer pending, or the write fails.
pub fn claim(store: &Store, id: i64, status: ApprovalStatus) -> Result<Approval, DaemonError> {
    expire(store)?;
    let changed = store.lock().execute("UPDATE approval SET status = ?1 WHERE id = ?2 AND status = 'pending'", params![status_text(status), id])?;
    let approval = get(store, id)?.ok_or_else(|| DaemonError::Invalid(format!("there is no approval {id}")))?;
    if changed == 0 {
        return Err(DaemonError::Invalid(format!("approval {id} is already {}", status_text(approval.status))));
    }
    Ok(approval)
}

/// Records what came of an approved action.
///
/// # Errors
/// When the write fails.
pub fn finish(store: &Store, id: i64, ok: bool, outcome: &str) -> Result<Option<Approval>, DaemonError> {
    store.lock().execute("UPDATE approval SET ok = ?1, outcome = ?2 WHERE id = ?3", params![ok, outcome, id])?;
    get(store, id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> ActionSpec {
        ActionSpec { id: ActionId("reboot".into()), label: "Reboot".into(), description: "Restarts it.".into(), destructive: true }
    }

    #[test]
    fn an_approval_is_decided_once() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        let resource = ResourceId::new("lab", "device/ap");
        let filed = create(
            &store,
            &Request { agent: "Claude", resource: &resource, resource_name: "AP", spec: &spec(), reason: "It dropped clients.", payload: None },
        )?;
        assert_eq!(filed.status, ApprovalStatus::Pending);
        let claimed = claim(&store, filed.id, ApprovalStatus::Approved)?;
        assert_eq!(claimed.status, ApprovalStatus::Approved);
        assert!(claim(&store, filed.id, ApprovalStatus::Denied).is_err(), "a decided approval was decided again");
        let done = finish(&store, filed.id, true, "Rebooted.")?;
        assert_eq!(done.and_then(|approval| approval.ok), Some(true));
        Ok(())
    }

    #[test]
    fn an_unanswered_approval_lapses() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        let resource = ResourceId::new("lab", "device/ap");
        let filed = create(&store, &Request { agent: "Claude", resource: &resource, resource_name: "AP", spec: &spec(), reason: "", payload: None })?;
        store.lock().execute("UPDATE approval SET expires_at = 0 WHERE id = ?1", [filed.id])?;
        assert_eq!(get(&store, filed.id)?.map(|approval| approval.status), Some(ApprovalStatus::Expired));
        Ok(())
    }
}
