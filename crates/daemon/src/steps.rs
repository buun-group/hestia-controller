//! Applying one planned manifest step: add the connection, deploy the object, or run the action. For an agent, a step
//! that changes what runs files an approval instead, carrying the object so approving it deploys exactly what was
//! asked.

use std::sync::Arc;

use hestia_core::{ActionId, ActionSpec, Effect, Provider, ResourceId};
use hestia_proto::{ImportStep, StepOutcome};

use crate::agents::Agent;
use crate::api::AppState;
use crate::approvals::{self, Request};
use crate::connections;
use crate::import::{Planned, Who, Work};
use crate::run;

/// The provider a manifest names, by id or label.
pub fn provider(state: &AppState, name: &str) -> Option<Arc<dyn Provider>> {
    let all = state.providers.current();
    all.iter().find(|provider| provider.info().id == name).or_else(|| all.iter().find(|provider| provider.info().label.eq_ignore_ascii_case(name))).cloned()
}

fn finish(mut step: ImportStep, outcome: StepOutcome, message: String) -> ImportStep {
    step.outcome = outcome;
    step.message = message;
    step
}

/// Applies one planned step and answers what came of it.
pub async fn apply(state: &AppState, planned: Planned, who: &Who<'_>) -> ImportStep {
    let Planned { step, work } = planned;
    match work {
        Work::Nothing => step,
        Work::Connect(request) => match connections::create(
            state,
            &request,
            &match who {
                Who::Owner(actor) => actor.clone(),
                Who::Agent { agent, .. } => agent.actor(),
            },
        )
        .await
        {
            Ok(info) => finish(step, StepOutcome::Done, format!("Added as {}.", info.id)),
            Err(error) => finish(step, StepOutcome::Failed, error.1),
        },
        Work::Deploy { connection, object } => {
            let Some(target) = provider(state, &connection) else {
                return finish(step, StepOutcome::Failed, format!("there is no connection {connection:?}."));
            };
            let provider_id = target.info().id;
            match who {
                Who::Owner(actor) => match run::apply(state, &provider_id, &object, actor, true).await {
                    Ok(ran) => finish(step, if ran.result.ok { StepOutcome::Done } else { StepOutcome::Failed }, ran.result.message),
                    Err(error) => finish(step, StepOutcome::Failed, error.to_string()),
                },
                Who::Agent { agent, reason } => {
                    let name = run::object_name(&object);
                    let resource = ResourceId::new(&provider_id, &format!("{}/{name}", run::APPLY));
                    let spec = ActionSpec {
                        id: ActionId(run::APPLY.to_owned()),
                        label: "Deploy".to_owned(),
                        description: format!("Creates or updates {name} on {}.", target.info().label),
                        destructive: true,
                    };
                    // Read from the object that is filed, not from the plan, so the owner reads what will run.
                    let effects = target.review(&object);
                    file(state, step, agent, &resource, &name, &spec, reason, Some((object.to_string(), effects))).await
                }
            }
        }
        Work::Act { resource, action } => {
            let spec = match run::offered(state, &resource, &action).await {
                Ok(spec) => spec,
                Err(error) => return finish(step, StepOutcome::Failed, error.to_string()),
            };
            let actor = match who {
                Who::Agent { agent, reason } if spec.destructive => {
                    let name = resource.to_string();
                    return file(state, step, agent, &resource, &name, &spec, reason, None).await;
                }
                Who::Agent { agent, .. } => agent.actor(),
                Who::Owner(actor) => actor.clone(),
            };
            match run::run(state, &resource, &action, &actor, true).await {
                Ok(ran) => finish(step, if ran.result.ok { StepOutcome::Done } else { StepOutcome::Failed }, ran.result.message),
                Err(error) => finish(step, StepOutcome::Failed, error.to_string()),
            }
        }
    }
}

#[expect(clippy::too_many_arguments, reason = "each is one field of the approval; a struct would only rename them")]
async fn file(
    state: &AppState,
    step: ImportStep,
    agent: &Agent,
    resource: &ResourceId,
    name: &str,
    spec: &ActionSpec,
    reason: &str,
    payload: Option<(String, Vec<Effect>)>,
) -> ImportStep {
    let store = state.store.clone();
    let (agent_name, resource, name, spec, reason) = (agent.name.clone(), resource.clone(), name.to_owned(), spec.clone(), reason.to_owned());
    let filed = tokio::task::spawn_blocking(move || {
        let (payload, effects) = payload.unzip();
        approvals::create(
            &store,
            &Request {
                agent: &agent_name,
                resource: &resource,
                resource_name: &name,
                spec: &spec,
                reason: &reason,
                payload: payload.as_deref(),
                effects: &effects.unwrap_or_default(),
            },
        )
    })
    .await;
    match filed {
        Ok(Ok(approval)) => {
            tracing::info!(approval = approval.id, agent = %agent.name, "approval requested by a manifest");
            finish(step, StepOutcome::AwaitingApproval, format!("Waits for the owner to approve it in the Hestia app (approval {}).", approval.id))
        }
        Ok(Err(error)) => finish(step, StepOutcome::Failed, error.to_string()),
        Err(error) => finish(step, StepOutcome::Failed, format!("approval task failed: {error}")),
    }
}
