//! The reporter port: a second listener, HTTPS only, that `hestia-reporter` on another machine sends its readings to.
//! It is the one part of the daemon that may listen beyond loopback, and it answers one route: a report for a
//! connection, with that connection's key as the bearer token. It never reaches the owner's API, an action, or a
//! secret. The machine dials out to it, so nothing listens on the machine.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Json;
use axum::Router;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::routing::post;
use hestia_proto::{ReportRequest, ReporterEndpoint, routes};
use ring::digest::{SHA256, digest};

use crate::api::blocking;
use crate::error::DaemonError;
use crate::saved;
use crate::secrets::Secrets;
use crate::store::Store;

mod tls;

/// The shortest reporter key: as strong as 128 random bits in hex.
pub const KEY_MIN: usize = 32;
/// The largest report: the script's output limit, with room for its JSON quoting.
const BODY_LIMIT: usize = 2 * hestia_provider_host::OUTPUT_LIMIT;

/// What the report route needs.
#[derive(Clone)]
struct Inbox {
    store: Store,
    secrets: Secrets,
}

/// Refuses a reporter key too short to keep a stranger out.
///
/// # Errors
/// When `key` is shorter than [`KEY_MIN`].
pub fn check_key(key: &str) -> Result<(), DaemonError> {
    if key.trim().chars().count() < KEY_MIN {
        return Err(DaemonError::Invalid(format!(
            "a reporter key must be at least {KEY_MIN} characters. Run hestia-reporter key on the machine and paste what it prints."
        )));
    }
    Ok(())
}

/// Starts the reporter port on `bind`, and answers what reporters need to pin it.
///
/// # Errors
/// When the port cannot be had or the certificate cannot be made.
pub async fn start(bind: SocketAddr, address: Option<String>, store: Store, secrets: Secrets) -> Result<ReporterEndpoint, DaemonError> {
    let (cert, key) = tls::identity(&secrets)?;
    let fingerprint = hestia_net::fingerprint(&cert);
    let tcp = tokio::net::TcpListener::bind(bind).await.map_err(|source| DaemonError::Listen { addr: bind, source })?;
    let port = tcp.local_addr().map_err(|source| DaemonError::Listen { addr: bind, source })?.port();
    let listener = tls::Listener::new(tcp, cert, key)?;
    let router = Router::new().route(routes::REPORT, post(report)).layer(DefaultBodyLimit::max(BODY_LIMIT)).with_state(Inbox { store, secrets });
    tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, router).await {
            tracing::error!(%error, "the reporter port stopped");
        }
    });
    tracing::info!(addr = %bind, %fingerprint, "reporter port listening");
    Ok(ReporterEndpoint { port, fingerprint, address })
}

/// `POST /v1/report/{id}`: keeps the readings when the key is that reporter connection's.
async fn report(State(inbox): State<Inbox>, Path(id): Path<String>, headers: HeaderMap, Json(request): Json<ReportRequest>) -> StatusCode {
    let offered = headers.get(header::AUTHORIZATION).and_then(|value| value.to_str().ok()).and_then(|value| value.strip_prefix("Bearer ")).unwrap_or_default();
    // The same answer for an unknown connection and a wrong key, so the port says nothing about which ids exist.
    if accept(&inbox.store, &inbox.secrets, &id, offered, request.output, request.every).await { StatusCode::NO_CONTENT } else { StatusCode::UNAUTHORIZED }
}

/// Keeps `output` as reporter connection `id`'s readings when `offered` is its key, for the reporter port and the
/// gateway alike; answers whether it did.
pub async fn accept(store: &Store, secrets: &Secrets, id: &str, offered: &str, output: String, every: Option<u64>) -> bool {
    let (store, secrets, row) = (store.clone(), secrets.clone(), id.to_owned());
    let kept = blocking(move || {
        let reporter = saved::get(&store, &row)?.is_some_and(|info| info.adapter == hestia_provider_host::REPORTER_ADAPTER);
        Ok(reporter.then(|| secrets.get(&row)).flatten())
    })
    .await;
    let Ok(Some(kept)) = kept else { return false };
    // Comparing digests keeps the time taken from saying how much of the key was right.
    if offered.trim().is_empty() || digest(&SHA256, kept.trim().as_bytes()).as_ref() != digest(&SHA256, offered.trim().as_bytes()).as_ref() {
        tracing::warn!(%id, "a report with a wrong key was refused");
        return false;
    }
    hestia_provider_host::inbox::deliver_every(id, output, every);
    true
}

/// The endpoint, shared with the connections list.
pub type Shared = Option<Arc<ReporterEndpoint>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_key_is_refused() {
        assert!(check_key("short").is_err());
        assert!(check_key(&"a".repeat(KEY_MIN)).is_ok());
    }
}
