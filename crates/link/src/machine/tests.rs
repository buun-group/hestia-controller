//! The reporter's end of a link, alone and end to end: a relay on loopback that carries messages the way the gateway
//! does, a daemon that runs the real handshake, and an SSH server stand-in that greets and echoes.

use std::net::SocketAddr;

use futures_util::{SinkExt, StreamExt};
use hestia_proto::gateway::{CHANNEL_BYTES, Control, MODE_LINKED, paths};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};

use super::*;
use crate::WELCOME;
use crate::noise::Handshake;

/// The relay's token, and the one channel it gives the app.
const TOKEN: &str = "test-token";
const CHANNEL: u32 = 7;
/// What the SSH server stand-in says first.
const BANNER: &[u8] = b"SSH-2.0-stand-in\r\n";

fn frame(stream: u32, kind: Kind) -> Frame {
    Frame { stream, kind, data: b"x".to_vec() }
}

#[test]
fn a_new_stream_joins_until_too_many_are_open() {
    let mut open: HashMap<u32, Inlet> = HashMap::new();
    assert_eq!(decide(frame(1, Kind::Open), &open), Step::Join(1));
    for stream in 0..u32::try_from(MAX_STREAMS).unwrap_or(u32::MAX) {
        open.insert(stream, unbounded_channel().0);
    }
    assert_eq!(decide(frame(99, Kind::Open), &open), Step::Refuse(99));
}

#[test]
fn a_stream_already_open_is_not_opened_twice() {
    let open: HashMap<u32, Inlet> = HashMap::from([(3, unbounded_channel().0)]);
    assert_eq!(decide(frame(3, Kind::Open), &open), Step::Refuse(3));
    assert_eq!(decide(frame(3, Kind::Data), &open), Step::Pass(3, b"x".to_vec()));
    assert_eq!(decide(frame(3, Kind::Close), &open), Step::End(3));
}

#[tokio::test]
async fn a_join_only_ever_reaches_loopback() -> Result<(), std::io::Error> {
    let listener = TcpListener::bind((LOOPBACK, 0)).await?;
    let port = listener.local_addr()?.port();
    let tcp = join(port).await.ok_or_else(|| std::io::Error::other("no join"))?;
    assert!(tcp.peer_addr()?.ip().is_loopback());
    drop(listener);
    assert!(join(port).await.is_none(), "a port nothing listens on is refused, not waited on");
    Ok(())
}

/// Accepts one websocket, answering the path it asked for.
async fn accept(listener: &TcpListener) -> Option<(String, WebSocketStream<TcpStream>)> {
    let (tcp, _) = listener.accept().await.ok()?;
    let mut path = String::new();
    let ws = tokio_tungstenite::accept_hdr_async(tcp, |request: &Request, response: Response| {
        path = request.uri().path().to_owned();
        Ok(response)
    })
    .await
    .ok()?;
    Some((path, ws))
}

/// A relay that behaves as the gateway does for one daemon, then one app on [`CHANNEL`]: it tells the daemon the
/// channel opened, puts the channel in front of the app's messages, and takes it off the daemon's.
async fn relay() -> Result<String, std::io::Error> {
    let listener = TcpListener::bind((LOOPBACK, 0)).await?;
    let addr: SocketAddr = listener.local_addr()?;
    tokio::spawn(async move {
        let Some((first, mut daemon)) = accept(&listener).await else { return };
        let Some((second, mut app)) = accept(&listener).await else { return };
        assert_eq!((first.as_str(), second.as_str()), (paths::DAEMON, paths::APP));
        let open = serde_json::to_string(&Control::Open { ch: CHANNEL }).unwrap_or_default();
        let online = serde_json::to_string(&Control::Online).unwrap_or_default();
        if daemon.send(Message::Text(open.into())).await.is_err() || app.send(Message::Text(online.into())).await.is_err() {
            return;
        }
        loop {
            tokio::select! {
                message = app.next() => match message {
                    Some(Ok(Message::Binary(bytes))) => {
                        let mut framed = CHANNEL.to_be_bytes().to_vec();
                        framed.extend_from_slice(&bytes);
                        if daemon.send(Message::Binary(framed.into())).await.is_err() { return; }
                    }
                    Some(Ok(Message::Close(_)) | Err(_)) | None => { let _ = daemon.close(None).await; return; }
                    Some(Ok(_)) => {}
                },
                message = daemon.next() => match message {
                    Some(Ok(Message::Binary(bytes))) => {
                        let Some(payload) = bytes.get(CHANNEL_BYTES..) else { continue };
                        if app.send(Message::Binary(payload.to_vec().into())).await.is_err() { return; }
                    }
                    Some(Ok(Message::Close(_)) | Err(_)) | None => { let _ = app.close(None).await; return; }
                    Some(Ok(_)) => {}
                },
            }
        }
    });
    Ok(format!("ws://{addr}"))
}

/// An SSH server stand-in on loopback: greets with [`BANNER`], then echoes.
async fn stand_in() -> Result<u16, std::io::Error> {
    let listener = TcpListener::bind((LOOPBACK, 0)).await?;
    let port = listener.local_addr()?.port();
    tokio::spawn(async move {
        let Ok((mut tcp, _)) = listener.accept().await else { return };
        if tcp.write_all(BANNER).await.is_err() {
            return;
        }
        let mut buffer = [0_u8; 256];
        while let Ok(read) = tcp.read(&mut buffer).await {
            if read == 0 || tcp.write_all(&buffer[..read]).await.is_err() {
                return;
            }
        }
    });
    Ok(port)
}

/// Waits until the relay tells the daemon the machine's channel opened.
async fn opened(socket: &mut Socket) -> Result<(), LinkError> {
    loop {
        match socket.next().await {
            Some(Ok(Message::Text(text))) if matches!(serde_json::from_str(&text), Ok(Control::Open { .. })) => return Ok(()),
            Some(Ok(_)) => {}
            _ => return Err(LinkError::Closed),
        }
    }
}

/// The next message from the app, without its channel.
async fn from_app(socket: &mut Socket) -> Result<Vec<u8>, LinkError> {
    loop {
        match socket.next().await {
            Some(Ok(Message::Binary(bytes))) => return Ok(bytes.get(CHANNEL_BYTES..).ok_or(LinkError::Closed)?.to_vec()),
            Some(Ok(_)) => {}
            _ => return Err(LinkError::Closed),
        }
    }
}

/// Sends `bytes` to the app.
async fn to_app(socket: &mut Socket, bytes: &[u8]) -> Result<(), LinkError> {
    let mut framed = CHANNEL.to_be_bytes().to_vec();
    framed.extend_from_slice(bytes);
    socket.send(Message::Binary(framed.into())).await.map_err(|_| LinkError::Closed)
}

/// The daemon's half of a linked machine's handshake, as the hub runs it.
async fn shake(socket: &mut Socket, identity: &Identity) -> Result<Session, LinkError> {
    let first = from_app(socket).await?;
    let (mode, message) = first.split_first().ok_or(LinkError::Handshake)?;
    assert_eq!(*mode, MODE_LINKED, "a linked machine says so in its first byte");
    let mut noise = Handshake::responder(identity, None)?;
    noise.read(message)?;
    to_app(socket, &noise.write(&[])?).await?;
    noise.read(&from_app(socket).await?)?;
    let mut session = noise.into_session()?;
    to_app(socket, &session.seal(WELCOME)?).await?;
    Ok(session)
}

/// The next frame the machine sends.
async fn next_frame(socket: &mut Socket, session: &mut Session) -> Result<Frame, LinkError> {
    Frame::decode(&session.open(&from_app(socket).await?)?).ok_or(LinkError::Handshake)
}

#[tokio::test]
async fn the_daemon_reaches_the_ssh_server_through_the_link() -> Result<(), LinkError> {
    let url = relay().await.map_err(|error| LinkError::Unreachable(error.to_string()))?;
    let port = stand_in().await.map_err(|error| LinkError::Unreachable(error.to_string()))?;
    let daemon = Identity::generate()?;
    let mut socket = dial(&url, paths::DAEMON, TOKEN).await?;
    let link = Link { url: url.clone(), token: TOKEN.to_owned(), identity: Identity::generate()?, daemon: daemon.public_hex(), port };
    let machine = tokio::spawn(async move { serve(&link).await });
    opened(&mut socket).await?;
    let mut session = shake(&mut socket, &daemon).await?;
    to_app(&mut socket, &session.seal(&Frame { stream: 1, kind: Kind::Open, data: Vec::new() }.encode())?).await?;
    let greeting = next_frame(&mut socket, &mut session).await?;
    assert_eq!((greeting.stream, greeting.kind, greeting.data.as_slice()), (1, Kind::Data, BANNER));
    to_app(&mut socket, &session.seal(&Frame { stream: 1, kind: Kind::Data, data: b"hello".to_vec() }.encode())?).await?;
    let echo = next_frame(&mut socket, &mut session).await?;
    assert_eq!((echo.stream, echo.data.as_slice()), (1, b"hello".as_slice()));
    machine.abort();
    Ok(())
}

#[tokio::test]
async fn a_link_refuses_a_daemon_whose_key_it_did_not_keep() -> Result<(), LinkError> {
    let url = relay().await.map_err(|error| LinkError::Unreachable(error.to_string()))?;
    let (daemon, impostor) = (Identity::generate()?, Identity::generate()?);
    let link = Link { url: url.clone(), token: TOKEN.to_owned(), identity: Identity::generate()?, daemon: daemon.public_hex(), port: DEFAULT_PORT };
    let mut socket = dial(&url, paths::DAEMON, TOKEN).await?;
    let machine = tokio::spawn(async move { serve(&link).await });
    opened(&mut socket).await?;
    let _ = shake(&mut socket, &impostor).await;
    let outcome = tokio::time::timeout(Duration::from_secs(10), machine).await.map_err(|_| LinkError::Timeout)?.map_err(|_| LinkError::Closed)?;
    assert!(matches!(outcome, Err(LinkError::NotYourDaemon)), "a daemon with another key must be refused, not served");
    Ok(())
}
