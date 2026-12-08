//! The daemon's socket to the gateway. It dials out with the daemon token and keeps one socket open, idle and free
//! when nothing happens. Each app on it gets its own Noise handshake: a paired app's key must be in the paired table,
//! and a pairing app must know the code in force. Once accepted, each stream the app opens is served by the API.
//! Reporters' readings arrive as text and take the same key check as the reporter port.

use std::collections::HashMap;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use hestia_link::mux::{Frame, Kind};
use hestia_link::noise::{Handshake, Identity, Session};
use hestia_link::pump::{Inlet, Outgoing, pump};
use hestia_link::socket::{Socket, dial};
use hestia_link::{LinkError, WELCOME};
use hestia_proto::gateway::{CHANNEL_BYTES, Control, paths};
use tokio::io::DuplexStream;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio_tungstenite::tungstenite::{Bytes, Message};

use super::admit::{Mode, admit};
use super::links;
use super::pairing::paired;
use super::serve;
use crate::api::{AppState, blocking};
use crate::reporters;

/// A protocol ping this often keeps the path open; the gateway answers it without waking.
const PING_EVERY: Duration = Duration::from_secs(30);
/// The first wait before dialling again, and the longest.
const BACKOFF_MIN: Duration = Duration::from_secs(1);
const BACKOFF_MAX: Duration = Duration::from_secs(120);
/// Where the daemon keeps its gateway key pair in `secrets.json`.
const IDENTITY_ID: &str = "gateway:identity";
/// Room in each stream's pipe to the API.
const PIPE: usize = 256 * 1024;

/// Where one app's channel stands.
enum Channel {
    /// Connected, waiting for its first handshake message.
    Waiting,
    /// Mid-handshake, in the mode its first message named.
    Shaking { noise: Box<Handshake>, mode: Mode },
    /// Accepted: its session, its key, and its open streams.
    Open { session: Session, key: String, streams: HashMap<u32, Inlet> },
    /// A linked machine: its session, its key, the streams the daemon opened on it, and the next stream's number.
    /// Its streams go to its SSH server, never to the API.
    Link { session: Session, key: String, streams: HashMap<u32, Inlet>, next: u32 },
}

/// Starts the link to `url` with the daemon `token`, in place of any running one: loads or makes the daemon's key
/// pair, starts serving tunnelled streams the first time, and dials.
///
/// # Errors
/// When the key pair cannot be read or kept.
pub fn start(state: &AppState, url: String, token: String) -> Result<(), String> {
    let identity = identity(state)?;
    let streams = state.gateway.streams.get_or_init(|| serve::start(state.clone())).clone();
    let task = tokio::spawn(run(state.clone(), url, token, identity, streams));
    state.gateway.running(task.abort_handle());
    Ok(())
}

/// The daemon's key pair, made once and sealed in `secrets.json`.
fn identity(state: &AppState) -> Result<Identity, String> {
    if let Some(kept) = state.secrets.get(IDENTITY_ID) {
        return Identity::from_private_hex(&kept).map_err(|error| error.to_string());
    }
    let identity = Identity::generate().map_err(|error| error.to_string())?;
    state.secrets.put(IDENTITY_ID, &identity.private_hex()).map_err(|error| error.to_string())?;
    Ok(identity)
}

/// Keeps the socket open, dialling again with a growing wait when it closes.
async fn run(state: AppState, url: String, token: String, identity: Identity, streams: UnboundedSender<DuplexStream>) {
    let mut wait = BACKOFF_MIN;
    loop {
        match dial(&url, paths::DAEMON, &token).await {
            Ok(socket) => {
                tracing::info!(%url, "gateway connected");
                state.gateway.connected(true, None);
                wait = BACKOFF_MIN;
                let why = carry(socket, &state, &identity, &streams).await.err().map(|error| error.to_string());
                state.gateway.links_down();
                tracing::info!(reason = why.as_deref().unwrap_or("closed"), "gateway disconnected");
                state.gateway.connected(false, why);
            }
            Err(error) => {
                tracing::warn!(%error, "gateway unreachable");
                state.gateway.connected(false, Some(error.to_string()));
            }
        }
        tokio::time::sleep(wait).await;
        wait = (wait * 2).min(BACKOFF_MAX);
    }
}

/// Serves one socket until it closes.
async fn carry(mut socket: Socket, state: &AppState, identity: &Identity, streams: &UnboundedSender<DuplexStream>) -> Result<(), LinkError> {
    let mut channels: HashMap<u32, Channel> = HashMap::new();
    let (out, mut outgoing) = unbounded_channel::<Outgoing>();
    let (openings, mut opening) = unbounded_channel::<(u32, DuplexStream)>();
    let mut ping = tokio::time::interval(PING_EVERY);
    ping.tick().await;
    loop {
        tokio::select! {
            Some((ch, frame)) = outgoing.recv() => {
                if let Some(Channel::Open { session, .. } | Channel::Link { session, .. }) = channels.get_mut(&ch) {
                    let sealed = session.seal(&frame.encode())?;
                    send(&mut socket, ch, &sealed).await?;
                }
            }
            Some((ch, pipe)) = opening.recv() => {
                if let Some(Channel::Link { session, streams, next, .. }) = channels.get_mut(&ch) {
                    let stream = *next;
                    *next = next.checked_add(1).unwrap_or(1);
                    streams.insert(stream, pump(pipe, ch, stream, out.clone()));
                    let sealed = session.seal(&Frame { stream, kind: Kind::Open, data: Vec::new() }.encode())?;
                    send(&mut socket, ch, &sealed).await?;
                }
            }
            message = socket.next() => match message {
                Some(Ok(Message::Binary(bytes))) => {
                    let Some((head, payload)) = bytes.split_at_checked(CHANNEL_BYTES) else { continue };
                    let ch = u32::from_be_bytes(head.try_into().unwrap_or_default());
                    let channel = channels.remove(&ch).unwrap_or(Channel::Waiting);
                    if let Some(next) = step(channel, payload, ch, state, identity, &out, streams, &openings, &mut socket).await {
                        channels.insert(ch, next);
                    } else {
                        state.gateway.link_down(ch);
                        kick(&mut socket, ch).await?;
                    }
                }
                Some(Ok(Message::Text(text))) => match serde_json::from_str::<Control>(&text) {
                    Ok(Control::Open { ch }) => { channels.insert(ch, Channel::Waiting); }
                    Ok(Control::Close { ch }) => {
                        channels.remove(&ch);
                        state.gateway.link_down(ch);
                    }
                    Ok(Control::Report(report)) => {
                        reporters::accept(&state.store, &state.secrets, &report.id, &report.key, report.output, report.every).await;
                    }
                    Ok(Control::Enroll(request)) => {
                        let answer = serde_json::to_string(&super::enroll::answer(state, request).await).unwrap_or_default();
                        socket.send(Message::Text(answer.into())).await.map_err(|_| LinkError::Closed)?;
                    }
                    _ => {}
                },
                Some(Ok(Message::Close(_)) | Err(_)) | None => return Ok(()),
                Some(Ok(_)) => {}
            },
            () = state.gateway.unpaired.notified() => {
                for ch in unpaired(state, &channels).await {
                    channels.remove(&ch);
                    state.gateway.link_down(ch);
                    kick(&mut socket, ch).await?;
                }
            }
            _ = ping.tick() => socket.send(Message::Ping(Bytes::new())).await.map_err(|_| LinkError::Closed)?,
        }
    }
}

/// Takes one message on an app's channel, and answers where the channel stands after it; none to close it.
#[allow(clippy::too_many_arguments)]
async fn step(
    channel: Channel,
    payload: &[u8],
    ch: u32,
    state: &AppState,
    identity: &Identity,
    out: &UnboundedSender<Outgoing>,
    streams: &UnboundedSender<DuplexStream>,
    openings: &UnboundedSender<(u32, DuplexStream)>,
    socket: &mut Socket,
) -> Option<Channel> {
    match channel {
        Channel::Waiting => {
            let (byte, first) = payload.split_first()?;
            let (mode, code) = Mode::of(*byte, &state.gateway)?;
            let mut noise = Handshake::responder(identity, code.as_deref()).ok()?;
            if noise.read(first).is_err() {
                mode.failed(&state.gateway);
                return None;
            }
            send(socket, ch, &noise.write(&[]).ok()?).await.ok()?;
            Some(Channel::Shaking { noise: Box::new(noise), mode })
        }
        Channel::Shaking { mut noise, mode } => {
            let Ok(name) = noise.read(payload) else {
                mode.failed(&state.gateway);
                return None;
            };
            let key = noise.remote_hex()?;
            let link = admit(state, &mode, &key, &name).await?;
            let mut session = noise.into_session().ok()?;
            send(socket, ch, &session.seal(WELCOME).ok()?).await.ok()?;
            match link {
                Some(connection) => {
                    state.gateway.link_up(connection, ch, openings.clone());
                    Some(Channel::Link { session, key, streams: HashMap::new(), next: 1 })
                }
                None => Some(Channel::Open { session, key, streams: HashMap::new() }),
            }
        }
        Channel::Link { mut session, key, streams: mut open, next } => {
            let frame = Frame::decode(&session.open(payload).ok()?)?;
            match frame.kind {
                // Only the daemon opens a stream on a link. A machine that tries is closed.
                Kind::Open => {
                    tracing::warn!(key = %&key[..16], "a linked machine tried to open a stream and was closed");
                    return None;
                }
                Kind::Data => {
                    if let Some(inlet) = open.get(&frame.stream) {
                        let _ = inlet.send(frame.data);
                    }
                }
                Kind::Close => {
                    if let Some(inlet) = open.remove(&frame.stream) {
                        let _ = inlet.send(Vec::new());
                    }
                }
            }
            Some(Channel::Link { session, key, streams: open, next })
        }
        Channel::Open { mut session, key, streams: mut open } => {
            let frame = Frame::decode(&session.open(payload).ok()?)?;
            match frame.kind {
                Kind::Open => {
                    let (ours, theirs) = tokio::io::duplex(PIPE);
                    open.insert(frame.stream, pump(ours, ch, frame.stream, out.clone()));
                    streams.send(theirs).ok()?;
                }
                Kind::Data => {
                    if let Some(inlet) = open.get(&frame.stream) {
                        let _ = inlet.send(frame.data);
                    }
                }
                Kind::Close => {
                    if let Some(inlet) = open.remove(&frame.stream) {
                        let _ = inlet.send(Vec::new());
                    }
                }
            }
            Some(Channel::Open { session, key, streams: open })
        }
    }
}

/// The channels whose app is no longer paired, or whose machine is no longer linked.
async fn unpaired(state: &AppState, channels: &HashMap<u32, Channel>) -> Vec<u32> {
    let open: Vec<(u32, String, bool)> = channels
        .iter()
        .filter_map(|(ch, channel)| match channel {
            Channel::Open { key, .. } => Some((*ch, key.clone(), false)),
            Channel::Link { key, .. } => Some((*ch, key.clone(), true)),
            Channel::Waiting | Channel::Shaking { .. } => None,
        })
        .collect();
    let store = state.store.clone();
    blocking(move || {
        Ok(open
            .into_iter()
            .filter(|(_, key, link)| if *link { !matches!(links::linked(&store, key), Ok(Some(_))) } else { !paired(&store, key).unwrap_or(false) })
            .map(|(ch, ..)| ch)
            .collect())
    })
    .await
    .unwrap_or_default()
}

/// Sends `bytes` to the app on channel `ch`.
async fn send(socket: &mut Socket, ch: u32, bytes: &[u8]) -> Result<(), LinkError> {
    let mut message = Vec::with_capacity(CHANNEL_BYTES + bytes.len());
    message.extend_from_slice(&ch.to_be_bytes());
    message.extend_from_slice(bytes);
    socket.send(Message::Binary(message.into())).await.map_err(|_| LinkError::Closed)
}

/// Asks the gateway to close the app on channel `ch`.
async fn kick(socket: &mut Socket, ch: u32) -> Result<(), LinkError> {
    let text = serde_json::to_string(&Control::Kick { ch }).unwrap_or_default();
    socket.send(Message::Text(text.into())).await.map_err(|_| LinkError::Closed)
}
