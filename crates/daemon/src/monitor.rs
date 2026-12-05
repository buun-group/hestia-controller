//! Installs `hestia-reporter` on a machine over its SSH login, for the terminal's Install monitoring button. The
//! daemon makes the reporter connection with a new key, then runs the repository's install script on the machine with
//! that key on the script's standard input, never on a command line, so it shows in no process list and never reaches
//! the window. A failed install takes the connection away again. Both outcomes are audited.

use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::time::Duration;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use hestia_core::{ActionId, ResourceId};
use hestia_proto::{ACTOR, ConnectionRequest, MonitorResponse, RAW_FILES, ReporterEndpoint, ShellInfo};
use hestia_ssh::Target;

use crate::api::{ApiError, AppState, blocking};
use crate::store::NewAudit;
use crate::{connections, poller, saved, token};

/// The audit log's action for an install.
const MONITOR_ACTION: &str = "reporter.install";
/// The provider an audit row names when the login is on no machine Hestia shows.
const SSH_PROVIDER: &str = "ssh";
/// Who the audit names when the window does not say.
const OWNER: &str = "owner";
/// How long the download, the checksum and the first report may take.
const INSTALL_TIMEOUT: Duration = Duration::from_secs(300);
/// How long telling Linux from Windows may take.
const SYSTEM_TIMEOUT: Duration = Duration::from_secs(20);
/// The most output kept from the install.
const OUTPUT_LIMIT: usize = 64 * 1024;
/// The most of it the answer carries, from the end.
const OUTPUT_TAIL: usize = 2000;
/// What a Linux or macOS machine runs: a shell reading the install lines from standard input.
const UNIX_COMMAND: &str = "sh -s";
/// Asks a Unix machine its name; Windows has no `uname`, so it fails there.
const UNAME: &str = "uname -s";
/// How the key shows in output, should a script ever print it.
const HIDDEN: &str = "[key]";
/// Where the reporter connection's address points: it is only a name for a pushed connection.
const REPORTER_SCHEME: &str = "reporter://";

/// The machine's kind of system, which picks the install script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum System {
    Unix,
    Windows,
}

/// `POST /v1/shells/{id}/monitor`: installs the reporter on login `id`'s machine and adds its connection.
///
/// # Errors
/// When terminals are locked and the code is wrong, the daemon has no reporter port, the machine already has a
/// reporter connection, the login fails, or the install does.
pub async fn install(State(state): State<AppState>, Path(id): Path<String>, headers: HeaderMap) -> Result<Json<MonitorResponse>, ApiError> {
    crate::quick::admit(&state, &headers, &format!("reporter install on {id}")).await?;
    let gateway = state.gateway.for_reporters();
    if gateway.is_none() && state.reporter.is_none() {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "the daemon is not listening for reporters: add [reporters] bind = \"0.0.0.0:7421\" or a [gateway] to config.toml and restart it.".to_owned(),
        ));
    }
    let (info, target) = crate::terminal::login(&state, &id).await?;
    let label = info.label.trim().to_owned();
    let store = state.store.clone();
    let existing = blocking(move || saved::list(&store)).await?;
    if let Some(found) = existing.iter().find(|connection| connection.adapter == hestia_provider_host::REPORTER_ADAPTER && connection.label.trim() == label) {
        return Err(ApiError(
            StatusCode::CONFLICT,
            format!("{label} already has a reporter connection, {}. Remove it in Connections to install again.", found.id),
        ));
    }
    // Through the gateway when there is one, since it reaches a machine anywhere; else the reporter port.
    let to = match (gateway, state.reporter.as_deref()) {
        (Some((url, token)), _) => To::Gateway { url, token },
        (None, Some(endpoint)) => To::Port { daemon: daemon_url(endpoint, &target).await?, fingerprint: endpoint.fingerprint.clone() },
        (None, None) => return Err(ApiError(StatusCode::CONFLICT, "the daemon is not listening for reporters.".to_owned())),
    };
    let system = system(&target).await?;
    let key = token::generate().map_err(|error| ApiError(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
    let request = ConnectionRequest {
        adapter: hestia_provider_host::REPORTER_ADAPTER.to_owned(),
        label: label.clone(),
        url: format!("{REPORTER_SCHEME}{}", connections::slug(&label)),
        account: None,
        secret: key.clone(),
        fingerprint: None,
        via: None,
        credential: None,
    };
    let connection = connections::create(&state, &request).await?;
    let actor = headers.get(ACTOR).and_then(|value| value.to_str().ok()).filter(|value| !value.is_empty()).unwrap_or(OWNER).to_owned();
    let (command, lines) = match system {
        System::Unix => (UNIX_COMMAND, unix_lines(&to, &connection.id, &key)),
        System::Windows => (hestia_provider_host::WINDOWS_COMMAND, windows_lines(&to, &connection.id, &key)),
    };
    let ran = hestia_ssh::run_with(&target, command, Some(lines.as_bytes()), OUTPUT_LIMIT, INSTALL_TIMEOUT).await;
    let output = match &ran {
        Ok(finished) => tail(&tail(&[finished.ran.output.as_str(), finished.errors.as_str()].join("\n"), &key), to.secret()),
        Err(error) => error.to_string(),
    };
    let worked = matches!(&ran, Ok(finished) if finished.status == Some(0));
    if !worked {
        let _ = connections::remove(State(state.clone()), Path(connection.id.clone())).await;
        audit(&state, &info, &actor, false, format!("Could not install the reporter on {}@{}.", info.user, info.host)).await;
        return Err(ApiError(StatusCode::BAD_GATEWAY, format!("the install did not finish, so the connection was taken away again. It printed: {output}")));
    }
    audit(&state, &info, &actor, true, format!("Installed the reporter on {}@{} as connection {}.", info.user, info.host, connection.id)).await;
    Ok(Json(MonitorResponse { connection, output }))
}

/// Where the installed reporter sends.
enum To {
    /// The daemon's reporter port, pinned by its fingerprint.
    Port { daemon: String, fingerprint: String },
    /// The Hestia Gateway, with its client token.
    Gateway { url: String, token: String },
}

impl To {
    /// The part of the lines that must not come back in the install's output; none for a port's fingerprint.
    fn secret(&self) -> &str {
        match self {
            Self::Port { .. } => "",
            Self::Gateway { token, .. } => token,
        }
    }
}

/// Linux and macOS: the key, and a gateway's token, go into the environment the install hands to
/// `hestia-reporter install`.
fn unix_lines(to: &To, id: &str, key: &str) -> String {
    let script = format!("{RAW_FILES}/main/install/reporter.sh");
    let (env, args) = match to {
        To::Port { daemon, fingerprint } => (String::new(), format!("--daemon '{daemon}' --fingerprint '{fingerprint}'")),
        To::Gateway { url, token } => (format!("HESTIA_GATEWAY_CLIENT_TOKEN='{token}'\nexport HESTIA_GATEWAY_CLIENT_TOKEN\n"), format!("--daemon '{url}'")),
    };
    format!(
        "HESTIA_REPORTER_KEY='{key}'\nexport HESTIA_REPORTER_KEY\n{env}{{ command -v curl >/dev/null 2>&1 && curl -fsSL '{script}' || wget -qO- '{script}'; }} | sh -s -- {args} --id '{id}'\n"
    )
}

/// Windows: the install reads its settings and the key from the environment.
fn windows_lines(to: &To, id: &str, key: &str) -> String {
    let settings = match to {
        To::Port { daemon, fingerprint } => format!("$env:HESTIA_DAEMON='{daemon}'; $env:HESTIA_FINGERPRINT='{fingerprint}';"),
        To::Gateway { url, token } => format!("$env:HESTIA_DAEMON='{url}'; $env:HESTIA_GATEWAY_CLIENT_TOKEN='{token}';"),
    };
    format!("{settings} $env:HESTIA_ID='{id}'; $env:HESTIA_REPORTER_KEY='{key}'; irm {RAW_FILES}/main/install/reporter.ps1 | iex\n")
}

/// Tells a Unix machine from a Windows one by whether `uname` runs.
async fn system(target: &Target) -> Result<System, ApiError> {
    let ran = hestia_ssh::run_with(target, UNAME, None, OUTPUT_TAIL, SYSTEM_TIMEOUT).await.map_err(|error| crate::shells::refused(&error))?;
    Ok(if ran.status == Some(0) && !ran.ran.output.trim().is_empty() { System::Unix } else { System::Windows })
}

/// The reporter port's address as the machine reaches it: `[reporters] address` when set, else this machine's own
/// address on the route to it, which sending nothing finds.
async fn daemon_url(endpoint: &ReporterEndpoint, target: &Target) -> Result<String, ApiError> {
    if let Some(address) = endpoint.address.as_deref().map(str::trim).filter(|address| !address.is_empty()) {
        if !plain_host(address) {
            return Err(ApiError(StatusCode::CONFLICT, format!("[reporters] address {address:?} is not a host name or IP address.")));
        }
        return Ok(format!("https://{address}:{}", endpoint.port));
    }
    let unknown = || {
        ApiError(
            StatusCode::CONFLICT,
            format!("could not tell which of this machine's addresses {} reaches. Set [reporters] address in config.toml.", target.host),
        )
    };
    let remote = tokio::net::lookup_host((target.host.as_str(), target.port)).await.map_err(|_| unknown())?.next().ok_or_else(unknown)?;
    let own = route_from(remote).map_err(|_| unknown())?;
    Ok(match own {
        IpAddr::V4(ip) => format!("https://{ip}:{}", endpoint.port),
        IpAddr::V6(ip) => format!("https://[{ip}]:{}", endpoint.port),
    })
}

/// This machine's address on the route to `remote`. Connecting a UDP socket only picks the route: nothing is sent and
/// nothing waits.
fn route_from(remote: SocketAddr) -> std::io::Result<IpAddr> {
    let any: SocketAddr = if remote.is_ipv4() { ([0, 0, 0, 0], 0).into() } else { ([0_u16; 8], 0).into() };
    let socket = UdpSocket::bind(any)?;
    socket.connect(remote)?;
    Ok(socket.local_addr()?.ip())
}

/// True for a host name or IP address with nothing a shell or PowerShell would read in quotes.
fn plain_host(address: &str) -> bool {
    address.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'))
}

/// The end of `output`, with `key` hidden.
fn tail(output: &str, key: &str) -> String {
    let hidden = if key.is_empty() { output.to_owned() } else { output.replace(key, HIDDEN) };
    let trimmed = hidden.trim();
    let start = trimmed.char_indices().rev().nth(OUTPUT_TAIL).map_or(0, |(at, _)| at);
    trimmed[start..].to_owned()
}

/// Writes the install's audit row, against the machine when Hestia shows it.
async fn audit(state: &AppState, info: &ShellInfo, actor: &str, ok: bool, message: String) {
    let resource = info.resource.clone().unwrap_or_else(|| ResourceId::new(SSH_PROVIDER, &info.id));
    let (store, actor) = (state.store.clone(), actor.to_owned());
    let written = blocking(move || {
        let action = ActionId(MONITOR_ACTION.to_owned());
        store.record_audit(&NewAudit { at: poller::now_ms(), actor: &actor, resource: &resource, action: &action, ok, message: &message })
    })
    .await;
    if written.is_err() {
        tracing::warn!(id = %info.id, "reporter install audit row not written");
    }
}

#[cfg(test)]
mod tests {
    use super::{To, plain_host, tail, unix_lines, windows_lines};

    #[test]
    fn the_key_goes_in_the_lines_and_never_on_a_command_line() {
        let port = To::Port { daemon: "https://10.0.0.2:7421".to_owned(), fingerprint: "AB".to_owned() };
        let unix = unix_lines(&port, "dell", "secretkey");
        assert!(unix.starts_with("HESTIA_REPORTER_KEY='secretkey'\n"));
        assert!(!unix.contains("--key"));
        let windows = windows_lines(&port, "dell", "secretkey");
        assert!(windows.contains("$env:HESTIA_REPORTER_KEY='secretkey'"));
    }

    #[test]
    fn through_a_gateway_the_token_takes_the_fingerprints_place() {
        let gateway = To::Gateway { url: "wss://g.example".to_owned(), token: "gatetoken".to_owned() };
        let unix = unix_lines(&gateway, "dell", "secretkey");
        assert!(unix.contains("HESTIA_GATEWAY_CLIENT_TOKEN='gatetoken'\n") && unix.contains("--daemon 'wss://g.example'"));
        assert!(!unix.contains("--fingerprint") && !unix.contains("--gateway-token"));
        let windows = windows_lines(&gateway, "dell", "secretkey");
        assert!(windows.contains("$env:HESTIA_GATEWAY_CLIENT_TOKEN='gatetoken'") && !windows.contains("FINGERPRINT"));
        assert_eq!(gateway.secret(), "gatetoken");
    }

    #[test]
    fn output_hides_the_key_and_keeps_the_end() {
        assert_eq!(tail("  ok secretkey done \n", "secretkey"), "ok [key] done");
        assert_eq!(tail("as it was", ""), "as it was");
        assert!(tail(&"x".repeat(5000), "k").len() <= super::OUTPUT_TAIL + 1);
    }

    #[test]
    fn only_a_plain_host_is_taken_as_the_address() {
        assert!(plain_host("192.168.1.10") && plain_host("hestia.lan") && plain_host("[fe80::1]"));
        assert!(!plain_host("a'; calc") && !plain_host("a b") && !plain_host("$(id)"));
    }
}
