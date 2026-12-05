//! Setting the gateway up. `[gateway]` in `config.toml`, with its tokens in environment variables, wins and is read at
//! start. Without it, the owner pastes the gateway's address and two tokens in Settings, Remote access: the daemon
//! checks the gateway takes the daemon token, keeps the address in `gateway_settings` and seals both tokens in
//! `secrets.json`, and starts the link at once, with no restart. Turning it off stops the link and forgets them.

use std::time::Duration;

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use hestia_link::LinkError;
use hestia_link::socket::dial;
use hestia_proto::gateway::{GatewaySetup, paths};
use rusqlite::{OptionalExtension, params};

use super::hub;
use super::pairing::audit;
use crate::api::{ApiError, AppState, blocking};
use crate::config::GatewayConfig;
use crate::error::DaemonError;
use crate::store::Store;

/// Where the daemon token set up in the app is sealed.
const TOKEN_ID: &str = "gateway:token";
/// Where the client token set up in the app is sealed.
const CLIENT_TOKEN_ID: &str = "gateway:client-token";
/// How long the check that the gateway takes the token may take.
const CHECK_TIMEOUT: Duration = Duration::from_secs(15);
/// The longest address taken.
const URL_MAX: usize = 512;

/// Starts the link at daemon start: from `[gateway]` when it is in `config.toml`, else from what the app set up.
pub fn boot(state: &AppState, config: Option<&GatewayConfig>) {
    if let Some(config) = config {
        let token = std::env::var(&config.token_env).ok().filter(|token| !token.trim().is_empty());
        state.gateway.configure(&config.url, std::env::var(&config.client_token_env).ok(), true);
        let Some(token) = token else {
            let why = format!("set {} to the gateway's daemon token, then restart the daemon.", config.token_env);
            tracing::warn!("gateway not started: {why}");
            state.gateway.connected(false, Some(why));
            return;
        };
        launch(state, config.url.clone(), token);
        return;
    }
    let Ok(Some(url)) = stored(&state.store) else { return };
    let Some(token) = state.secrets.get(TOKEN_ID) else { return };
    state.gateway.configure(&url, state.secrets.get(CLIENT_TOKEN_ID), false);
    launch(state, url, token);
}

/// Starts the link, or records why it could not start.
fn launch(state: &AppState, url: String, token: String) {
    if let Err(why) = hub::start(state, url, token) {
        tracing::warn!("gateway not started: {why}");
        state.gateway.connected(false, Some(why));
    }
}

/// The address the app set up, if it did.
fn stored(store: &Store) -> Result<Option<String>, DaemonError> {
    Ok(store.lock().query_row("SELECT url FROM gateway_settings WHERE id = 1", [], |row| row.get(0)).optional()?)
}

/// `PUT /v1/gateway`: sets the gateway up from the app, once it takes the daemon token, and starts the link.
///
/// # Errors
/// When `config.toml` sets the gateway, the address or token is missing, or the gateway refuses or cannot be reached.
pub async fn set_up(State(state): State<AppState>, headers: HeaderMap, Json(request): Json<GatewaySetup>) -> Result<StatusCode, ApiError> {
    if state.gateway.set_in_config() {
        return Err(ApiError(StatusCode::CONFLICT, "[gateway] in config.toml sets the gateway; change it there.".to_owned()));
    }
    let url = request.url.trim().trim_end_matches('/').to_owned();
    let (token, client_token) = (request.token.trim().to_owned(), request.client_token.trim().to_owned());
    if url.is_empty() || url.len() > URL_MAX || token.is_empty() {
        return Err(ApiError(StatusCode::BAD_REQUEST, "enter the gateway's address and its daemon token. pnpm gateway:setup prints both.".to_owned()));
    }
    check(&url, &token).await?;
    let (store, secrets, kept) = (state.store.clone(), state.secrets.clone(), url.clone());
    let (sealed, client) = (token.clone(), client_token.clone());
    blocking(move || {
        store.lock().execute("INSERT INTO gateway_settings (id, url) VALUES (1, ?1) ON CONFLICT(id) DO UPDATE SET url = excluded.url", params![kept])?;
        secrets.put(TOKEN_ID, &sealed)?;
        if client.is_empty() { secrets.remove(CLIENT_TOKEN_ID) } else { secrets.put(CLIENT_TOKEN_ID, &client) }
    })
    .await?;
    state.gateway.configure(&url, Some(client_token), false);
    launch(&state, url.clone(), token);
    audit(&state, &headers, true, format!("Set up the gateway at {url}.")).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Dials the gateway as the daemon once, so a wrong address or token is caught before it is kept.
async fn check(url: &str, token: &str) -> Result<(), ApiError> {
    match tokio::time::timeout(CHECK_TIMEOUT, dial(url, paths::DAEMON, token)).await {
        Ok(Ok(mut socket)) => {
            let _ = socket.close(None).await;
            Ok(())
        }
        Ok(Err(LinkError::Refused)) => Err(ApiError(StatusCode::BAD_REQUEST, "the gateway refused that daemon token. Paste its DAEMON_TOKEN.".to_owned())),
        Ok(Err(error)) => Err(ApiError(StatusCode::BAD_GATEWAY, error.to_string())),
        Err(_) => Err(ApiError(StatusCode::GATEWAY_TIMEOUT, format!("the gateway at {url} did not answer in time."))),
    }
}

/// `DELETE /v1/gateway`: turns off a gateway set up in the app and forgets its address and tokens. Paired computers
/// stay paired, for when it is set up again.
///
/// # Errors
/// When `config.toml` sets the gateway, or the settings cannot be removed.
pub async fn turn_off(State(state): State<AppState>, headers: HeaderMap) -> Result<StatusCode, ApiError> {
    if state.gateway.set_in_config() {
        return Err(ApiError(StatusCode::CONFLICT, "[gateway] in config.toml sets the gateway; remove it there and restart the daemon.".to_owned()));
    }
    state.gateway.stop();
    let (store, secrets) = (state.store.clone(), state.secrets.clone());
    blocking(move || {
        store.lock().execute("DELETE FROM gateway_settings", [])?;
        secrets.remove(TOKEN_ID)?;
        secrets.remove(CLIENT_TOKEN_ID)
    })
    .await?;
    audit(&state, &headers, true, "Turned the gateway off.".to_owned()).await;
    Ok(StatusCode::NO_CONTENT)
}
