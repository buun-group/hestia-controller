//! Approvals: a destructive action an agent asked for, waiting for the owner. The owner approves it in the desktop
//! client, which runs it as confirmed and records both names in the audit log, or denies it. Unanswered, it lapses.
//! What it runs is kept beside what the owner was told it does, and a yes names the hash of it, so nothing can change
//! between the reading and the running.

use hestia_core::{ActionId, ActionSpec, Effect, ResourceId, plain};
use hestia_proto::{Approval, ApprovalStatus};
use rusqlite::{OptionalExtension, Row, params};

use crate::error::DaemonError;
use crate::fleet::spawn::PAYLOAD_KEY;
use crate::poller;
use crate::seal::to_hex;
use crate::store::{Store, from_sql_ms, serde_resource, to_sql_ms};

/// How long an approval waits for the owner, in milliseconds (thirty minutes).
pub const TTL_MS: u64 = 30 * 60 * 1000;
/// The decided approvals listed after the pending ones.
const RECENT_DECIDED: u32 = 20;
/// The longest reason kept, so a runaway agent cannot fill the screen.
const MAX_REASON: usize = 500;

const COLUMNS: &str = "id, agent, resource, resource_name, action, label, description, reason, requested_at, expires_at, status, ok, outcome, payload, effects";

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
    /// What it would really do, read from the payload. Empty for an action, whose description says it.
    pub effects: &'a [Effect],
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

/// The SHA-256 of what an approval runs: which one it is, on what, and the exact payload.
fn digest(id: i64, resource: &str, action: &str, payload: Option<&str>) -> String {
    let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
    for part in [id.to_string().as_str(), resource, action, payload.unwrap_or_default()] {
        // Each part's length first, so no two different sets of parts read the same.
        hash.update(&(part.len() as u64).to_be_bytes());
        hash.update(part.as_bytes());
    }
    to_hex(hash.finish().as_ref())
}

/// A payload as the owner reads it: the brief of an agent run, or the whole object, with nothing hidden in it.
fn readable(payload: &str) -> String {
    let parsed: Option<serde_json::Value> = serde_json::from_str(payload).ok();
    let brief = parsed.as_ref().and_then(|value| value.pointer(&format!("/{PAYLOAD_KEY}/task"))).and_then(|task| task.as_str().map(str::to_owned));
    let text = brief.or_else(|| parsed.and_then(|value| serde_json::to_string_pretty(&value).ok())).unwrap_or_else(|| payload.to_owned());
    text.lines().map(plain).collect::<Vec<_>>().join("\n")
}

/// An approval and the payload it runs.
fn from_row(row: &Row<'_>) -> rusqlite::Result<(Approval, Option<String>)> {
    let payload: Option<String> = row.get(13)?;
    let effects: Option<String> = row.get(14)?;
    let status = status_from(&row.get::<_, String>(10)?);
    let mut effects: Vec<Effect> = effects.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    if payload.is_some() && effects.is_empty() {
        effects.push(Effect::risk("Unknown", "This was asked before Hestia could say what it does. Read its full content before approving it."));
    }
    let approval = Approval {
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
        status,
        ok: row.get(11)?,
        outcome: row.get(12)?,
        effects,
        // A decided one is only a line of history; its content is not sent again.
        content: payload.as_deref().filter(|_| status == ApprovalStatus::Pending).map(readable),
        digest: digest(row.get(0)?, &row.get::<_, String>(2)?, &row.get::<_, String>(4)?, payload.as_deref()),
    };
    Ok((approval, payload))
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
    let reason = plain(&request.reason.trim().chars().take(MAX_REASON).collect::<String>());
    let effects = serde_json::to_string(request.effects).map_err(|error| DaemonError::Invalid(error.to_string()))?;
    let id = {
        let connection = store.lock();
        connection.execute(
            "INSERT INTO approval (agent, resource, resource_name, action, label, description, reason, requested_at, expires_at, status, payload, effects) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'pending', ?10, ?11)",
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
                request.payload,
                effects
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
    Ok(whole(store, id)?.map(|(approval, _)| approval))
}

/// One approval with the payload it runs, read together: the digest is of exactly that payload.
///
/// # Errors
/// When the read fails.
pub fn whole(store: &Store, id: i64) -> Result<Option<(Approval, Option<String>)>, DaemonError> {
    expire(store)?;
    Ok(store.lock().query_row(&format!("SELECT {COLUMNS} FROM approval WHERE id = ?1"), [id], from_row).optional()?)
}

/// Pending approvals, oldest first, then the latest decided, newest first.
///
/// # Errors
/// When the read fails.
pub fn list(store: &Store) -> Result<Vec<Approval>, DaemonError> {
    expire(store)?;
    let connection = store.lock();
    let mut pending = connection.prepare(&format!("SELECT {COLUMNS} FROM approval WHERE status = 'pending' ORDER BY id"))?;
    let mut all = pending.query_map([], |row| from_row(row).map(|(approval, _)| approval))?.collect::<Result<Vec<_>, _>>()?;
    let mut decided = connection.prepare(&format!("SELECT {COLUMNS} FROM approval WHERE status != 'pending' ORDER BY id DESC LIMIT ?1"))?;
    all.extend(decided.query_map([RECENT_DECIDED], |row| from_row(row).map(|(approval, _)| approval))?.collect::<Result<Vec<_>, _>>()?);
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
            &Request { agent: "Claude", resource: &resource, resource_name: "AP", spec: &spec(), reason: "It dropped clients.", payload: None, effects: &[] },
        )?;
        assert_eq!(filed.status, ApprovalStatus::Pending);
        let claimed = claim(&store, filed.id, ApprovalStatus::Approved)?;
        assert_eq!(claimed.status, ApprovalStatus::Approved);
        assert!(claim(&store, filed.id, ApprovalStatus::Denied).is_err(), "a decided approval was decided again");
        let done = finish(&store, filed.id, true, "Rebooted.")?;
        assert_eq!(done.and_then(|approval| approval.ok), Some(true));
        Ok(())
    }

    fn deploy(store: &Store, payload: &str, effects: &[Effect]) -> Result<Approval, DaemonError> {
        let resource = ResourceId::new("k3s", "apply/web");
        create(store, &Request { agent: "Claude", resource: &resource, resource_name: "web", spec: &spec(), reason: "", payload: Some(payload), effects })
    }

    #[test]
    fn the_digest_is_of_the_exact_payload() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        let filed = deploy(&store, r#"{"image":"nginx"}"#, &[Effect::risk("Host access", "x")])?;
        assert_eq!(filed.effects, vec![Effect::risk("Host access", "x")]);
        assert_eq!(filed.content.as_deref(), Some("{\n  \"image\": \"nginx\"\n}"));
        assert_eq!(
            whole(&store, filed.id)?.map(|(approval, payload)| (approval.digest, payload)),
            Some((filed.digest.clone(), Some(r#"{"image":"nginx"}"#.to_owned())))
        );
        store.lock().execute("UPDATE approval SET payload = ?1 WHERE id = ?2", params![r#"{"image":"evil"}"#, filed.id])?;
        assert_ne!(get(&store, filed.id)?.map(|approval| approval.digest), Some(filed.digest), "a changed payload kept its digest");
        Ok(())
    }

    #[test]
    fn nothing_hides_in_what_the_owner_reads() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        let filed = deploy(&store, "{\"agent_spawn\":{\"task\":\"Fix it.\\nThen \u{202e}stop.\"}}", &[])?;
        assert_eq!(filed.content.as_deref(), Some("Fix it.\nThen \\u{202e}stop."));
        assert!(filed.effects.iter().any(|effect| effect.risk), "content nobody read for the owner is marked");
        Ok(())
    }

    #[test]
    fn an_unanswered_approval_lapses() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        let resource = ResourceId::new("lab", "device/ap");
        let filed =
            create(&store, &Request { agent: "Claude", resource: &resource, resource_name: "AP", spec: &spec(), reason: "", payload: None, effects: &[] })?;
        store.lock().execute("UPDATE approval SET expires_at = 0 WHERE id = ?1", [filed.id])?;
        assert_eq!(get(&store, filed.id)?.map(|approval| approval.status), Some(ApprovalStatus::Expired));
        Ok(())
    }
}
