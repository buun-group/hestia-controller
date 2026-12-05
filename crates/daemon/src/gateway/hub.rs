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
use hestia_proto::gateway::{CHANNEL_BYTES, Control, MODE_PAIRING, paths};
use tokio::io::DuplexStream;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio_tungstenite::tungstenite::{Bytes, Message};

use super::{IDENTITY_ID, add_device, audit_as, paired, serve};
use crate::api::{AppState, blocking};
use crate::config::GatewayConfig;
use crate::reporters;

/// A protocol ping this often keeps the path open; the gateway answers it without waking.
const PING_EVERY: Duration = Duration::from_secs(30);
/// The first wait before dialling again, and the longest.
const BACKOFF_MIN: Duration = Duration::from_secs(1);
const BACKOFF_MAX: Duration = Duration::from_secs(120);
/// Room in each stream's pipe to the API.
const PIPE: usize = 256 * 1024;

/// Where one app's channel stands.
enum Channel {
    /// Connected, waiting for its first handshake message.
    Waiting,
    /// Mid-handshake; `pairing` when it came with the pairing code.
    Shaking { noise: Box<Handshake>, pairing: bool },
    /// Accepted: its session, its key, and its open streams.
    Open { session: Session, key: String, streams: HashMap<u32, Inlet> },
}

/// Starts the gateway link when `[gateway]` is set: reads its token, loads or makes the daemon's key pair, and dials.
pub fn start(state: &AppState, config: &GatewayConfig) {
    state.gateway.configure(&config.url, std::env::var(&config.client_token_env).ok().filter(|token| !token.trim().is_empty()));
    let token = match std::env::var(&config.token_env) {
        Ok(token) if !token.trim().is_empty() => token,
        _ => {
            let why = format!("set {} to the gateway's daemon token, then restart the daemon.", config.token_env);
            tracing::warn!("gateway not started: {why}");
            state.gateway.connected(false, Some(why));
            return;
        }
    };
    let identity = match identity(state) {
        Ok(identity) => identity,
        Err(why) => {
            tracing::warn!("gateway not started: {why}");
            state.gateway.connected(false, Some(why));
            return;
        }
    };
    let streams = serve::start(state.clone());
    tokio::spawn(run(state.clone(), config.url.clone(), token, identity, streams));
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
    let mut ping = tokio::time::interval(PING_EVERY);
    ping.tick().await;
    loop {
        tokio::select! {
            Some((ch, frame)) = outgoing.recv() => {
                if let Some(Channel::Open { session, .. }) = channels.get_mut(&ch) {
                    let sealed = session.seal(&frame.encode())?;
                    send(&mut socket, ch, &sealed).await?;
                }
            }
            message = socket.next() => match message {
                Some(Ok(Message::Binary(bytes))) => {
                    let Some((head, payload)) = bytes.split_at_checked(CHANNEL_BYTES) else { continue };
                    let ch = u32::from_be_bytes(head.try_into().unwrap_or_default());
                    let channel = channels.remove(&ch).unwrap_or(Channel::Waiting);
                    match step(channel, payload, ch, state, identity, &out, streams, &mut socket).await {
                        Some(next) => { channels.insert(ch, next); }
                        None => kick(&mut socket, ch).await?,
                    }
                }
                Some(Ok(Message::Text(text))) => match serde_json::from_str::<Control>(&text) {
                    Ok(Control::Open { ch }) => { channels.insert(ch, Channel::Waiting); }
                    Ok(Control::Close { ch }) => { channels.remove(&ch); }
                    Ok(Control::Report(report)) => {
                        reporters::accept(&state.store, &state.secrets, &report.id, &report.key, report.output, report.every).await;
                    }
                    _ => {}
                },
                Some(Ok(Message::Close(_)) | Err(_)) | None => return Ok(()),
                Some(Ok(_)) => {}
            },
            () = state.gateway.unpaired.notified() => {
                for ch in unpaired(state, &channels).await {
                    channels.remove(&ch);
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
    socket: &mut Socket,
) -> Option<Channel> {
    match channel {
        Channel::Waiting => {
            let (mode, first) = payload.split_first()?;
            let pairing = *mode == MODE_PAIRING;
            let code = if pairing { Some(state.gateway.code()?) } else { None };
            let mut noise = Handshake::responder(identity, code.as_deref()).ok()?;
            if noise.read(first).is_err() {
                if pairing {
                    state.gateway.code_failed();
                }
                return None;
            }
            send(socket, ch, &noise.write(&[]).ok()?).await.ok()?;
            Some(Channel::Shaking { noise: Box::new(noise), pairing })
        }
        Channel::Shaking { mut noise, pairing } => {
            let Ok(name) = noise.read(payload) else {
                if pairing {
                    state.gateway.code_failed();
                }
                return None;
            };
            let key = noise.remote_hex()?;
            let (store, row) = (state.store.clone(), key.clone());
            if pairing {
                let name = String::from_utf8_lossy(&name).into_owned();
                let named = name.clone();
                blocking(move || add_device(&store, &row, &named)).await.ok()?;
                state.gateway.code_used();
                tracing::info!(key = %&key[..16], "an app paired through the gateway");
                audit_as(state, name.clone(), true, format!("Paired {name} through the gateway, key {}.", &key[..16])).await;
            } else if !blocking(move || paired(&store, &row)).await.unwrap_or(false) {
                tracing::warn!(key = %&key[..16], "an unpaired app was refused");
                return None;
            }
            let mut session = noise.into_session().ok()?;
            send(socket, ch, &session.seal(WELCOME).ok()?).await.ok()?;
            Some(Channel::Open { session, key, streams: HashMap::new() })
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

/// The channels whose app is no longer paired.
async fn unpaired(state: &AppState, channels: &HashMap<u32, Channel>) -> Vec<u32> {
    let open: Vec<(u32, String)> =
        channels.iter().filter_map(|(ch, channel)| if let Channel::Open { key, .. } = channel { Some((*ch, key.clone())) } else { None }).collect();
    let store = state.store.clone();
    blocking(move || Ok(open.into_iter().filter(|(_, key)| !paired(&store, key).unwrap_or(false)).map(|(ch, _)| ch).collect())).await.unwrap_or_default()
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
