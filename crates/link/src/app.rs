//! The app's end of the gateway. Pairing runs once, with the daemon's one-time code, and keeps both keys. After that
//! the app runs a proxy on this machine's loopback: every HTTP connection the app makes to it (API calls, terminals)
//! becomes a stream in one Noise session with the daemon, over one gateway socket. While the daemon is away the
//! socket stays open and idle, which costs nothing, and the session starts again when the gateway says it is back.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use hestia_proto::gateway::{Control, MODE_PAIRED, MODE_PAIRING, paths};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Notify;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio_tungstenite::tungstenite::{Bytes, Message};

use crate::mux::{Frame, Kind};
use crate::noise::{Handshake, Identity, Session};
use crate::pump::{Inlet, Outgoing, pump};
use crate::socket::{Socket, dial};
use crate::{LinkError, WELCOME};

/// A protocol ping this often keeps the path open; the gateway answers it without waking.
const PING_EVERY: Duration = Duration::from_secs(30);
/// The first wait before trying the gateway again, and the longest.
const BACKOFF_MIN: Duration = Duration::from_secs(1);
const BACKOFF_MAX: Duration = Duration::from_secs(60);
/// How long a handshake step may take.
const STEP_TIMEOUT: Duration = Duration::from_secs(20);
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

fn runtime() -> Result<tokio::runtime::Runtime, LinkError> {
    tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|error| LinkError::Unreachable(error.to_string()))
}

fn set(state: &Mutex<LinkState>, value: LinkState) {
    *state.lock().unwrap_or_else(PoisonError::into_inner) = value;
}

/// Accepts the app's connections and keeps a session open, trying again with a growing wait when it fails.
async fn run(remote: Remote, listener: std::net::TcpListener, state: Arc<Mutex<LinkState>>) {
    let Ok(listener) = TcpListener::from_std(listener) else { return };
    let (accepted, mut connections) = unbounded_channel();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let _ = tcp.set_nodelay(true);
            if accepted.send(tcp).is_err() {
                return;
            }
        }
    });
    let mut wait = BACKOFF_MIN;
    loop {
        set(&state, LinkState::Connecting);
        match connect(&remote, &mut connections, &state).await {
            Ok(()) => wait = BACKOFF_MIN,
            // Refused for good: trying again would only spend the gateway's requests. Pairing again starts anew.
            Err(error @ (LinkError::Handshake | LinkError::NotYourDaemon | LinkError::Refused)) => {
                set(&state, LinkState::Failed(error.to_string()));
                return;
            }
            Err(error) => set(&state, LinkState::Failed(error.to_string())),
        }
        // A connection made while there is no session fails at once, rather than waiting.
        while connections.try_recv().is_ok() {}
        tokio::time::sleep(wait).await;
        wait = (wait * 2).min(BACKOFF_MAX);
    }
}

/// One gateway socket: a session with the daemon, again each time the daemon comes back, until the socket ends.
async fn connect(remote: &Remote, connections: &mut UnboundedReceiver<TcpStream>, state: &Mutex<LinkState>) -> Result<(), LinkError> {
    let mut socket = dial(&remote.url, paths::APP, &remote.token).await?;
    loop {
        match handshake(&mut socket, &remote.identity, None, &[]).await {
            Ok((session, daemon)) => {
                if daemon != remote.daemon {
                    return Err(LinkError::NotYourDaemon);
                }
                set(state, LinkState::Online);
                match carry(&mut socket, session, connections).await {
                    Err(LinkError::DaemonAway) => {}
                    other => return other,
                }
            }
            Err(LinkError::DaemonAway) => {}
            Err(error) => return Err(error),
        }
        set(state, LinkState::DaemonAway);
        wait_online(&mut socket).await?;
        set(state, LinkState::Connecting);
    }
}

/// Runs the handshake as the app, and waits for the daemon's welcome. Answers the session and the daemon's key.
async fn handshake(socket: &mut Socket, identity: &Identity, code: Option<&str>, payload: &[u8]) -> Result<(Session, String), LinkError> {
    let mut noise = Handshake::initiator(identity, code)?;
    let mut first = vec![if code.is_some() { MODE_PAIRING } else { MODE_PAIRED }];
    first.extend(noise.write(&[])?);
    send(socket, first).await?;
    let reply = step(next_binary(socket)).await?;
    noise.read(&reply)?;
    send(socket, noise.write(payload)?).await?;
    let daemon = noise.remote_hex().ok_or(LinkError::Handshake)?;
    let mut session = noise.into_session()?;
    // The daemon closes, rather than welcomes, an app it refuses: a wrong code when pairing, else a key it no longer
    // knows.
    let welcome = step(next_binary(socket)).await.map_err(|error| match (error, code.is_some()) {
        (LinkError::Closed, true) => LinkError::WrongCode,
        (LinkError::Closed, false) => LinkError::Handshake,
        (other, _) => other,
    })?;
    if session.open(&welcome)? != WELCOME {
        return Err(LinkError::Handshake);
    }
    Ok((session, daemon))
}

async fn step<T>(future: impl Future<Output = Result<T, LinkError>>) -> Result<T, LinkError> {
    tokio::time::timeout(STEP_TIMEOUT, future).await.map_err(|_| LinkError::Timeout)?
}

/// The next binary message, passing over the gateway's word that the daemon is online.
async fn next_binary(socket: &mut Socket) -> Result<Vec<u8>, LinkError> {
    loop {
        match socket.next().await {
            Some(Ok(Message::Binary(bytes))) => return Ok(bytes.to_vec()),
            Some(Ok(Message::Text(text))) => {
                if serde_json::from_str::<Control>(&text).is_ok_and(|control| control == Control::Offline) {
                    return Err(LinkError::DaemonAway);
                }
            }
            Some(Ok(Message::Close(_)) | Err(_)) | None => return Err(LinkError::Closed),
            Some(Ok(_)) => {}
        }
    }
}

/// Waits on the open socket until the gateway says the daemon is back, pinging so the path stays open.
async fn wait_online(socket: &mut Socket) -> Result<(), LinkError> {
    let mut ping = tokio::time::interval(PING_EVERY);
    ping.tick().await;
    loop {
        tokio::select! {
            message = socket.next() => match message {
                Some(Ok(Message::Text(text))) if serde_json::from_str::<Control>(&text).is_ok_and(|control| control == Control::Online) => return Ok(()),
                Some(Ok(Message::Close(_)) | Err(_)) | None => return Err(LinkError::Closed),
                _ => {}
            },
            _ = ping.tick() => socket.send(Message::Ping(Bytes::new())).await.map_err(|_| LinkError::Closed)?,
        }
    }
}

/// Carries the app's connections as streams in `session` until the socket ends or the daemon goes away.
async fn carry(socket: &mut Socket, mut session: Session, connections: &mut UnboundedReceiver<TcpStream>) -> Result<(), LinkError> {
    let (out, mut outgoing) = unbounded_channel::<Outgoing>();
    let mut streams: HashMap<u32, Inlet> = HashMap::new();
    let mut next: u32 = 1;
    let mut ping = tokio::time::interval(PING_EVERY);
    ping.tick().await;
    loop {
        tokio::select! {
            Some(tcp) = connections.recv() => {
                let stream = next;
                next = next.checked_add(1).unwrap_or(1);
                streams.insert(stream, pump(tcp, 0, stream, out.clone()));
                send(socket, session.seal(&Frame { stream, kind: Kind::Open, data: Vec::new() }.encode())?).await?;
            }
            Some((_, frame)) = outgoing.recv() => send(socket, session.seal(&frame.encode())?).await?,
            message = socket.next() => match message {
                Some(Ok(Message::Binary(bytes))) => {
                    let Some(frame) = Frame::decode(&session.open(&bytes)?) else { continue };
                    match frame.kind {
                        Kind::Data => { if let Some(inlet) = streams.get(&frame.stream) { let _ = inlet.send(frame.data); } }
                        Kind::Close => { if let Some(inlet) = streams.remove(&frame.stream) { let _ = inlet.send(Vec::new()); } }
                        Kind::Open => {}
                    }
                }
                Some(Ok(Message::Text(text))) => {
                    if serde_json::from_str::<Control>(&text).is_ok_and(|control| control == Control::Offline) {
                        return Err(LinkError::DaemonAway);
                    }
                }
                Some(Ok(Message::Close(_)) | Err(_)) | None => return Ok(()),
                Some(Ok(_)) => {}
            },
            _ = ping.tick() => socket.send(Message::Ping(Bytes::new())).await.map_err(|_| LinkError::Closed)?,
        }
    }
}

async fn send(socket: &mut Socket, bytes: Vec<u8>) -> Result<(), LinkError> {
    socket.send(Message::Binary(bytes.into())).await.map_err(|_| LinkError::Closed)
}
