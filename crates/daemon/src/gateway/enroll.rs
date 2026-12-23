//! Add a machine: the owner makes a one-time code in the app and pastes one line on the machine. The line fetches the
//! install script from the gateway, which installs `hestia-reporter`; the reporter offers the code on the gateway's
//! enroll path, and the daemon answers with a new reporter connection's id and key and the gateway's client token.
//! Nothing is typed twice and no key is on a command line. Codes work once, for 30 minutes. Anyone can
//! reach the enroll path, so a wrong try never spends a waiting code (a code is 60 random bits, far past guessing) and
//! nothing a stranger sends reaches the audit log: wrong tries are only counted there, at most once a minute. Making a
//! code and each enrolment are audited.

use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use hestia_core::plain;
use hestia_proto::ConnectionRequest;
use hestia_proto::gateway::{Control, EnrollCode, EnrollRequest, Enrolled, paths};

use super::pairing::{audit, audit_as};
use super::{Gateway, Pending};
use crate::api::{ApiError, AppState, blocking};
use crate::{connections, poller, saved, token};

/// How long an enrol code works.
const CODE_LIFE: Duration = Duration::from_mins(30);
/// The most codes waiting at once.
const CODES_MAX: usize = 20;
/// The longest machine name taken, and the longest name of its system.
const NAME_MAX: usize = 64;
const OS_MAX: usize = 32;
/// Who the audit log names for what comes in from outside; never a name the caller sent.
pub(super) const GATEWAY: &str = "gateway";
/// Where an enrolled machine's connection points: only a name, since the machine pushes.
const REPORTER_SCHEME: &str = "reporter://";
/// The release the install lines fetch: the reporter built with this daemon.
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// `POST /v1/gateway/enroll`: a one-time code for Add a machine, and the lines to paste on it.
///
/// # Errors
/// When no gateway is set up, or it has no client token.
pub async fn code(State(state): State<AppState>, headers: HeaderMap) -> Result<Json<EnrollCode>, ApiError> {
    let Some((url, _)) = state.gateway.for_reporters() else {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "set the gateway up with its client token first, in Settings, Remote access. pnpm gateway:setup prints it.".to_owned(),
        ));
    };
    let shown = hestia_link::new_code().map_err(|error| ApiError(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
    let normal = hestia_link::normalise_code(&shown).unwrap_or_default();
    state.gateway.with(|inner| {
        inner.enroll.retain(|pending| pending.until > Instant::now());
        if inner.enroll.len() >= CODES_MAX {
            inner.enroll.remove(0);
        }
        inner.enroll.push(Pending { code: normal, until: Instant::now() + CODE_LIFE, tries: 0 });
    });
    audit(&state, &headers, true, "Made a code to add a machine through the gateway.".to_owned()).await;
    let expires_at = poller::now_ms() + u64::try_from(CODE_LIFE.as_millis()).unwrap_or(u64::MAX);
    Ok(Json(EnrollCode { unix: unix_line(&url, &shown), windows: windows_line(&url, &shown), code: shown, expires_at }))
}

/// The gateway's address for a browser or `curl`: `wss://` becomes `https://`.
fn https(url: &str) -> String {
    url.strip_prefix("wss://").map_or_else(|| url.replacen("ws://", "http://", 1), |rest| format!("https://{rest}"))
}

/// The line for a Linux or macOS terminal.
fn unix_line(url: &str, code: &str) -> String {
    format!("curl -fsSL '{}{}?v={VERSION}' | sh -s -- {code}", https(url), paths::INSTALL_SH)
}

/// The line for an admin PowerShell.
fn windows_line(url: &str, code: &str) -> String {
    format!("$env:HESTIA_ENROLL='{code}'; irm '{}{}?v={VERSION}' | iex", https(url), paths::INSTALL_PS1)
}

/// Takes a code if it is waiting, spending it. A wrong one changes nothing.
fn take(gateway: &Gateway, code: &str) -> bool {
    let Some(normal) = hestia_link::normalise_code(code) else { return false };
    gateway.with(|inner| {
        inner.enroll.retain(|pending| pending.until > Instant::now());
        let at = inner.enroll.iter().position(|pending| token::matches(&pending.code, &normal));
        at.map(|at| inner.enroll.remove(at)).is_some()
    })
}

/// A machine name fit for a connection's label and the audit log.
fn clean(name: &str) -> String {
    let name = shown(name, NAME_MAX);
    if name.is_empty() { "machine".to_owned() } else { name }
}

/// Text from outside with the characters that hide or reorder words taken out, at most `max` long.
pub(super) fn shown(text: &str, max: usize) -> String {
    let text: String = text.chars().filter(|c| plain(&c.to_string()).chars().eq([*c])).take(max).collect();
    text.trim().to_owned()
}

/// Answers a machine's enrol request: its new reporter connection, or why not.
pub async fn answer(state: &AppState, request: EnrollRequest) -> Control {
    let refuse = |why: &str| Control::Refuse { ch: request.ch, why: why.to_owned() };
    let Some((_, client_token)) = state.gateway.for_reporters() else {
        return refuse("the daemon has no client token for reporters. Set it in Settings, Remote access.");
    };
    let name = clean(&request.name);
    if !take(&state.gateway, &request.code) {
        if let Some(count) = state.gateway.enroll_refused() {
            let tries = if count == 1 { "a try".to_owned() } else { format!("{count} tries") };
            audit_as(state, GATEWAY.to_owned(), false, format!("Refused {tries} to add a machine: the code was wrong or has expired.")).await;
        }
        return refuse("that code is wrong or has expired. Make a new one in Hestia, Connections, Add a machine.");
    }
    let store = state.store.clone();
    let taken: Vec<String> =
        blocking(move || saved::list(&store)).await.map(|list| list.into_iter().map(|connection| connection.label).collect()).unwrap_or_default();
    let label = (1..=taken.len() + 1).map(|n| if n == 1 { name.clone() } else { format!("{name} ({n})") }).find(|label| !taken.contains(label)).unwrap_or(name);
    let Ok(key) = token::generate() else { return refuse("the daemon could not make a key. Try again.") };
    let request_body = ConnectionRequest {
        adapter: hestia_provider_host::REPORTER_ADAPTER.to_owned(),
        label: label.clone(),
        url: format!("{REPORTER_SCHEME}{}", connections::slug(&label)),
        account: None,
        secret: key.clone(),
        fingerprint: None,
        via: None,
        credential: None,
        code: None,
    };
    match connections::create(state, &request_body, GATEWAY).await {
        Ok(connection) => {
            let os = shown(&request.os, OS_MAX);
            audit_as(state, GATEWAY.to_owned(), true, format!("Added {label} ({os}) through the gateway, as connection {}.", connection.id)).await;
            Control::Enrolled(Enrolled { ch: request.ch, id: connection.id, key, token: client_token })
        }
        Err(ApiError(_, why)) => refuse(&format!("the daemon could not add the machine: {why}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_point_at_the_gateway_over_https_and_name_the_release() {
        let unix = unix_line("wss://g.example.workers.dev", "K7QF-3MZD-9WXR");
        assert_eq!(unix, format!("curl -fsSL 'https://g.example.workers.dev/install.sh?v={VERSION}' | sh -s -- K7QF-3MZD-9WXR"));
        let windows = windows_line("wss://g.example.workers.dev", "K7QF-3MZD-9WXR");
        assert!(windows.starts_with("$env:HESTIA_ENROLL='K7QF-3MZD-9WXR'; irm 'https://g.example.workers.dev/install.ps1?v="));
    }

    #[test]
    fn a_local_gateway_stays_plain_http() {
        assert_eq!(https("ws://127.0.0.1:8797"), "http://127.0.0.1:8797");
    }

    #[test]
    fn wrong_tries_never_spend_a_waiting_code() {
        let gateway = Gateway::default();
        let pending = Pending { code: "K7QF3MZD9WXR".to_owned(), until: Instant::now() + CODE_LIFE, tries: 0 };
        gateway.with(|inner| inner.enroll.push(pending));
        for _ in 0..100 {
            assert!(!take(&gateway, "AAAA-AAAA-AAAA"));
        }
        assert!(take(&gateway, "K7QF-3MZD-9WXR"), "a stranger's guesses cancelled the owner's code");
        assert!(!take(&gateway, "K7QF-3MZD-9WXR"), "a code works once");
    }

    #[test]
    fn a_flood_of_wrong_tries_writes_one_row() {
        let gateway = Gateway::default();
        assert_eq!(gateway.enroll_refused(), Some(1));
        assert!((0..1000).all(|_| gateway.enroll_refused().is_none()));
        gateway.with(|inner| inner.refused.told = None);
        assert_eq!(gateway.enroll_refused(), Some(1001), "the ones in between are counted in the next row");
    }

    #[test]
    fn a_name_is_trimmed_and_never_empty() {
        assert_eq!(clean("  web-01 \n"), "web-01");
        assert_eq!(clean("\u{7}"), "machine");
        assert_eq!(clean("web\u{202e}\u{200b}-01"), "web-01");
    }
}
