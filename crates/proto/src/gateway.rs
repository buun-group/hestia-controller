//! The Hestia Gateway's wire. The gateway is a relay the owner deploys on Cloudflare (`infra/gateway`): the daemon
//! dials out to it, and apps and reporters anywhere connect to it, each over one WebSocket. It routes bytes by
//! channel and never reads what an app and the daemon say, which is Noise, end to end. Every message it relays is
//! described here, and the daemon's own routes for pairing and the gateway's state.

use serde::{Deserialize, Serialize};

/// The gateway's paths. Each takes `Upgrade: websocket` and a bearer token.
pub mod paths {
    /// The daemon's socket, with the daemon token.
    pub const DAEMON: &str = "/v1/daemon";
    /// An app's socket, with the client token.
    pub const APP: &str = "/v1/app";
    /// A reporter's socket, with the client token.
    pub const REPORTER: &str = "/v1/reporter";
    /// A machine enrolling with a one-time code, with no token: one [`super::EnrollHello`], one answer, then closed.
    pub const ENROLL: &str = "/v1/enroll";
    /// The Linux and macOS install script, with the gateway's own address in it. Plain `GET`, no token.
    pub const INSTALL_SH: &str = "/install.sh";
    /// The Windows install script, with the gateway's own address in it. Plain `GET`, no token.
    pub const INSTALL_PS1: &str = "/install.ps1";
}

/// Bytes of the channel number, big-endian, in front of every binary message between the gateway and the daemon.
pub const CHANNEL_BYTES: usize = 4;

/// An app's first handshake message starts with this byte when it is already paired.
pub const MODE_PAIRED: u8 = 0;
/// An app's first handshake message starts with this byte when it pairs with a one-time code.
pub const MODE_PAIRING: u8 = 1;
/// A reporter's first handshake message starts with this byte when it links its machine's SSH server to the daemon
/// with a one-time link code. A link never reaches the API: the daemon only opens SSH streams to it.
pub const MODE_LINKING: u8 = 2;
/// A reporter's first handshake message starts with this byte when its machine is already linked.
pub const MODE_LINKED: u8 = 3;

/// A text message between the gateway and the daemon or an app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Control {
    /// Gateway to daemon: an app connected on channel `ch`.
    Open {
        /// The app's channel.
        ch: u32,
    },
    /// Gateway to daemon: the app on channel `ch` left.
    Close {
        /// The app's channel.
        ch: u32,
    },
    /// Daemon to gateway: close the app on channel `ch`, which failed its handshake.
    Kick {
        /// The app's channel.
        ch: u32,
    },
    /// Gateway to daemon: a reporter's readings, relayed as they came, or kept while the daemon was away.
    Report(GatewayReport),
    /// Gateway to daemon: a machine on enroll channel `ch` offers a one-time code.
    Enroll(EnrollRequest),
    /// Daemon to gateway, then gateway to the machine: the code was good; here is the machine's reporter connection.
    Enrolled(Enrolled),
    /// Daemon to gateway, then gateway to the machine: the code was refused, and why.
    Refuse {
        /// The enroll channel.
        ch: u32,
        /// What to do about it.
        why: String,
    },
    /// Gateway to app: the daemon is connected.
    Online,
    /// Gateway to app: the daemon is not connected.
    Offline,
}

/// What a reporter sends the gateway: its connection's id and key, and the readings. The daemon checks the key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GatewayReport {
    /// The reporter connection's id.
    pub id: String,
    /// The reporter connection's key.
    pub key: String,
    /// The readings, as `hestia-reporter` reads them.
    pub output: String,
    /// The most seconds the reporter waits between reports.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub every: Option<u64>,
}

/// What a machine sends first on [`paths::ENROLL`]: the code from Hestia's Add a machine, and its own name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnrollHello {
    /// The one-time code, such as `K7QF-3MZD-9WXR`.
    pub code: String,
    /// The machine's name, for its connection in Hestia.
    pub name: String,
    /// `windows`, `linux` or `macos`.
    pub os: String,
}

/// An [`EnrollHello`] as the daemon receives it, with the enroll channel the gateway gave it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnrollRequest {
    /// The enroll channel, for the answer.
    pub ch: u32,
    /// The one-time code.
    pub code: String,
    /// The machine's name.
    pub name: String,
    /// Its system.
    pub os: String,
}

/// The daemon's answer to a good code: the reporter connection made for the machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Enrolled {
    /// The enroll channel.
    pub ch: u32,
    /// The reporter connection's id.
    pub id: String,
    /// Its key.
    pub key: String,
    /// The gateway's client token, which reporters connect with.
    pub token: String,
}

/// The answer to `POST /v1/gateway/enroll`: a code for Add a machine, and the lines that use it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnrollCode {
    /// The code, such as `K7QF-3MZD-9WXR`.
    pub code: String,
    /// When it stops working, in Unix milliseconds.
    pub expires_at: u64,
    /// The line for a Linux or macOS terminal.
    pub unix: String,
    /// The line for an admin PowerShell on Windows.
    pub windows: String,
}

/// The answer to `GET /v1/gateway`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GatewayStatus {
    /// The gateway's address, when one is set up, in `config.toml` or in the app.
    pub url: Option<String>,
    /// True when `[gateway]` in `config.toml` set it up, so only that file changes it.
    #[serde(default)]
    pub from_config: bool,
    /// True when the client token is known, so terminal installs send reporters through the gateway.
    #[serde(default)]
    pub reporters: bool,
    /// True while the daemon's socket to the gateway is open.
    pub connected: bool,
    /// Why the last connection failed, when it did.
    pub error: Option<String>,
    /// The apps paired to reach this daemon through the gateway.
    pub devices: Vec<GatewayDevice>,
}

/// `PUT /v1/gateway`: sets the gateway up from the app. Both tokens go once; the daemon seals them in `secrets.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GatewaySetup {
    /// The gateway's address, such as `wss://hestia-gateway.you.workers.dev`.
    pub url: String,
    /// The gateway's `DAEMON_TOKEN`.
    pub token: String,
    /// The gateway's `CLIENT_TOKEN`, for reporter installs; may be empty.
    #[serde(default)]
    pub client_token: String,
}

/// An app paired to reach the daemon through the gateway.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GatewayDevice {
    /// Its Noise public key, in hex: its identity.
    pub key: String,
    /// The name it gave when it paired.
    pub name: String,
    /// When it paired, in Unix milliseconds.
    pub created_at: u64,
}

/// The answer to `POST /v1/gateway/pair`: a code to type into the app being paired.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairCode {
    /// The code, such as `K7QF-3MZD-9WXR`.
    pub code: String,
    /// When it stops working, in Unix milliseconds.
    pub expires_at: u64,
}

/// The longest name an app gives when it pairs.
pub const DEVICE_NAME_MAX: usize = 64;
