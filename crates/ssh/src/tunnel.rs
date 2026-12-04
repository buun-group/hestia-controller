//! A tunnel through an SSH login: a port on this machine's loopback that carries each connection to an address as the
//! far machine sees it, such as `127.0.0.1:6443` on a Windows machine, which Windows hands on to a k3s inside WSL.
//! The login is made on the first connection and kept; when it drops, the next connection logs in again. Dropping the
//! [`Tunnel`] closes the port.

use std::sync::Arc;

use russh::client;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;
use tokio::task::JoinHandle;

use crate::{Checker, SshError, Target, login};

/// The loopback address the tunnel listens on, so nothing beyond this machine can use it.
const LOOPBACK: &str = "127.0.0.1";

/// An open tunnel. The port closes when it is dropped.
pub struct Tunnel {
    /// The port on this machine's loopback that leads through.
    pub port: u16,
    task: JoinHandle<()>,
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// The kept login, shared by every connection through one tunnel.
type Session = Arc<Mutex<Option<client::Handle<Checker>>>>;

/// Opens a tunnel through `target` to `host:port` as the far machine sees it. Must be called inside a Tokio runtime.
///
/// # Errors
/// When no loopback port can be had, or when called outside a runtime.
pub fn forward(target: Target, host: String, port: u16) -> std::io::Result<Tunnel> {
    let runtime = tokio::runtime::Handle::try_current().map_err(std::io::Error::other)?;
    let listener = std::net::TcpListener::bind((LOOPBACK, 0))?;
    listener.set_nonblocking(true)?;
    let local = listener.local_addr()?.port();
    let target = Arc::new(target);
    let session: Session = Arc::default();
    let task = runtime.spawn(async move {
        let Ok(listener) = TcpListener::from_std(listener) else { return };
        while let Ok((stream, _)) = listener.accept().await {
            let (target, session, host) = (Arc::clone(&target), Arc::clone(&session), host.clone());
            tokio::spawn(async move {
                let _ = carry(stream, &target, &session, &host, port, local).await;
            });
        }
    });
    Ok(Tunnel { port: local, task })
}

/// Carries one connection through, logging in again when the kept login has dropped.
async fn carry(mut stream: TcpStream, target: &Target, session: &Session, host: &str, port: u16, local: u16) -> Result<(), SshError> {
    let channel = {
        let mut kept = session.lock().await;
        let reused = match kept.as_ref() {
            Some(handle) => handle.channel_open_direct_tcpip(host, u32::from(port), LOOPBACK, u32::from(local)).await.ok(),
            None => None,
        };
        if let Some(channel) = reused {
            channel
        } else {
            let handle = login(target).await?.handle;
            let channel = handle
                .channel_open_direct_tcpip(host, u32::from(port), LOOPBACK, u32::from(local))
                .await
                .map_err(|error| SshError::Session(format!("the machine would not open a tunnel to {host}:{port}: {error}")))?;
            *kept = Some(handle);
            channel
        }
    };
    let mut far = channel.into_stream();
    tokio::io::copy_bidirectional(&mut stream, &mut far).await.map_err(|error| SshError::Session(error.to_string()))?;
    Ok(())
}
