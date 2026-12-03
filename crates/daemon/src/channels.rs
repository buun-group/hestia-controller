//! Notification channels the owner adds in the app: `GET` and `POST /v1/channels`, `POST /v1/channels/test`, `DELETE
//! /v1/channels/{id}`. Each channel's row holds its kind, name, host and filters; its URL, which works as a password,
//! is sealed in `secrets.json` as `notify:<id>` and never answered.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use hestia_net::{Client, Pin, Trust};
use hestia_proto::{ChannelInfo, ChannelKind, ChannelRequest, ChannelTestRequest, ChannelTestResponse, ChannelsResponse, Level};
use rusqlite::{Row, params};

use crate::api::{ApiError, AppState, blocking};
use crate::error::DaemonError;
use crate::notify::{self, Message};
use crate::poller;
use crate::store::{Store, from_sql_ms, to_sql_ms};

/// The longest name a channel may have.
const LABEL_MAX: usize = 60;
/// The longest URL a channel may have.
const URL_MAX: usize = 2048;

const COLUMNS: &str = "id, kind, label, host, level, resolved, last_sent_at, last_error";

/// The secret id a channel's URL is sealed under.
pub fn secret_id(id: &str) -> String {
    format!("notify:{id}")
}

fn kind_text(kind: ChannelKind) -> &'static str {
    match kind {
        ChannelKind::Ntfy => "ntfy",
        ChannelKind::Discord => "discord",
        ChannelKind::Slack => "slack",
        ChannelKind::Webhook => "webhook",
    }
}

fn kind_from(text: &str) -> ChannelKind {
    match text {
        "ntfy" => ChannelKind::Ntfy,
        "discord" => ChannelKind::Discord,
        "slack" => ChannelKind::Slack,
        _ => ChannelKind::Webhook,
    }
}

fn from_row(row: &Row<'_>) -> rusqlite::Result<ChannelInfo> {
    Ok(ChannelInfo {
        id: row.get(0)?,
        kind: kind_from(&row.get::<_, String>(1)?),
        label: row.get(2)?,
        host: row.get(3)?,
        level: if row.get::<_, String>(4)? == "critical" { Level::Critical } else { Level::All },
        resolved: row.get::<_, i64>(5)? != 0,
        last_sent_at: row.get::<_, Option<i64>>(6)?.map(from_sql_ms),
        last_error: row.get(7)?,
    })
}

/// Every channel, oldest first.
///
/// # Errors
/// When the database cannot be read.
pub fn list(store: &Store) -> Result<Vec<ChannelInfo>, DaemonError> {
    let connection = store.lock();
    let mut statement = connection.prepare(&format!("SELECT {COLUMNS} FROM notify_channel ORDER BY created_at"))?;
    Ok(statement.query_map([], from_row)?.collect::<Result<Vec<_>, _>>()?)
}

/// Records how a channel's last send went.
///
/// # Errors
/// When the database cannot be written.
pub fn record(store: &Store, id: &str, at: u64, error: Option<&str>) -> Result<(), DaemonError> {
    store.lock().execute("UPDATE notify_channel SET last_sent_at = ?1, last_error = ?2 WHERE id = ?3", params![to_sql_ms(at), error, id])?;
    Ok(())
}

/// A channel's URL checked, and the client that sends to it: https only (plain http to this machine), public
/// certificates only, as a cloud service shows.
///
/// # Errors
/// A sentence for the owner when the URL will not do.
pub fn client(url: &str) -> Result<Client, String> {
    let url = url.trim();
    if url.len() > URL_MAX {
        return Err("that URL is too long.".to_owned());
    }
    Client::new(url, Trust::new(Pin::Public)).map_err(|error| error.to_string())
}

/// The host of `url`, to show in place of the URL.
fn host(url: &str) -> String {
    url.split("://").nth(1).and_then(|rest| rest.split(['/', '?']).next()).unwrap_or_default().to_owned()
}

fn check(request: &ChannelRequest) -> Result<(), ApiError> {
    let label = request.label.trim();
    if label.is_empty() || label.chars().count() > LABEL_MAX {
        return Err(ApiError(StatusCode::BAD_REQUEST, format!("give the channel a name of 1 to {LABEL_MAX} characters.")));
    }
    client(&request.url).map(|_| ()).map_err(|error| ApiError(StatusCode::BAD_REQUEST, error))
}

/// `GET /v1/channels`.
pub async fn route_list(State(state): State<AppState>) -> Result<Json<ChannelsResponse>, ApiError> {
    let store = state.store.clone();
    Ok(Json(ChannelsResponse { channels: blocking(move || list(&store)).await? }))
}

/// `POST /v1/channels`: keeps a channel, its URL sealed.
pub async fn add(State(state): State<AppState>, Json(request): Json<ChannelRequest>) -> Result<Json<ChannelInfo>, ApiError> {
    check(&request)?;
    let at = poller::now_ms();
    let id = format!("{}-{at}", kind_text(request.kind));
    let info = ChannelInfo {
        id: id.clone(),
        kind: request.kind,
        label: request.label.trim().to_owned(),
        host: host(&request.url),
        level: request.level,
        resolved: request.resolved,
        last_sent_at: None,
        last_error: None,
    };
    let (store, secrets, row, url) = (state.store.clone(), state.secrets.clone(), info.clone(), request.url.trim().to_owned());
    blocking(move || {
        secrets.put(&secret_id(&row.id), &url)?;
        let level = if row.level == Level::Critical { "critical" } else { "all" };
        let written = store.lock().execute(
            "INSERT INTO notify_channel (id, kind, label, host, level, resolved, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![row.id, kind_text(row.kind), row.label, row.host, level, row.resolved, to_sql_ms(at)],
        );
        if let Err(error) = written {
            let _ = secrets.remove(&secret_id(&row.id));
            return Err(error.into());
        }
        Ok(())
    })
    .await?;
    Ok(Json(info))
}

/// `POST /v1/channels/test`: sends a test message through a kept channel or one about to be added.
pub async fn test(State(state): State<AppState>, Json(request): Json<ChannelTestRequest>) -> Result<Json<ChannelTestResponse>, ApiError> {
    let (kind, url, kept) = match (request.id, request.channel) {
        (Some(id), _) => {
            let store = state.store.clone();
            let wanted = id.clone();
            let channel = blocking(move || list(&store)).await?.into_iter().find(|channel| channel.id == wanted);
            let channel = channel.ok_or_else(|| ApiError(StatusCode::NOT_FOUND, format!("there is no channel {id}.")))?;
            let url = state
                .secrets
                .get(&secret_id(&id))
                .ok_or_else(|| ApiError(StatusCode::CONFLICT, "this channel's URL is missing. Remove it and add it again.".to_owned()))?;
            (channel.kind, url, Some(id))
        }
        (None, Some(channel)) => {
            check(&channel)?;
            (channel.kind, channel.url, None)
        }
        (None, None) => return Err(ApiError(StatusCode::BAD_REQUEST, "name a channel to test.".to_owned())),
    };
    let sent = tokio::task::spawn_blocking(move || notify::send(kind, &url, &Message::test()))
        .await
        .map_err(|error| ApiError(StatusCode::INTERNAL_SERVER_ERROR, format!("the test stopped: {error}")))?;
    if let Some(id) = kept {
        let (store, error) = (state.store.clone(), sent.as_ref().err().cloned());
        blocking(move || record(&store, &id, poller::now_ms(), error.as_deref())).await?;
    }
    Ok(Json(match sent {
        Ok(()) => ChannelTestResponse { ok: true, message: "Sent. Check that it arrived.".to_owned() },
        Err(error) => ChannelTestResponse { ok: false, message: error },
    }))
}

/// `DELETE /v1/channels/{id}`: forgets a channel and its sealed URL.
pub async fn remove(State(state): State<AppState>, Path(id): Path<String>) -> Result<StatusCode, ApiError> {
    let (store, secrets) = (state.store.clone(), state.secrets.clone());
    let removed = blocking(move || {
        let removed = store.lock().execute("DELETE FROM notify_channel WHERE id = ?1", [&id])? > 0;
        secrets.remove(&secret_id(&id))?;
        Ok(removed)
    })
    .await?;
    Ok(if removed { StatusCode::NO_CONTENT } else { StatusCode::NOT_FOUND })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_host_is_shown() {
        assert_eq!(host("https://discord.com/api/webhooks/1/secret"), "discord.com");
        assert_eq!(host("https://ntfy.sh/my-lab?x=1"), "ntfy.sh");
    }

    #[test]
    fn plain_http_to_another_machine_is_refused() {
        assert!(client("http://example.com/hook").is_err());
        assert!(client("https://ntfy.sh/my-lab").is_ok());
    }
}
