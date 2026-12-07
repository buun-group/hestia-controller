//! Reporting through a Hestia Gateway, for a machine that cannot reach the daemon's reporter port. One WebSocket stays
//! open, idle between reports, and each report is one message on it, so a Cloudflare free plan carries many machines.
//! The gateway passes each report to the daemon, or keeps the latest while the daemon is away; the daemon checks the
//! key exactly as the reporter port does.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use hestia_link::socket::{Socket, dial};
use hestia_proto::gateway::{Control, EnrollHello, GatewayReport, paths};
use tokio_tungstenite::tungstenite::Message;

use crate::ReporterError;
use crate::settings::Settings;

/// The shortest wait between reports through a gateway, in seconds: each one is billed, so it is never chattier.
pub const SHORTEST_INTERVAL: u64 = 60;
/// The first wait before dialling again after a failure, and the longest.
const BACKOFF_MIN: Duration = Duration::from_secs(5);
const BACKOFF_MAX: Duration = Duration::from_secs(300);
/// How long the daemon may take to answer a code.
const ENROLL_TIMEOUT: Duration = Duration::from_secs(30);

/// True when the settings send through a gateway rather than to the reporter port.
#[must_use]
pub fn through_gateway(settings: &Settings) -> bool {
    settings.gateway_token.is_some()
}

/// A runtime for the socket; the rest of the reporter needs none.
fn runtime() -> Result<tokio::runtime::Runtime, ReporterError> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| ReporterError::Settings(format!("cannot start the network runtime: {error}")))
}

/// The seconds between reports through the gateway.
fn interval(settings: &Settings) -> u64 {
    settings.interval_seconds.max(SHORTEST_INTERVAL)
}

/// Opens the socket.
async fn open(settings: &Settings) -> Result<Socket, String> {
    let token = settings.gateway_token.as_deref().unwrap_or_default();
    dial(&settings.daemon, paths::REPORTER, token).await.map_err(|error| format!("the gateway refused the reporter: {error}"))
}

/// Reads the machine and sends one report on `socket`.
async fn report(socket: &mut Socket, settings: &Settings) -> Result<(), String> {
    let output = tokio::task::spawn_blocking(hestia_provider_host::read_here)
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| format!("could not read this machine: {error}"))?;
    let report = GatewayReport { id: settings.id.clone(), key: settings.key.trim().to_owned(), output, every: Some(interval(settings)) };
    let text = serde_json::to_string(&report).map_err(|error| error.to_string())?;
    socket.send(Message::Text(text.into())).await.map_err(|error| format!("the gateway closed: {error}"))
}

/// What enrolling gave the machine: its reporter connection's id and key, and the gateway's client token.
pub struct Enrolment {
    /// The connection's id.
    pub id: String,
    /// Its key.
    pub key: String,
    /// The gateway's client token.
    pub token: String,
}

/// This machine's name, for its connection in Hestia.
fn machine_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_default()
}

/// Offers the one-time `code` from Hestia's Add a machine to the gateway at `url`, and takes the connection the daemon
/// makes for this machine.
///
/// # Errors
/// When the gateway cannot be reached, the daemon is not connected to it, or the code is refused.
pub fn enroll(url: &str, code: &str) -> Result<Enrolment, ReporterError> {
    let hello = EnrollHello { code: code.trim().to_owned(), name: machine_name(), os: std::env::consts::OS.to_owned() };
    runtime()?
        .block_on(async {
            let mut socket = dial(url, paths::ENROLL, "").await.map_err(|error| format!("could not reach the gateway at {url}: {error}"))?;
            let text = serde_json::to_string(&hello).map_err(|error| error.to_string())?;
            socket.send(Message::Text(text.into())).await.map_err(|error| format!("the gateway closed: {error}"))?;
            let answer = tokio::time::timeout(ENROLL_TIMEOUT, async {
                while let Some(message) = socket.next().await {
                    if let Ok(Message::Text(text)) = message {
                        return serde_json::from_str::<Control>(&text).ok();
                    }
                }
                None
            })
            .await
            .ok()
            .flatten();
            match answer {
                Some(Control::Enrolled(done)) => Ok(Enrolment { id: done.id, key: done.key, token: done.token }),
                Some(Control::Refuse { why, .. }) => Err(format!("Hestia refused the code: {why}")),
                Some(Control::Offline) => Err("the daemon is not connected to the gateway. Start Hestia on its machine and try again.".to_owned()),
                _ => Err("the gateway gave no answer. Check the line came from Hestia's Add a machine and try again.".to_owned()),
            }
        })
        .map_err(ReporterError::Settings)
}

/// Sends one report and closes, for `install` and `once`.
///
/// # Errors
/// When the gateway cannot be reached, refuses the token, or the machine cannot be read.
pub fn once(settings: &Settings) -> Result<(), ReporterError> {
    runtime()?
        .block_on(async {
            let mut socket = open(settings).await?;
            report(&mut socket, settings).await?;
            let _ = socket.close(None).await;
            Ok(())
        })
        .map_err(ReporterError::Settings)
}

/// Sends a report every interval until stopped, keeping one socket open and dialling again with a growing wait.
///
/// # Errors
/// When the runtime cannot start; network failures only wait and retry.
pub fn run(settings: &Settings) -> Result<(), ReporterError> {
    let every = Duration::from_secs(interval(settings));
    runtime()?.block_on(async {
        tokio::spawn(crate::link::hold());
        let mut wait = BACKOFF_MIN;
        loop {
            match carry(settings, every).await {
                Ok(()) => wait = BACKOFF_MIN,
                Err(reason) => eprintln!("{reason}"),
            }
            tokio::time::sleep(wait).await;
            wait = (wait * 2).min(BACKOFF_MAX);
        }
    })
}

/// Holds one socket, reporting every `every`, until it closes. Reading the socket between reports answers the
/// gateway's pings and notices a close.
async fn carry(settings: &Settings, every: Duration) -> Result<(), String> {
    let mut socket = open(settings).await?;
    let mut tick = tokio::time::interval(every);
    loop {
        tokio::select! {
            _ = tick.tick() => report(&mut socket, settings).await?,
            message = socket.next() => match message {
                Some(Ok(Message::Close(_)) | Err(_)) | None => return Ok(()),
                Some(Ok(_)) => {}
            },
        }
    }
}
