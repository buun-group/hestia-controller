//! The gateway link. The Hestia Gateway (`infra/gateway`) is a relay the owner deploys on Cloudflare: the daemon dials
//! out to it, and apps and reporters anywhere connect to it. This crate is everything the Rust side needs for that:
//! the WebSocket to the gateway, Noise between an app and the daemon so the gateway sees only ciphertext, the streams
//! inside a session, and the app's local proxy. The daemon's side of a session lives in the daemon.

pub mod app;
mod code;
pub mod machine;
pub mod mux;
pub mod noise;
pub mod proof;
pub mod pump;
pub mod socket;

pub use code::{new_code, normalise_code};

/// What the daemon seals first once it accepts an app: the app waits for it, so a refusal shows at once.
pub const WELCOME: &[u8] = b"hestia";

/// What went wrong on the link, in words that say what to do.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LinkError {
    /// The gateway address is not one.
    #[error("{0} is not a gateway address. Write it like wss://hestia-gateway.you.workers.dev")]
    BadUrl(String),
    /// Plain WebSocket to another machine.
    #[error("{0} is plain ws://, which only reaches this machine. Use wss://")]
    PlainRemote(String),
    /// The token cannot go in a header.
    #[error("the gateway token has characters a header cannot carry. Paste it again.")]
    BadToken,
    /// The gateway refused the token.
    #[error("the gateway refused the token. Check it matches the one set on the gateway.")]
    Refused,
    /// The gateway could not be reached.
    #[error("cannot reach the gateway: {0}")]
    Unreachable(String),
    /// The socket closed.
    #[error("the gateway closed the connection.")]
    Closed,
    /// A step took too long.
    #[error("the daemon did not answer in time.")]
    Timeout,
    /// The daemon is not connected to the gateway.
    #[error("the daemon is not connected to the gateway. Start it, and check [gateway] in its config.toml.")]
    DaemonAway,
    /// The handshake failed.
    #[error("the daemon refused this app. Pair it again from the daemon's Settings.")]
    Handshake,
    /// Pairing with a wrong or used code.
    #[error("the code was wrong or has expired. Make a new one in the daemon's Settings, Remote access.")]
    WrongCode,
    /// A pairing code that is not one.
    #[error("that is not a pairing code. It looks like K7QF-3MZD-9WXR.")]
    BadCode,
    /// A key that is not one.
    #[error("the kept key is damaged. Pair this app again.")]
    BadKey,
    /// The daemon behind the gateway is not the one paired.
    #[error("the daemon behind the gateway is not the one this app paired with. Pair again if you moved it.")]
    NotYourDaemon,
    /// A message failed its check.
    #[error("a message from the daemon failed its check, so the link was closed.")]
    Tampered,
    /// No randomness.
    #[error("the system gave no randomness.")]
    Random,
    /// Noise refused an operation.
    #[error("the encrypted link failed: {0}")]
    Noise(String),
}

/// `bytes` in lower-case hex.
#[must_use]
pub fn to_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// The bytes `hex` spells, or none when it is not hex.
#[must_use]
pub fn from_hex(hex: &str) -> Option<Vec<u8>> {
    let hex = hex.trim();
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    (0..hex.len()).step_by(2).map(|at| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok()).collect()
}
