//! The `icon` table: the icon the owner chose for a connection or SSH login, by `connection:<id>` or `shell:<id>`.
//! Kept apart from both tables, so a connection from `config.toml` can carry one too. Calls block.

use std::collections::HashMap;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use hestia_proto::{ConnectionInfo, IconRequest, Saved, ShellInfo, valid_icon};

use crate::api::{ApiError, AppState, blocking};
use crate::error::DaemonError;
use crate::store::Store;

/// The key a saved thing's icon is kept under.
#[must_use]
pub fn target(saved: &Saved) -> String {
    match saved {
        Saved::Connection(id) => format!("connection:{id}"),
        Saved::Shell(id) => format!("shell:{id}"),
    }
}

/// Every chosen icon, by target.
///
/// # Errors
/// When the read fails.
pub fn all(store: &Store) -> Result<HashMap<String, String>, DaemonError> {
    let connection = store.lock();
    let mut statement = connection.prepare("SELECT target, value FROM icon")?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Sets `saved`'s icon, or clears it with none.
///
/// # Errors
/// When the write fails.
pub fn set(store: &Store, saved: &Saved, icon: Option<&str>) -> Result<(), DaemonError> {
    let key = target(saved);
    match icon {
        Some(icon) => store.lock().execute("INSERT INTO icon (target, value) VALUES (?1, ?2) ON CONFLICT(target) DO UPDATE SET value = ?2", [&key, icon])?,
        None => store.lock().execute("DELETE FROM icon WHERE target = ?1", [&key])?,
    };
    Ok(())
}

/// Fills each connection's icon from `icons`.
pub fn fill_connections(connections: &mut [ConnectionInfo], icons: &HashMap<String, String>) {
    for info in connections {
        info.icon = icons.get(&target(&Saved::Connection(info.id.clone()))).cloned();
    }
}

/// Fills each login's icon from `icons`.
pub fn fill_shells(shells: &mut [ShellInfo], icons: &HashMap<String, String>) {
    for info in shells {
        info.icon = icons.get(&target(&Saved::Shell(info.id.clone()))).cloned();
    }
}

/// `PUT /v1/icons`: sets or clears the icon a connection or SSH login shows.
pub async fn put(State(state): State<AppState>, Json(request): Json<IconRequest>) -> Result<StatusCode, ApiError> {
    if let Some(icon) = request.icon.as_deref()
        && !valid_icon(icon)
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, format!("{icon} is not an icon name: use logo:<brand> or icon:<glyph>.")));
    }
    let store = state.store.clone();
    blocking(move || set(&store, &request.target, request.icon.as_deref())).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_icon_is_set_changed_and_cleared() -> Result<(), DaemonError> {
        let store = Store::in_memory()?;
        let lab = Saved::Shell("lab".to_owned());
        set(&store, &lab, Some("icon:cube"))?;
        set(&store, &lab, Some("logo:terraform"))?;
        assert_eq!(all(&store)?.get("shell:lab").map(String::as_str), Some("logo:terraform"));
        set(&store, &lab, None)?;
        assert!(all(&store)?.is_empty());
        Ok(())
    }
}
