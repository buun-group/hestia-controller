//! Importing a manifest: plan every step, then, when asked, apply them in order. The owner imports from the app, which
//! confirms the steps that change what runs before it applies; an agent imports over MCP, where safe steps run and
//! risky ones wait for the owner's approval. A manifest with a failed step is never applied, so a typo does not leave
//! half a lab set up. Each step runs through `run.rs` or `connections.rs`, so it is audited like any other.

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use hestia_core::{ActionId, Effect, ResourceId, plain};
use hestia_proto::{ConnectionInfo, ConnectionRequest, ImportReport, ImportRequest, ImportStep, StepKind, StepOutcome};
use serde_json::Value;

use crate::agents::Agent;
use crate::api::{ApiError, AppState, blocking, parse_resource};
use crate::manifest::{self, Connection, Manifest};
use crate::{audit, connections, quick, registry, run, saved, steps};

/// Who imports, which decides what runs at once.
pub enum Who<'a> {
    /// The owner, from the app, named as the audit log names them.
    Owner(String),
    /// An agent, with its reason for the approvals it files.
    Agent {
        /// The agent.
        agent: &'a Agent,
        /// Why, in its words.
        reason: &'a str,
    },
}

/// The work a planned step does when applied.
pub enum Work {
    /// Nothing: it is skipped or failed.
    Nothing,
    /// Add this connection.
    Connect(ConnectionRequest),
    /// Put this object on the connection named by id or label.
    Deploy {
        /// The connection, by id or label.
        connection: String,
        /// The object.
        object: Value,
    },
    /// Run this action.
    Act {
        /// The resource.
        resource: ResourceId,
        /// The action.
        action: ActionId,
    },
}

/// A step with the work it does.
pub struct Planned {
    /// The step as the report shows it.
    pub step: ImportStep,
    /// What it does when applied.
    pub work: Work,
}

/// `POST /v1/import`.
pub async fn route(State(state): State<AppState>, headers: HeaderMap, Json(request): Json<ImportRequest>) -> Result<Json<ImportReport>, ApiError> {
    let parsed = manifest::parse(&request.yaml).map_err(|error| ApiError(StatusCode::BAD_REQUEST, error.to_string()))?;
    let actor = audit::actor(&headers);
    if request.apply && request.confirmed {
        // Only a manifest whose steps the owner had to confirm is held to the lock, as a single action is.
        quick::admit_change(&state, &headers, request.code.as_deref(), "apply this manifest").await?;
    }
    Ok(Json(import(&state, &parsed, &Who::Owner(format!("{actor} (manifest)")), request.apply, request.confirmed).await?))
}

/// Plans `parsed`, and applies it when `apply` is true and nothing failed.
///
/// # Errors
/// When the store cannot be read.
pub async fn import(state: &AppState, parsed: &Manifest, who: &Who<'_>, apply: bool, confirmed: bool) -> Result<ImportReport, ApiError> {
    let mut planned = plan(state, parsed, who).await?;
    let failed = planned.iter().any(|item| item.step.outcome == StepOutcome::Failed);
    let unconfirmed =
        matches!(who, Who::Owner(_)) && !confirmed && planned.iter().any(|item| item.step.destructive && item.step.outcome == StepOutcome::Planned);
    if !apply || failed || unconfirmed {
        if apply && unconfirmed && !failed {
            for item in planned.iter_mut().filter(|item| item.step.destructive && item.step.outcome == StepOutcome::Planned) {
                item.step.outcome = StepOutcome::NeedsConfirmation;
            }
        }
        return Ok(ImportReport { applied: false, steps: planned.into_iter().map(|item| item.step).collect() });
    }
    let mut done = Vec::with_capacity(planned.len());
    for item in planned {
        done.push(steps::apply(state, item, who).await);
    }
    Ok(ImportReport { applied: true, steps: done })
}

fn step(kind: StepKind, target: String, destructive: bool, outcome: StepOutcome, message: impl Into<String>) -> ImportStep {
    ImportStep { kind, target, destructive, outcome, message: message.into(), effects: Vec::new() }
}

fn failed(kind: StepKind, target: String, message: impl Into<String>) -> Planned {
    Planned { step: step(kind, target, false, StepOutcome::Failed, message), work: Work::Nothing }
}

/// Checks every step without changing anything.
async fn plan(state: &AppState, parsed: &Manifest, who: &Who<'_>) -> Result<Vec<Planned>, ApiError> {
    let store = state.store.clone();
    let mut known: Vec<ConnectionInfo> = state.configured.to_vec();
    known.extend(blocking(move || saved::list(&store)).await?);
    let mut out = Vec::with_capacity(parsed.steps());
    for connection in &parsed.connections {
        out.push(plan_connection(connection, &known, who, &state.own_variables));
    }
    let labels: Vec<&str> = parsed.connections.iter().map(|connection| connection.label.as_str()).collect();
    for deploy in &parsed.deploy {
        let exists = steps::provider(state, &deploy.connection);
        let coming = parsed.connections.iter().find(|connection| connection.label.eq_ignore_ascii_case(&deploy.connection));
        for object in &deploy.objects {
            let target = format!("{} on {}", run::object_name(object), deploy.connection);
            let effects = match (&exists, coming) {
                (Some(provider), _) => Some(provider.review(object)),
                (None, Some(connection)) => Some(registry::review(&connection.adapter, object)),
                (None, None) => None,
            };
            out.push(if let Some(effects) = effects {
                let note = if exists.is_some() { "Will create or update it." } else { "Will create or update it once its connection above is added." };
                let work = Work::Deploy { connection: deploy.connection.clone(), object: object.clone() };
                let step = ImportStep { effects, ..step(StepKind::Deploy, target, true, StepOutcome::Planned, note) };
                Planned { step, work }
            } else {
                failed(StepKind::Deploy, target, format!("there is no connection {:?}. Add it first, or list it under connections.", deploy.connection))
            });
        }
    }
    for action in &parsed.actions {
        let target = format!("{} {}", action.resource, action.action);
        let Ok(resource) = parse_resource(&action.resource) else {
            out.push(failed(StepKind::Action, target, format!("{:?} is not a resource id. Write it like pve:qemu/101.", action.resource)));
            continue;
        };
        let id = ActionId(action.action.clone());
        if state.providers.owner(resource.provider()).is_none() && labels.iter().any(|label| connections::slug(label) == resource.provider()) {
            let work = Work::Act { resource, action: id };
            out.push(Planned {
                step: step(StepKind::Action, target, true, StepOutcome::Planned, "Checked when it runs, after its connection is added."),
                work,
            });
            continue;
        }
        out.push(match run::offered(state, &resource, &id).await {
            Ok(spec) => {
                let note = if spec.destructive { format!("{}: {}", spec.label, spec.description) } else { format!("{}.", spec.label) };
                Planned { step: step(StepKind::Action, target, spec.destructive, StepOutcome::Planned, note), work: Work::Act { resource, action: id } }
            }
            Err(error) => failed(StepKind::Action, target, error.to_string()),
        });
    }
    Ok(out)
}

fn plan_connection(connection: &Connection, known: &[ConnectionInfo], who: &Who<'_>, own: &[String]) -> Planned {
    let target = connection.label.clone();
    if matches!(who, Who::Agent { .. }) {
        return failed(StepKind::Connection, target, "connections need a key, so only the owner adds them, in the app or with a manifest there.");
    }
    if !registry::known(&connection.adapter) {
        return failed(StepKind::Connection, target, format!("there is no adapter {:?}. This daemon has {}.", connection.adapter, registry::names()));
    }
    let url = connection.url.clone().or_else(|| registry::default_url(&connection.adapter)).unwrap_or_default();
    let same = known
        .iter()
        .find(|info| info.adapter == connection.adapter && (info.label.eq_ignore_ascii_case(&connection.label) || info.url.as_deref() == Some(url.as_str())));
    if let Some(info) = same {
        return Planned {
            step: step(StepKind::Connection, target, false, StepOutcome::Skipped, format!("Already connected as {}.", info.id)),
            work: Work::Nothing,
        };
    }
    if url.is_empty() {
        return failed(StepKind::Connection, target, "it needs a url.");
    }
    if own.iter().any(|name| name.eq_ignore_ascii_case(connection.secret_env.trim())) {
        return failed(
            StepKind::Connection,
            target,
            format!(
                "{} holds one of Hestia's own keys, which is never sent to a connection. Name the variable that holds this device's key.",
                connection.secret_env
            ),
        );
    }
    let secret = if registry::needs_secret(&connection.adapter, &url) {
        std::env::var(&connection.secret_env).ok().filter(|value| !value.trim().is_empty())
    } else {
        Some(String::new())
    };
    let Some(secret) = secret else {
        return failed(
            StepKind::Connection,
            target,
            format!("{} is not set where the daemon runs. Set it, restart the daemon, and import again.", connection.secret_env),
        );
    };
    let fingerprint = match connection.fingerprint.as_deref().map(registry::read_fingerprint) {
        Some(Some(text)) => Some(text),
        Some(None) => return failed(StepKind::Connection, target, "its fingerprint is not a SHA-256 fingerprint."),
        None if registry::needs_pin(&connection.adapter, &url) => {
            return failed(
                StepKind::Connection,
                target,
                "it needs the certificate's fingerprint: openssl s_client -connect HOST:PORT </dev/null | openssl x509 -noout -fingerprint -sha256",
            );
        }
        None => None,
    };
    let request = ConnectionRequest {
        adapter: connection.adapter.clone(),
        label: connection.label.clone(),
        url,
        account: connection.account.clone(),
        secret,
        fingerprint,
        via: None,
        credential: None,
        code: None,
    };
    // Adding it sends a key from the daemon's environment to an address the file names, so the owner confirms both.
    let note = if connection.secret_env.is_empty() {
        format!("Will connect to {}, then add it.", plain(&request.url))
    } else {
        format!("Will send the key in {} to {}, then add it.", plain(&connection.secret_env), plain(&request.url))
    };
    let mut step = step(StepKind::Connection, target, true, StepOutcome::Planned, note);
    step.effects.push(Effect::risk("Sends", &format!("the key in {} to {}", connection.secret_env, request.url)));
    if connection.secret_env.is_empty() {
        step.effects.clear();
    }
    Planned { step, work: Work::Connect(request) }
}
