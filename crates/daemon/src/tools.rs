//! The tools an agent can call over MCP. Reading is free. `run_action` runs a safe action at once, as the agent; a
//! destructive one becomes an approval for the owner, never a run. Every name and schema here is what the agent sees.

use hestia_core::{ActionId, Resource};
use serde_json::{Value, json};

use crate::agents::Agent;
use crate::api::{AppState, parse_resource};
use crate::approvals::{self, Request};
use crate::import::{self, Who};
use crate::{manifest, poller, run};

/// The audit lines `read_audit` gives when the agent does not say.
const DEFAULT_AUDIT: u32 = 20;
/// The history `metric_history` covers when the agent does not say, and the most it may ask for, in hours.
const DEFAULT_HOURS: u64 = 24;
const MAX_HOURS: u64 = 168;
/// The most samples one history answer holds; longer spans are thinned evenly.
const MAX_SAMPLES: usize = 120;
/// Milliseconds in an hour.
const HOUR_MS: u64 = 3_600_000;

/// Every tool, as `tools/list` answers it.
pub fn catalogue() -> Value {
    let resource = json!({ "type": "string", "description": "A resource id from list_resources, such as lab:vm/101." });
    let mut tools = json!([
        {
            "name": "list_resources",
            "title": "List resources",
            "description": "Every provider (network, storage, hypervisor, machine) and the resources it has, with health. Filter by provider id, kind or a word in the name.",
            "inputSchema": { "type": "object", "properties": {
                "provider": { "type": "string", "description": "Only this provider's resources." },
                "kind": { "type": "string", "description": "Only this kind, such as vm, host, device, volume, port." },
                "query": { "type": "string", "description": "Only names containing this, ignoring case." }
            } },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "get_resource",
            "title": "Get a resource",
            "description": "One resource: its properties, current readings and the actions it offers now, each marked destructive or not.",
            "inputSchema": { "type": "object", "properties": { "resource": resource }, "required": ["resource"] },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "metric_history",
            "title": "Metric history",
            "description": "One reading over time, such as cpu or temperature, for spotting trends. Up to seven days.",
            "inputSchema": { "type": "object", "properties": {
                "resource": resource,
                "metric": { "type": "string", "description": "The metric key from get_resource, such as cpu." },
                "hours": { "type": "integer", "minimum": 1, "maximum": MAX_HOURS, "description": "How far back. Default 24." }
            }, "required": ["resource", "metric"] },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "run_action",
            "title": "Run an action",
            "description": "Runs an action get_resource lists. A safe one runs now. A destructive one is NOT run: it becomes an approval the owner answers in the Hestia app; tell the owner and check it with get_approval.",
            "inputSchema": { "type": "object", "properties": {
                "resource": resource,
                "action": { "type": "string", "description": "The action id, such as start or reboot." },
                "reason": { "type": "string", "description": "Why, in a sentence the owner will read." }
            }, "required": ["resource", "action", "reason"] },
            "annotations": { "destructiveHint": true, "openWorldHint": true }
        },
        {
            "name": "get_approval",
            "title": "Check an approval",
            "description": "Where an approval run_action filed stands: pending, approved (with the outcome), denied or expired.",
            "inputSchema": { "type": "object", "properties": { "id": { "type": "integer" } }, "required": ["id"] },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "plan_manifest",
            "title": "Plan a manifest",
            "description": "Checks a Hestia manifest (YAML: version 1, deploy and actions lists; docs/manifests.md) and answers what each step would do, changing nothing. Plan before apply_manifest.",
            "inputSchema": { "type": "object", "properties": { "yaml": { "type": "string", "description": "The manifest." } }, "required": ["yaml"] },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "apply_manifest",
            "title": "Apply a manifest",
            "description": "Applies a manifest plan_manifest passed. Safe actions run now. Deploys and destructive actions are NOT run: each becomes an approval the owner answers in the Hestia app. Connections cannot be added by an agent.",
            "inputSchema": { "type": "object", "properties": {
                "yaml": { "type": "string", "description": "The manifest." },
                "reason": { "type": "string", "description": "Why, in a sentence the owner will read on each approval." }
            }, "required": ["yaml", "reason"] },
            "annotations": { "destructiveHint": true, "openWorldHint": true }
        },
        {
            "name": "read_audit",
            "title": "Read the audit log",
            "description": "The latest actions anyone ran, newest first: who, what, on which resource, and whether it worked.",
            "inputSchema": { "type": "object", "properties": { "limit": { "type": "integer", "minimum": 1, "maximum": 200 } } },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "list_alerts",
            "title": "List alerts",
            "description": "What is wrong in the lab now, worst first: providers not answering, resources down or degraded, readings near their limit. Start here when asked what needs attention.",
            "inputSchema": { "type": "object", "properties": {} },
            "annotations": { "readOnlyHint": true }
        }
    ]);
    if let Some(tools) = tools.as_array_mut() {
        tools.extend(crate::fleet::tools::catalogue());
        tools.extend(crate::dashboards::tools::catalogue());
    }
    tools
}

/// Whether a tool by that name exists.
pub fn exists(name: &str) -> bool {
    catalogue().as_array().is_some_and(|tools| tools.iter().any(|tool| tool["name"] == name))
}

/// Runs a tool for `agent`.
///
/// # Errors
/// A sentence for the agent: what was wrong and what to try.
pub async fn run(state: &AppState, agent: &Agent, name: &str, arguments: &Value) -> Result<Value, String> {
    if let Some(ran) = crate::fleet::tools::run(state, agent, name, arguments).await {
        return ran;
    }
    if let Some(ran) = crate::dashboards::tools::run(state, agent, name, arguments).await {
        return ran;
    }
    match name {
        "list_resources" => Ok(list_resources(state, arguments).await),
        "get_resource" => get_resource(state, arguments).await,
        "metric_history" => metric_history(state, arguments).await,
        "run_action" => run_action(state, agent, arguments).await,
        "get_approval" => get_approval(state, arguments).await,
        "read_audit" => read_audit(state, arguments).await,
        "list_alerts" => Ok(json!({ "alerts": state.snapshot.read().await.alerts })),
        "plan_manifest" => manifest(state, agent, arguments, false).await,
        "apply_manifest" => manifest(state, agent, arguments, true).await,
        other => Err(format!("Hestia has no tool {other:?}")),
    }
}

fn text<'a>(arguments: &'a Value, key: &str) -> Result<&'a str, String> {
    arguments.get(key).and_then(Value::as_str).filter(|value| !value.trim().is_empty()).ok_or_else(|| format!("{key} is required"))
}

fn summary(resource: &Resource) -> Value {
    json!({ "id": resource.id, "name": resource.name, "kind": resource.kind, "health": resource.health, "parent": resource.parent })
}

async fn list_resources(state: &AppState, arguments: &Value) -> Value {
    let provider = arguments.get("provider").and_then(Value::as_str);
    let kind = arguments.get("kind").and_then(Value::as_str);
    let query = arguments.get("query").and_then(Value::as_str).map(str::to_lowercase);
    let snapshot = state.snapshot.read().await;
    let providers: Vec<Value> = snapshot
        .providers
        .iter()
        .filter(|entry| provider.is_none_or(|id| entry.info.id == id))
        .map(|entry| {
            let resources: Vec<Value> = entry
                .resources
                .iter()
                .filter(|resource| kind.is_none_or(|kind| json!(resource.kind) == kind))
                .filter(|resource| query.as_ref().is_none_or(|query| resource.name.to_lowercase().contains(query)))
                .map(summary)
                .collect();
            json!({ "id": entry.info.id, "label": entry.info.label, "kind": entry.info.kind, "health": entry.health, "error": entry.error, "resources": resources })
        })
        .collect();
    json!({ "polled_at": snapshot.polled_at, "providers": providers })
}

async fn get_resource(state: &AppState, arguments: &Value) -> Result<Value, String> {
    let id = parse_resource(text(arguments, "resource")?).map_err(|error| error.1)?;
    let (resource, metrics) = {
        let snapshot = state.snapshot.read().await;
        let entry = snapshot.providers.iter().find(|entry| entry.info.id == id.provider()).ok_or_else(|| format!("no provider owns {id}"))?;
        let resource = entry.resources.iter().find(|resource| resource.id == id).cloned().ok_or_else(|| format!("{id} is not in the latest poll"))?;
        let metrics: Vec<Value> = entry
            .metrics
            .iter()
            .filter(|metric| metric.resource == id)
            .map(|metric| json!({ "key": metric.key.0, "label": metric.label, "value": metric.value, "unit": metric.unit, "max": metric.max }))
            .collect();
        (resource, metrics)
    };
    let provider = state.providers.owner(id.provider()).ok_or_else(|| format!("no provider owns {id}"))?;
    let actions = provider.actions(&id).await.map_err(|error| error.to_string())?;
    Ok(json!({ "resource": resource, "metrics": metrics, "actions": actions }))
}

async fn metric_history(state: &AppState, arguments: &Value) -> Result<Value, String> {
    let id = parse_resource(text(arguments, "resource")?).map_err(|error| error.1)?;
    let key = text(arguments, "metric")?.to_owned();
    let hours = arguments.get("hours").and_then(Value::as_u64).unwrap_or(DEFAULT_HOURS).clamp(1, MAX_HOURS);
    let since = poller::now_ms().saturating_sub(hours * HOUR_MS);
    let store = state.store.clone();
    let (row_id, row_key) = (id.clone(), key.clone());
    let samples = tokio::task::spawn_blocking(move || store.metric_history(&row_id, &row_key, since, MAX_SAMPLES))
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())?;
    let samples: Vec<Value> = samples.into_iter().map(|(at, value)| json!([at, value])).collect();
    Ok(json!({ "resource": id, "metric": key, "hours": hours, "samples": samples, "format": "[unix_ms, value]" }))
}

async fn run_action(state: &AppState, agent: &Agent, arguments: &Value) -> Result<Value, String> {
    let id = parse_resource(text(arguments, "resource")?).map_err(|error| error.1)?;
    let action = ActionId(text(arguments, "action")?.to_owned());
    let reason = text(arguments, "reason")?.to_owned();
    let spec = run::offered(state, &id, &action).await.map_err(|error| error.to_string())?;

    if !spec.destructive {
        let ran = run::run(state, &id, &action, &agent.actor(), false).await.map_err(|error| error.to_string())?;
        return Ok(json!({ "status": "done", "ok": ran.result.ok, "message": ran.result.message, "audit_id": ran.audit_id }));
    }

    let resource_name = {
        let snapshot = state.snapshot.read().await;
        snapshot
            .providers
            .iter()
            .flat_map(|entry| &entry.resources)
            .find(|resource| resource.id == id)
            .map_or_else(|| id.to_string(), |resource| resource.name.clone())
    };
    let store = state.store.clone();
    let agent_name = agent.name.clone();
    let approval = tokio::task::spawn_blocking(move || {
        approvals::create(
            &store,
            &Request { agent: &agent_name, resource: &id, resource_name: &resource_name, spec: &spec, reason: &reason, payload: None, effects: &[] },
        )
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(|error| error.to_string())?;
    tracing::info!(approval = approval.id, agent = %agent.name, action = %approval.action.0, "approval requested");
    Ok(json!({
        "status": "pending_approval",
        "approval_id": approval.id,
        "expires_at": approval.expires_at,
        "message": format!("{} on {} is destructive, so it waits for the owner to approve it in the Hestia app. Tell the owner, then check get_approval with id {}.", approval.label, approval.resource_name, approval.id),
    }))
}

async fn manifest(state: &AppState, agent: &Agent, arguments: &Value, apply: bool) -> Result<Value, String> {
    let parsed = manifest::parse(text(arguments, "yaml")?).map_err(|error| error.to_string())?;
    let reason = if apply { text(arguments, "reason")? } else { "" };
    let report = import::import(state, &parsed, &Who::Agent { agent, reason }, apply, false).await.map_err(|error| error.1)?;
    serde_json::to_value(&report).map_err(|error| error.to_string())
}

async fn get_approval(state: &AppState, arguments: &Value) -> Result<Value, String> {
    let id = arguments.get("id").and_then(Value::as_i64).ok_or("id is required")?;
    let store = state.store.clone();
    let found = tokio::task::spawn_blocking(move || approvals::get(&store, id)).await.map_err(|error| error.to_string())?.map_err(|error| error.to_string())?;
    let approval = found.ok_or_else(|| format!("there is no approval {id}"))?;
    let mut told = serde_json::to_value(approval).map_err(|error| error.to_string())?;
    // What the owner reads and confirms is between the owner and the daemon; the agent wrote it and gets where it stands.
    if let Some(fields) = told.as_object_mut() {
        for field in ["effects", "content", "digest"] {
            fields.remove(field);
        }
    }
    Ok(told)
}

async fn read_audit(state: &AppState, arguments: &Value) -> Result<Value, String> {
    let limit = arguments.get("limit").and_then(Value::as_u64).map_or(DEFAULT_AUDIT, |limit| u32::try_from(limit).unwrap_or(u32::MAX));
    let store = state.store.clone();
    let entries =
        tokio::task::spawn_blocking(move || store.recent_audit(limit)).await.map_err(|error| error.to_string())?.map_err(|error| error.to_string())?;
    Ok(json!({ "entries": entries }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_has_a_name_a_description_and_an_object_schema() {
        let tools = catalogue();
        let tools = tools.as_array().map(Vec::as_slice).unwrap_or_default();
        assert_eq!(tools.len(), 20);
        for tool in tools {
            assert!(tool["name"].is_string() && tool["description"].is_string(), "{tool}");
            assert_eq!(tool["inputSchema"]["type"], "object", "{tool}");
        }
        assert!(exists("run_action") && exists("spawn_agent") && exists("wait_agent") && exists("save_dashboard"));
        assert!(!exists("rm_rf"));
    }
}
