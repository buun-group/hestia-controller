//! `hestia-reporter`: runs on a machine Hestia watches but cannot log in to. It reads the machine with the same script
//! the daemon runs over SSH (PowerShell on Windows, POSIX shell elsewhere) and sends the output to the daemon's
//! reporter port over HTTPS, pinning the port's certificate. Nothing listens on the machine, and the reporter can
//! change nothing on it: it only reads and sends. The one exception is the link (`link.rs`), off until the owner runs
//! `hestia-reporter link` here: it lets the daemon reach this machine's own SSH server through the gateway, where the
//! login still needs the daemon's SSH key.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use clap::{Parser, Subcommand};
use hestia_net::{Client, Pin, Trust};
use hestia_proto::ReportRequest;

mod gateway;
mod link;
mod service;
mod settings;

use settings::Settings;

/// The bytes of a key `hestia-reporter key` makes: 256 bits.
const KEY_BYTES: usize = 32;
/// How long to wait after a failed send before trying again, so a daemon that is down is not hammered.
const BACKOFF: Duration = Duration::from_secs(30);

/// What went wrong, and what to do about it.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ReporterError {
    /// No user folder to keep the settings in.
    #[error("cannot find this user's settings folder: set LOCALAPPDATA on Windows, HOME elsewhere")]
    NoHome,
    /// The settings file could not be read.
    #[error("cannot read {path}: {source}. Run hestia-reporter install first")]
    Read { path: PathBuf, source: std::io::Error },
    /// The settings file is not valid.
    #[error("{path} is not valid: {reason}. Run hestia-reporter install again")]
    Parse { path: PathBuf, reason: String },
    /// A file could not be written.
    #[error("cannot write {path}: {source}")]
    Write { path: PathBuf, source: std::io::Error },
    /// A system tool failed.
    #[error("{tool} failed: {reason}. On Windows, run install from an admin PowerShell")]
    Tool { tool: String, reason: String },
    /// The settings name a daemon or fingerprint that cannot be used.
    #[error("{0}")]
    Settings(String),
    /// No random bytes for a key.
    #[error("the system gave no random bytes: {0}")]
    Random(String),
}

#[derive(Parser)]
#[command(name = "hestia-reporter", version, about = "Sends this machine's readings to the Hestia daemon")]
struct Args {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Prints a new random key, to paste into Hestia's add form and give to install.
    Key,
    /// Saves the settings, checks the daemon takes a report, and starts the reporter with this user's session.
    Install {
        /// The daemon's reporter port, such as `https://192.168.1.10:7421`, or a gateway, such as `wss://hestia-gateway.you.workers.dev`.
        #[arg(long)]
        daemon: String,
        /// The port's certificate fingerprint, as the connection's row in Hestia shows it; not needed through a gateway.
        #[arg(long, required_unless_present_any = ["gateway_token", "enroll"], default_value = "")]
        fingerprint: String,
        /// The gateway's client token, when `--daemon` is a Hestia Gateway.
        #[arg(long, env = "HESTIA_GATEWAY_CLIENT_TOKEN")]
        gateway_token: Option<String>,
        /// A one-time code from Hestia's Add a machine: the gateway at `--daemon` gives the id, key and token.
        #[arg(long, conflicts_with_all = ["id", "key", "gateway_token"])]
        enroll: Option<String>,
        /// The connection's id in Hestia.
        #[arg(long, required_unless_present = "enroll")]
        id: Option<String>,
        /// The connection's key.
        #[arg(long, env = "HESTIA_REPORTER_KEY", required_unless_present = "enroll")]
        key: Option<String>,
        /// Seconds between reports.
        #[arg(long, default_value_t = settings::DEFAULT_INTERVAL)]
        interval: u64,
    },
    /// Sends a report every interval, until stopped. The installed task runs this.
    Run,
    /// Sends one report and says how it went.
    Once,
    /// Stops the reporter and removes its settings and registration.
    Uninstall,
    /// Lets Hestia open terminals on this machine through the gateway, with a one-time code from the machine's page in
    /// Hestia. Only the daemon that made the code can use the link, and only to reach this machine's own SSH server.
    Link {
        /// The link code Hestia showed.
        #[arg(long)]
        code: String,
        /// The SSH server's port on this machine.
        #[arg(long, default_value_t = hestia_link::machine::DEFAULT_PORT)]
        port: u16,
    },
    /// Turns the link off: Hestia can no longer open terminals here through the gateway.
    Unlink,
}

/// A client for the daemon's reporter port, pinned and carrying the key.
fn client(settings: &Settings) -> Result<Client, ReporterError> {
    let pin = hestia_net::normalise(&settings.fingerprint)
        .ok_or_else(|| ReporterError::Settings(format!("{:?} is not a SHA-256 fingerprint", settings.fingerprint)))?;
    let client = Client::new(&settings.daemon, Trust::new(Pin::Exactly(pin))).map_err(|error| ReporterError::Settings(error.to_string()))?;
    Ok(client.header("Authorization", &format!("Bearer {}", settings.key.trim())))
}

/// Sends one report, to the reporter port or through the gateway.
fn send_once(settings: &Settings) -> Result<(), ReporterError> {
    if gateway::through_gateway(settings) {
        return gateway::once(settings);
    }
    send(&client(settings)?, settings).map_err(ReporterError::Settings)
}

/// What a sent report proves: the reporter port answers for the daemon, a gateway only for itself.
fn took(settings: &Settings) -> &'static str {
    if gateway::through_gateway(settings) {
        "The gateway took a report; the daemon gets it now, or as soon as it connects."
    } else {
        "The daemon took a report."
    }
}

/// Reads the machine and sends it once.
fn send(client: &Client, settings: &Settings) -> Result<(), String> {
    let output = hestia_provider_host::read_here().map_err(|error| format!("could not read this machine: {error}"))?;
    let body = serde_json::to_value(ReportRequest { output, every: None }).map_err(|error| error.to_string())?;
    let path = hestia_proto::routes::REPORT.replace("{id}", &settings.id);
    client.post_json(&path, &body).map(drop).map_err(|error| format!("the daemon did not take the report: {error}"))
}

/// A new key, in hex.
fn new_key() -> Result<String, ReporterError> {
    let mut bytes = [0u8; KEY_BYTES];
    getrandom::fill(&mut bytes).map_err(|error| ReporterError::Random(error.to_string()))?;
    Ok(bytes.iter().fold(String::with_capacity(KEY_BYTES * 2), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    }))
}

/// Sends forever, waiting the interval between reports and longer after a failure.
fn run(settings: &Settings) -> Result<(), ReporterError> {
    if gateway::through_gateway(settings) {
        return gateway::run(settings);
    }
    let client = Arc::new(client(settings)?);
    let interval = Duration::from_secs(settings.interval_seconds.max(1));
    loop {
        match send(&client, settings) {
            Ok(()) => std::thread::sleep(interval),
            Err(reason) => {
                eprintln!("{reason}");
                std::thread::sleep(BACKOFF.max(interval));
            }
        }
    }
}

fn main() -> std::process::ExitCode {
    let outcome = match Args::parse().command {
        // The key alone on standard output, so it can be piped or copied.
        Command::Key => new_key().map(|key| {
            let _ = writeln!(std::io::stdout(), "{key}");
        }),
        Command::Install { daemon, fingerprint, gateway_token, enroll, id, key, interval } => (|| {
            let settings = if let Some(code) = enroll {
                let given = gateway::enroll(&daemon, &code)?;
                eprintln!("Hestia added this machine as {}.", given.id);
                Settings { daemon, fingerprint: String::new(), gateway_token: Some(given.token), id: given.id, key: given.key, interval_seconds: interval, link: None }
            } else {
                let gateway_token = gateway_token.filter(|token| !token.trim().is_empty());
                Settings { daemon, fingerprint, gateway_token, id: id.unwrap_or_default(), key: key.unwrap_or_default(), interval_seconds: interval, link: None }
            };
            send_once(&settings)?;
            let path = settings::save(&settings)?;
            let exe = std::env::current_exe().map_err(|source| ReporterError::Read { path: PathBuf::from("hestia-reporter"), source })?;
            let started = service::install(&exe)?;
            eprintln!("{} Settings saved to {}; {started}.", took(&settings), path.display());
            Ok(())
        })(),
        Command::Run => settings::load().and_then(|settings| run(&settings)),
        Command::Once => settings::load().and_then(|settings| {
            send_once(&settings)?;
            eprintln!("{}", took(&settings));
            Ok(())
        }),
        Command::Uninstall => service::uninstall().and_then(|()| settings::remove()).map(|()| eprintln!("The reporter is stopped and removed.")),
        Command::Link { code, port } => link::link(&code, port).map(|_| {
            eprintln!(
                "Linked. The running reporter opens the link within a minute, and Hestia can open terminals here through the gateway. Its SSH login still needs its key: set the SSH server to accept keys only. Turn it off with hestia-reporter unlink."
            );
        }),
        Command::Unlink => link::unlink().map(|was| {
            eprintln!("{}", if was { "Unlinked. The running reporter closes the link within a minute." } else { "This machine was not linked." });
        }),
    };
    match outcome {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("hestia-reporter: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
