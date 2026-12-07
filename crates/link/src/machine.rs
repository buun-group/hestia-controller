//! The reporter's end of a link: the machine's own SSH server, reached by the daemon through the gateway. Linking runs
//! once, on the machine, with a one-time code the owner made in the app, and keeps both Noise keys. After that the
//! reporter holds one socket open on the gateway's app path and answers only the daemon whose key it kept.
//!
//! What the reporter allows, and nothing more: the daemon opens a stream, and the reporter joins it to this machine's
//! SSH server on loopback, on the one port chosen when linking. It never opens a stream itself, never dials anywhere
//! but loopback, and carries at most [`MAX_STREAMS`] at once. SSH runs end to end inside each stream, so the login
//! still needs the daemon's SSH key and the host key is still checked.

use std::collections::HashMap;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use hestia_proto::gateway::{Control, MODE_LINKED, MODE_LINKING, paths};
use tokio::net::TcpStream;
use tokio::sync::mpsc::unbounded_channel;
use tokio_tungstenite::tungstenite::{Bytes, Message};

use crate::LinkError;
use crate::app::handshake::{handshake_as, send};
use crate::app::session::{PING_EVERY, wait_online};
use crate::mux::{Frame, Kind};
use crate::noise::{Identity, Session};
use crate::pump::{Inlet, Outgoing, pump};
use crate::socket::{Socket, dial};

/// The only address a link ever reaches: this machine's loopback.
pub const LOOPBACK: &str = "127.0.0.1";
/// The SSH port when linking names none.
pub const DEFAULT_PORT: u16 = 22;
/// The most streams carried at once; more are refused, so a link cannot be used to exhaust the machine.
pub const MAX_STREAMS: usize = 16;
/// How long joining a stream to the SSH server may take. Loopback answers at once, or refuses at once.
const JOIN_TIMEOUT: Duration = Duration::from_secs(5);

/// What linking keeps: this machine's new key pair and the daemon's public key.
pub struct Linked {
    /// This machine's key pair for the link.
    pub identity: Identity,
    /// The daemon's public key, in hex.
    pub daemon: String,
}

/// A linked machine, as its reporter keeps it.
#[derive(Clone)]
pub struct Link {
    /// The gateway's address.
    pub url: String,
    /// The gateway's client token.
    pub token: String,
    /// This machine's key pair for the link.
    pub identity: Identity,
    /// The daemon's public key, in hex, kept when linking.
    pub daemon: String,
    /// The SSH server's port on loopback.
    pub port: u16,
}

/// Links this machine with the one-time `code` from the app, through the gateway at `url` with the client `token`.
/// Blocks until the daemon answers.
///
/// # Errors
/// When the gateway cannot be reached or refuses the token, the daemon is not connected, or the code is wrong.
pub fn link(url: &str, token: &str, code: &str) -> Result<Linked, LinkError> {
    crate::app::runtime()?.block_on(async {
        let identity = Identity::generate()?;
        let mut socket = dial(url, paths::APP, token).await?;
        // The daemon closes a link made with a wrong, spent or expired code and says nothing more.
        let (_, daemon) = handshake_as(&mut socket, &identity, MODE_LINKING, Some(code), &[]).await.map_err(|error| match error {
            LinkError::Closed | LinkError::Handshake => LinkError::WrongCode,
            other => other,
        })?;
        let _ = socket.close(None).await;
        Ok(Linked { identity, daemon })
    })
}

/// Holds the link open on one socket until it ends: a session with the daemon, again each time the daemon comes
/// back. Must run inside a Tokio runtime.
///
/// # Errors
/// When the gateway cannot be reached, or the daemon is not the one linked, or refuses this machine.
pub async fn serve(link: &Link) -> Result<(), LinkError> {
    let mut socket = dial(&link.url, paths::APP, &link.token).await?;
    loop {
        match handshake_as(&mut socket, &link.identity, MODE_LINKED, None, &[]).await {
            Ok((session, daemon)) => {
                if daemon != link.daemon {
                    return Err(LinkError::NotYourDaemon);
                }
                match carry(&mut socket, session, link.port).await {
                    Err(LinkError::DaemonAway) => {}
                    other => return other,
                }
            }
            Err(LinkError::DaemonAway) => {}
            Err(error) => return Err(error),
        }
        wait_online(&mut socket).await?;
    }
}

/// What to do with one frame from the daemon.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    /// Join a new stream to the SSH server.
    Join(u32),
    /// Pass bytes to a stream.
    Pass(u32, Vec<u8>),
    /// Close a stream.
    End(u32),
    /// Refuse a new stream: too many are open, or it is already open.
    Refuse(u32),
}

/// Decides one frame, given the streams open now.
fn decide(frame: Frame, open: &HashMap<u32, Inlet>) -> Step {
    match frame.kind {
        Kind::Open if open.contains_key(&frame.stream) || open.len() >= MAX_STREAMS => Step::Refuse(frame.stream),
        Kind::Open => Step::Join(frame.stream),
        Kind::Data => Step::Pass(frame.stream, frame.data),
        Kind::Close => Step::End(frame.stream),
    }
}

/// Carries the daemon's streams to the SSH server on `port` until the socket ends or the daemon goes away.
async fn carry(socket: &mut Socket, mut session: Session, port: u16) -> Result<(), LinkError> {
    let (out, mut outgoing) = unbounded_channel::<Outgoing>();
    let mut open: HashMap<u32, Inlet> = HashMap::new();
    let mut ping = tokio::time::interval(PING_EVERY);
    ping.tick().await;
    loop {
        tokio::select! {
            Some((_, frame)) = outgoing.recv() => {
                if frame.kind == Kind::Close {
                    open.remove(&frame.stream);
                }
                send(socket, session.seal(&frame.encode())?).await?;
            }
            message = socket.next() => match message {
                Some(Ok(Message::Binary(bytes))) => {
                    let Some(frame) = Frame::decode(&session.open(&bytes)?) else { continue };
                    match decide(frame, &open) {
                        Step::Join(stream) => match join(port).await {
                            Some(tcp) => { open.insert(stream, pump(tcp, 0, stream, out.clone())); }
                            None => send(socket, session.seal(&closed(stream))?).await?,
                        },
                        Step::Refuse(stream) => send(socket, session.seal(&closed(stream))?).await?,
                        Step::Pass(stream, data) => { if let Some(inlet) = open.get(&stream) { let _ = inlet.send(data); } }
                        Step::End(stream) => { if let Some(inlet) = open.remove(&stream) { let _ = inlet.send(Vec::new()); } }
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

/// A connection to the SSH server on loopback, or none when it does not answer.
async fn join(port: u16) -> Option<TcpStream> {
    let tcp = tokio::time::timeout(JOIN_TIMEOUT, TcpStream::connect((LOOPBACK, port))).await.ok()?.ok()?;
    let _ = tcp.set_nodelay(true);
    Some(tcp)
}

/// The frame that closes `stream`.
fn closed(stream: u32) -> Vec<u8> {
    Frame { stream, kind: Kind::Close, data: Vec::new() }.encode()
}

#[cfg(test)]
mod tests;
