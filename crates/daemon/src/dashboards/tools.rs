//! The MCP tools for dashboards, so an agent can write one from the data Hestia has: read the guide, list and read
//! the dashboards, check YAML, and save it. Saving is not destructive (a dashboard only shows data), so it runs as the
//! agent at once and is audited under its name; removing one is left to the owner, in the app.

use serde_json::{Value, json};

use super::{find, infos, parse, save};
use crate::agents::Agent;
use crate::api::{AppState, blocking};

/// The schema reference, as the agent reads it.
const GUIDE: &str = include_str!("../../../../docs/dashboards.md");

/// The dashboard tools, for `tools/list`.
pub fn catalogue() -> Vec<Value> {
    let yaml = json!({ "type": "string", "description": "The dashboard's YAML. dashboard_guide has the schema." });
    vec![
        json!({
            "name": "dashboard_guide",
            "title": "Dashboard guide",
            "description": "How a Hestia dashboard is written in YAML: every widget, the selector that picks resources, and examples. Read it before writing one, then use list_resources and get_resource for the ids, kinds and metric keys to point at.",
            "inputSchema": { "type": "object", "properties": {} },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "list_dashboards",
            "title": "List dashboards",
            "description": "Every dashboard the owner has: id and name.",
            "inputSchema": { "type": "object", "properties": {} },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "get_dashboard",
            "title": "Get a dashboard",
            "description": "One dashboard's YAML, to change it.",
            "inputSchema": { "type": "object", "properties": { "id": { "type": "string" } }, "required": ["id"] },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "check_dashboard",
            "title": "Check a dashboard",
            "description": "Checks dashboard YAML without saving it: answers ok, or what to fix and where.",
            "inputSchema": { "type": "object", "properties": { "yaml": yaml }, "required": ["yaml"] },
            "annotations": { "readOnlyHint": true }
        }),
        json!({
            "name": "save_dashboard",
            "title": "Save a dashboard",
            "description": "Saves dashboard YAML: as a new dashboard, or over dashboard id when given. It shows in the Hestia app at once. Check it first with check_dashboard.",
            "inputSchema": { "type": "object", "properties": {
                "yaml": yaml,
                "id": { "type": "string", "description": "The dashboard to replace, from list_dashboards. Left out, a new one is made." }
            }, "required": ["yaml"] }
        }),
    ]
}

/// Runs a dashboard tool for `agent`, or `None` when `name` is not one.
pub async fn run(state: &AppState, agent: &Agent, name: &str, arguments: &Value) -> Option<Result<Value, String>> {
    let yaml = || arguments.get("yaml").and_then(Value::as_str).map(str::to_owned).ok_or_else(|| "yaml is required".to_owned());
    let id = || arguments.get("id").and_then(Value::as_str).map(str::trim).filter(|id| !id.is_empty()).map(str::to_owned);
    Some(match name {
        "dashboard_guide" => Ok(json!({ "guide": GUIDE })),
        "list_dashboards" => {
            let store = state.store.clone();
            blocking(move || infos(&store)).await.map(|dashboards| json!({ "dashboards": dashboards })).map_err(|error| error.1)
        }
        "get_dashboard" => match id() {
            Some(wanted) => {
                find(state, &wanted).await.map(|doc| json!({ "id": doc.info.id, "name": doc.info.name, "yaml": doc.source })).map_err(|error| error.1)
            }
            None => Err("id is required".to_owned()),
        },
        "check_dashboard" => {
            yaml().and_then(|yaml| parse(&yaml).map(|dashboard| json!({ "ok": true, "widgets": dashboard.widgets.len() })).map_err(|error| error.to_string()))
        }
        "save_dashboard" => match yaml() {
            Ok(yaml) => {
                let replacing = id();
                if let Some(wanted) = &replacing
                    && let Err(error) = find(state, wanted).await
                {
                    return Some(Err(error.1));
                }
                save(state, replacing, yaml, &agent.actor())
                    .await
                    .map(|doc| json!({ "id": doc.info.id, "name": doc.info.name, "saved": true }))
                    .map_err(|error| error.1)
            }
            Err(why) => Err(why),
        },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_example_in_the_guide_passes_the_check() {
        let blocks: Vec<&str> = GUIDE.split("```yaml\n").skip(1).filter_map(|rest| rest.split("```").next()).collect();
        assert!(blocks.len() >= 2);
        for block in blocks {
            assert!(parse(block).is_ok(), "{block}: {:?}", parse(block).err());
        }
    }

    #[test]
    fn the_apps_starter_dashboard_passes_the_check() {
        // The window's New dashboard sends this text; read it from the client's copy so the two never drift.
        let copy = include_str!("../../../client-gpui/src/copy/dashboards.rs");
        let starter = copy.split("DASHBOARD_STARTER: &str = \"").nth(1).and_then(|rest| rest.split("\";").next()).unwrap_or_default();
        assert!(starter.contains("widgets:"), "the starter was not found in the client's copy");
        assert!(parse(starter).is_ok(), "{:?}", parse(starter).err());
    }
}
