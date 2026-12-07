//! Dashboards: the owner's routes, and the storage MCP's dashboard tools share. Each is kept as the YAML written, in
//! the `dashboard` table, after `check.rs` passes it; every answer carries the parsed [`Dashboard`] too. Saving and
//! removing are audited, with who did it.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use hestia_core::{ActionId, ResourceId};
use hestia_proto::{Dashboard, DashboardDoc, DashboardInfo, DashboardSource, DashboardsResponse};
use rusqlite::{OptionalExtension, params};

use crate::api::{ApiError, AppState, blocking};
use crate::error::DaemonError;
use crate::store::{NewAudit, Store, from_sql_ms, to_sql_ms};
use crate::{connections, poller};

mod check;
pub mod tools;
mod yaml;

pub use check::parse;

/// The audit trail's provider and resource prefix for dashboards.
const AUDIT_PROVIDER: &str = "hestia";
/// The audit actions.
const SAVED: &str = "dashboard.save";
const REMOVED: &str = "dashboard.remove";
/// What the owner's own routes are audited as.
const OWNER: &str = "owner";
/// Ids a dashboard never takes, because a route's path uses them.
const RESERVED: [&str; 1] = ["check"];

/// `GET /v1/dashboards`.
pub async fn list(State(state): State<AppState>) -> Result<Json<DashboardsResponse>, ApiError> {
    let store = state.store.clone();
    Ok(Json(DashboardsResponse { dashboards: blocking(move || infos(&store)).await? }))
}

/// `POST /v1/dashboards`: makes a dashboard from YAML, or from the dashboard the app built.
pub async fn create(State(state): State<AppState>, Json(body): Json<DashboardSource>) -> Result<Json<DashboardDoc>, ApiError> {
    Ok(Json(save(&state, None, yaml_of(body)?, OWNER).await?))
}

/// `POST /v1/dashboards/check`: the parsed dashboard, or what to fix; nothing is kept.
pub async fn check(Json(body): Json<DashboardSource>) -> Result<Json<Dashboard>, ApiError> {
    Ok(Json(parse(&yaml_of(body)?).map_err(refused)?))
}

/// The YAML a body carries: its own, or the dashboard the app built, written out.
fn yaml_of(body: DashboardSource) -> Result<String, ApiError> {
    match body.dashboard {
        Some(dashboard) => yaml::write(&dashboard).map_err(refused),
        None => Ok(body.source),
    }
}

/// `GET /v1/dashboards/{id}`.
pub async fn get(State(state): State<AppState>, Path(id): Path<String>) -> Result<Json<DashboardDoc>, ApiError> {
    Ok(Json(find(&state, &id).await?))
}

/// `PUT /v1/dashboards/{id}`: replaces a dashboard's YAML.
pub async fn put(State(state): State<AppState>, Path(id): Path<String>, Json(body): Json<DashboardSource>) -> Result<Json<DashboardDoc>, ApiError> {
    find(&state, &id).await?;
    Ok(Json(save(&state, Some(id), yaml_of(body)?, OWNER).await?))
}

/// `DELETE /v1/dashboards/{id}`.
pub async fn remove(State(state): State<AppState>, Path(id): Path<String>) -> Result<StatusCode, ApiError> {
    let doc = find(&state, &id).await?;
    let store = state.store.clone();
    blocking(move || {
        store.lock().execute("DELETE FROM dashboard WHERE id = ?1", [&doc.info.id])?;
        audit(&store, OWNER, &doc.info.id, REMOVED, &format!("Removed the dashboard {}.", doc.info.name))
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Checks `source` and keeps it: as dashboard `id`, or as a new one named from its YAML. `actor` is audited.
///
/// # Errors
/// 400 with what to fix when the YAML does not pass; 500 when the database fails.
pub async fn save(state: &AppState, id: Option<String>, source: String, actor: &str) -> Result<DashboardDoc, ApiError> {
    let dashboard = parse(&source).map_err(refused)?;
    let (store, actor) = (state.store.clone(), actor.to_owned());
    blocking(move || {
        let at = poller::now_ms();
        let name = dashboard.name.trim().to_owned();
        let id = if let Some(id) = id {
            id
        } else {
            let taken: Vec<String> = infos(&store)?.into_iter().map(|info| info.id).chain(RESERVED.map(str::to_owned)).collect();
            connections::unique_id(&name, "dashboard", &taken)
        };
        store.lock().execute(
            "INSERT INTO dashboard (id, name, source, updated_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (id) DO UPDATE SET name = excluded.name, source = excluded.source, updated_at = excluded.updated_at",
            params![id, name, source, to_sql_ms(at)],
        )?;
        audit(&store, &actor, &id, SAVED, &format!("Saved the dashboard {name}."))?;
        Ok(DashboardDoc { info: DashboardInfo { id, name, updated_at: at }, source, dashboard })
    })
    .await
}

/// Dashboard `id`, parsed.
///
/// # Errors
/// 404 when there is none.
pub async fn find(state: &AppState, id: &str) -> Result<DashboardDoc, ApiError> {
    let (store, wanted) = (state.store.clone(), id.to_owned());
    let found = blocking(move || {
        let row = store
            .lock()
            .query_row("SELECT id, name, source, updated_at FROM dashboard WHERE id = ?1", [&wanted], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?, row.get::<_, i64>(3)?))
            })
            .optional()?;
        Ok(row)
    })
    .await?;
    let (id, name, source, updated) =
        found.ok_or_else(|| ApiError(StatusCode::NOT_FOUND, format!("there is no dashboard {id}. GET /v1/dashboards lists them.")))?;
    // Kept YAML passed when it was saved; should a newer daemon read it differently, the error names the dashboard.
    let dashboard = parse(&source).map_err(|error| ApiError(StatusCode::INTERNAL_SERVER_ERROR, format!("the dashboard {id} no longer reads: {error}")))?;
    Ok(DashboardDoc { info: DashboardInfo { id, name, updated_at: from_sql_ms(updated) }, source, dashboard })
}

/// Every dashboard, by name.
///
/// # Errors
/// When the database cannot be read.
pub fn infos(store: &Store) -> Result<Vec<DashboardInfo>, DaemonError> {
    let connection = store.lock();
    let mut statement = connection.prepare("SELECT id, name, updated_at FROM dashboard ORDER BY name COLLATE NOCASE")?;
    let rows = statement.query_map([], |row| Ok(DashboardInfo { id: row.get(0)?, name: row.get(1)?, updated_at: from_sql_ms(row.get(2)?) }))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// A YAML problem, as a 400 the writer can fix.
#[expect(clippy::needless_pass_by_value, reason = "used as map_err's function")]
fn refused(error: DaemonError) -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, error.to_string())
}

fn audit(store: &Store, actor: &str, id: &str, action: &str, message: &str) -> Result<(), DaemonError> {
    let (resource, action) = (ResourceId::new(AUDIT_PROVIDER, &format!("dashboard/{id}")), ActionId(action.to_owned()));
    store.record_audit(&NewAudit { at: poller::now_ms(), actor, resource: &resource, action: &action, ok: true, message })?;
    Ok(())
}
