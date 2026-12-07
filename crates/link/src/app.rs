//! The app's end of the gateway. Pairing runs once, with the daemon's one-time code, and keeps both keys. After that
//! the app runs a proxy on this machine's loopback: every HTTP connection the app makes to it (API calls, terminals)
//! becomes a stream in one Noise session with the daemon, over one gateway socket. While the daemon is away the
//! socket stays open and idle, which costs nothing, and the session starts again when the gateway says it is back.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};

use hestia_proto::gateway::paths;
use tokio::sync::Notify;

use crate::LinkError;
use crate::noise::Identity;
use crate::socket::dial;

pub(crate) mod handshake;
pub(crate) mod session;

use handshake::handshake;
use session::run;

/// Where the proxy listens: any free port on loopback.
const LOOPBACK: &str = "127.0.0.1:0";

/// A paired daemon, as the app keeps it.
#[derive(Clone)]
pub struct Remote {
    /// The gateway's address, such as `wss://hestia-gateway.you.workers.dev`.
    pub url: String,
    /// The gateway's client token.
    pub token: String,
    /// This app's key pair.
    pub identity: Identity,
    /// The daemon's public key, in hex, kept when pairing.
    pub daemon: String,
}

/// What pairing keeps: this app's new key pair and the daemon's public key.
pub struct Paired {
    /// This app's key pair.
    pub identity: Identity,
    /// The daemon's public key, in hex.
    pub daemon: String,
}

/// Where the proxy's link stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkState {
    /// Reaching the gateway or shaking hands.
    Connecting,
    /// The daemon answers.
    Online,
    /// The gateway is reached but the daemon is not connected to it.
    DaemonAway,
    /// The last try failed, and why; it tries again.
    Failed(String),
}

/// The running proxy. Dropping it closes the socket and the port.
pub struct Proxy {
    addr: SocketAddr,
    state: Arc<Mutex<LinkState>>,
    stop: Arc<Notify>,
}

impl Drop for Proxy {
    fn drop(&mut self) {
        self.stop.notify_one();
    }
}

impl Proxy {
    /// Where the app sends its HTTP: `http://` and this address.
    #[must_use]
    pub const fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Where the link stands now.
    #[must_use]
    pub fn state(&self) -> LinkState {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

/// Pairs with the daemon through the gateway at `url`, with the client `token` and the daemon's one-time `code`, as
/// `name`. Blocks until the daemon answers.
///
/// # Errors
/// When the gateway cannot be reached or refuses the token, the daemon is not connected, or the code is wrong.
pub fn pair(url: &str, token: &str, code: &str, name: &str) -> Result<Paired, LinkError> {
    runtime()?.block_on(async {
        let identity = Identity::generate()?;
        let mut socket = dial(url, paths::APP, token).await?;
        // The daemon closes a pairing with a wrong, spent or expired code, and says nothing more, so a close here
        // means the code.
        let (_, daemon) = handshake(&mut socket, &identity, Some(code), name.as_bytes()).await.map_err(|error| match error {
            LinkError::Closed | LinkError::Handshake => LinkError::WrongCode,
            other => other,
        })?;
        let _ = socket.close(None).await;
        Ok(Paired { identity, daemon })
    })
}

/// Starts the proxy for `remote` on its own thread, and answers where it listens.
///
/// # Errors
/// When no loopback port is free.
pub fn start(remote: Remote) -> Result<Proxy, LinkError> {
    let listener = std::net::TcpListener::bind(LOOPBACK).map_err(|error| LinkError::Unreachable(error.to_string()))?;
    listener.set_nonblocking(true).map_err(|error| LinkError::Unreachable(error.to_string()))?;
    let addr = listener.local_addr().map_err(|error| LinkError::Unreachable(error.to_string()))?;
    let state = Arc::new(Mutex::new(LinkState::Connecting));
    let shared = Arc::clone(&state);
    let runtime = runtime()?;
    let stop = Arc::new(Notify::new());
    let stopped = Arc::clone(&stop);
    std::thread::Builder::new()
        .name("hestia-gateway".to_owned())
        .spawn(move || {
            runtime.block_on(async {
                tokio::select! {
                    () = run(remote, listener, shared) => {}
                    () = stopped.notified() => {}
                }
            });
        })
        .map_err(|error| LinkError::Unreachable(error.to_string()))?;
    Ok(Proxy { addr, state, stop })
}

pub(crate) fn runtime() -> Result<tokio::runtime::Runtime, LinkError> {
    tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|error| LinkError::Unreachable(error.to_string()))
}

fn set(state: &Mutex<LinkState>, value: LinkState) {
    *state.lock().unwrap_or_else(PoisonError::into_inner) = value;
}
