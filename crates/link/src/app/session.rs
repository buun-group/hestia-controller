//! The proxy's running half: one gateway socket, a session with the daemon on it (again each time the daemon comes
//! back), and every local connection carried as a stream in that session. While the daemon is away the socket stays
//! open and idle, waiting for the gateway's word that it is back.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use hestia_proto::gateway::{Control, paths};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio_tungstenite::tungstenite::{Bytes, Message};

use super::handshake::{handshake, send};
use super::{LinkState, Remote, set};
use crate::LinkError;
use crate::mux::{Frame, Kind};
use crate::noise::Session;
use crate::pump::{Inlet, Outgoing, pump};
use crate::socket::{Socket, dial};

/// A protocol ping this often keeps the path open; the gateway answers it without waking.
pub(crate) const PING_EVERY: Duration = Duration::from_secs(30);
/// The first wait before trying the gateway again, and the longest.
const BACKOFF_MIN: Duration = Duration::from_secs(1);
const BACKOFF_MAX: Duration = Duration::from_secs(60);

/// Accepts the app's connections and keeps a session open, trying again with a growing wait when it fails.
pub(super) async fn run(remote: Remote, listener: std::net::TcpListener, state: Arc<Mutex<LinkState>>) {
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

/// Waits on the open socket until the gateway says the daemon is back, pinging so the path stays open.
pub(crate) async fn wait_online(socket: &mut Socket) -> Result<(), LinkError> {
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
