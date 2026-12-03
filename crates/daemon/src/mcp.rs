//! The Model Context Protocol endpoint, so Claude (or any MCP client) can work the lab for the owner. JSON-RPC 2.0 over
//! Streamable HTTP, answered as plain JSON; no server-sent stream. Each agent carries its own token, made in the
//! desktop client. The tools themselves are in `tools.rs`.

use axum::Json;
use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::agents::{self, Agent};
use crate::api::{ApiError, AppState, bearer, blocking};
use crate::tools;

/// The protocol versions this server speaks, newest first. A client asking for another gets the newest.
const VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];
/// The server's name in the `initialize` answer.
const SERVER_NAME: &str = "hestia";
/// What the server tells the agent once, at `initialize`.
const INSTRUCTIONS: &str = "Hestia controls an on-premises lab: network, storage, hypervisors and machines. \
Start with list_resources, then get_resource for detail and the actions a resource offers now. \
run_action runs safe actions at once. A destructive action (reboot, power off, disable) is not run: it becomes an approval \
the owner answers in the Hestia app; tell the owner, then check it with get_approval. Always give a clear reason. \
Every action is in the audit log under this agent's name.";
/// Origins a browser may call from. Anything else is refused, against DNS rebinding.
const LOCAL_ORIGINS: [&str; 3] = ["http://localhost", "http://127.0.0.1", "http://[::1]"];

/// JSON-RPC's error codes.
mod code {
    /// The body is not JSON-RPC.
    pub const INVALID_REQUEST: i64 = -32600;
    /// No such method.
    pub const METHOD_NOT_FOUND: i64 = -32601;
    /// The parameters are wrong.
    pub const INVALID_PARAMS: i64 = -32602;
}

/// One JSON-RPC message from the agent.
#[derive(Deserialize)]
struct Message {
    /// Absent on a notification.
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

/// Lets in a request that carries a valid agent token and, from a browser, a local origin.
pub async fn require_agent(State(state): State<AppState>, mut request: Request, next: Next) -> Response {
    if let Some(origin) = request.headers().get(header::ORIGIN).and_then(|value| value.to_str().ok())
        && !LOCAL_ORIGINS.iter().any(|local| origin == *local || origin.starts_with(&format!("{local}:")))
    {
        return ApiError(StatusCode::FORBIDDEN, format!("origin {origin} may not call Hestia's MCP endpoint")).into_response();
    }
    let presented = bearer(request.headers()).to_owned();
    let store = state.store.clone();
    match blocking(move || agents::authenticate(&store, &presented)).await {
        Ok(Some(agent)) => {
            request.extensions_mut().insert(agent);
            next.run(request).await
        }
        Ok(None) => ApiError(
            StatusCode::UNAUTHORIZED,
            "missing, wrong or revoked agent token. Make one in the Hestia app under Settings, Agents, and send Authorization: Bearer <token>.".to_owned(),
        )
        .into_response(),
        Err(error) => error.into_response(),
    }
}

/// `GET` and `DELETE /mcp`: this server keeps no stream and no session.
pub async fn no_stream() -> StatusCode {
    StatusCode::METHOD_NOT_ALLOWED
}

/// `POST /mcp`: one JSON-RPC message.
pub async fn handle(State(state): State<AppState>, axum::Extension(agent): axum::Extension<Agent>, body: String) -> Response {
    let Ok(message) = serde_json::from_str::<Message>(&body) else {
        return Json(failure(&Value::Null, code::INVALID_REQUEST, "send one JSON-RPC 2.0 request object")).into_response();
    };
    let Some(id) = message.id else {
        return StatusCode::ACCEPTED.into_response();
    };
    let answer = match message.method.as_str() {
        "initialize" => success(&id, &initialize(&message.params)),
        "ping" => success(&id, &json!({})),
        "tools/list" => success(&id, &json!({ "tools": tools::catalogue() })),
        "tools/call" => match call(&state, &agent, &message.params).await {
            Ok(result) => success(&id, &result),
            Err(reason) => failure(&id, code::INVALID_PARAMS, &reason),
        },
        other => failure(&id, code::METHOD_NOT_FOUND, &format!("Hestia has no method {other:?}")),
    };
    Json(answer).into_response()
}

fn initialize(params: &Value) -> Value {
    let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or_default();
    let version = VERSIONS.iter().find(|known| **known == asked).unwrap_or(&VERSIONS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": SERVER_NAME, "title": "Hestia", "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS,
    })
}

/// Runs one tool. A tool that fails answers `isError` so the agent can read why; a call that is malformed is a
/// protocol error.
async fn call(state: &AppState, agent: &Agent, params: &Value) -> Result<Value, String> {
    let name = params.get("name").and_then(Value::as_str).ok_or("tools/call needs a tool name")?;
    let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
    if !tools::exists(name) {
        return Err(format!("Hestia has no tool {name:?}; tools/list names them"));
    }
    let (body, is_error) = match tools::run(state, agent, name, &arguments).await {
        Ok(value) => (value, false),
        Err(reason) => (json!({ "error": reason }), true),
    };
    let text = serde_json::to_string_pretty(&body).unwrap_or_default();
    Ok(json!({ "content": [{ "type": "text", "text": text }], "structuredContent": body, "isError": is_error }))
}

fn success(id: &Value, result: &Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn failure(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initialize_agrees_a_known_version_or_offers_the_newest() {
        assert_eq!(initialize(&json!({ "protocolVersion": "2025-06-18" }))["protocolVersion"], "2025-06-18");
        assert_eq!(initialize(&json!({ "protocolVersion": "1999-01-01" }))["protocolVersion"], VERSIONS[0]);
    }
}
