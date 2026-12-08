//! The app's side of the Noise handshake through the gateway, and the socket helpers it needs. The first message
//! carries a mode byte: paired, or pairing with a one-time code. The daemon answers a refusal by closing.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use hestia_proto::gateway::{Control, MODE_PAIRED, MODE_PAIRING};
use tokio_tungstenite::tungstenite::Message;

use crate::noise::{Handshake, Identity, Session};
use crate::socket::Socket;
use crate::{LinkError, WELCOME};

/// How long a handshake step may take.
const STEP_TIMEOUT: Duration = Duration::from_secs(20);

/// Runs the handshake as the app, and waits for the daemon's welcome. Answers the session and the daemon's key.
pub(super) async fn handshake(socket: &mut Socket, identity: &Identity, code: Option<&str>, payload: &[u8]) -> Result<(Session, String), LinkError> {
    handshake_as(socket, identity, if code.is_some() { MODE_PAIRING } else { MODE_PAIRED }, code, payload).await
}

/// Runs the handshake in `mode`, keyed by `code` when it has one, and waits for the daemon's welcome. Answers the
/// session and the daemon's key.
pub(crate) async fn handshake_as(
    socket: &mut Socket,
    identity: &Identity,
    mode: u8,
    code: Option<&str>,
    payload: &[u8],
) -> Result<(Session, String), LinkError> {
    let mut noise = Handshake::initiator(identity, code)?;
    let mut first = vec![mode];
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
pub(crate) async fn next_binary(socket: &mut Socket) -> Result<Vec<u8>, LinkError> {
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

pub(crate) async fn send(socket: &mut Socket, bytes: Vec<u8>) -> Result<(), LinkError> {
    socket.send(Message::Binary(bytes.into())).await.map_err(|_| LinkError::Closed)
}
