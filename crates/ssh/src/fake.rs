//! A pretend SSH server, for tests and for trying the terminal without a machine: it logs in `hestia` with the
//! password `secret` or with the one public key it was given, opens a shell that says what it was asked, and ends when
//! sent `exit`. Never for real use: it accepts anyone who knows those.

use std::net::SocketAddr;
use std::sync::Arc;

use russh::keys::ssh_key::private::Ed25519Keypair;
use russh::keys::{HashAlg, PrivateKey, PublicKey};
use russh::server::{self, Auth, Msg, Server as _, Session, VerifiedPublicKey};
use russh::{Channel, ChannelId, Pty};
use tokio::net::TcpListener;

/// The user the fake server lets in.
pub const USER: &str = "hestia";
/// The password it accepts.
pub const PASSWORD: &str = "secret";
/// What the shell prints when it starts.
pub const GREETING: &str = "fake-shell$ ";

/// A running fake server.
pub struct Fake {
    /// Where it listens.
    pub address: SocketAddr,
    /// Its host key's fingerprint, as `SHA256:...`.
    pub fingerprint: String,
}

#[derive(Clone)]
struct Handler {
    allowed: Option<PublicKey>,
    line: Vec<u8>,
    tunnels: std::collections::HashSet<ChannelId>,
}

impl server::Server for Handler {
    type Handler = Self;

    fn new_client(&mut self, _: Option<SocketAddr>) -> Self {
        self.clone()
    }
}

// russh's trait methods are async; these answer at once.
#[allow(clippy::unused_async_trait_impl)]
impl server::Handler for Handler {
    type Error = russh::Error;

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        Ok(if user == USER && password == PASSWORD { Auth::Accept } else { Auth::reject() })
    }

    async fn auth_publickey(&mut self, user: &str, key: VerifiedPublicKey<'_>) -> Result<Auth, Self::Error> {
        let known = self.allowed.as_ref().is_some_and(|allowed| allowed.key_data() == key.public_key.key_data());
        Ok(if user == USER && known { Auth::Accept } else { Auth::reject() })
    }

    async fn channel_open_session(&mut self, _: Channel<Msg>, reply: server::ChannelOpenHandle, _: &mut Session) -> Result<(), Self::Error> {
        reply.accept().await;
        Ok(())
    }

    /// A tunnel: connects to the address asked for, as a real server would, and carries the bytes both ways.
    async fn channel_open_direct_tcpip(
        &mut self,
        channel: Channel<Msg>,
        host: &str,
        port: u32,
        _: &str,
        _: u32,
        reply: server::ChannelOpenHandle,
        _: &mut Session,
    ) -> Result<(), Self::Error> {
        let address = format!("{host}:{port}");
        self.tunnels.insert(channel.id());
        reply.accept().await;
        tokio::spawn(async move {
            if let Ok(mut far) = tokio::net::TcpStream::connect(address).await {
                let mut near = channel.into_stream();
                let _ = tokio::io::copy_bidirectional(&mut near, &mut far).await;
            }
        });
        Ok(())
    }

    async fn pty_request(
        &mut self,
        channel: ChannelId,
        term: &str,
        cols: u32,
        rows: u32,
        _: u32,
        _: u32,
        _: &[(Pty, u32)],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        session.data(channel, format!("pty {term} {cols}x{rows}\r\n").into_bytes())
    }

    async fn exec_request(&mut self, channel: ChannelId, command: &[u8], session: &mut Session) -> Result<(), Self::Error> {
        session.data(channel, format!("ran {}\n", String::from_utf8_lossy(command)).into_bytes())?;
        session.exit_status_request(channel, 0)?;
        session.eof(channel)?;
        session.close(channel)
    }

    async fn shell_request(&mut self, channel: ChannelId, session: &mut Session) -> Result<(), Self::Error> {
        session.data(channel, GREETING.as_bytes().to_vec())
    }

    async fn window_change_request(&mut self, channel: ChannelId, cols: u32, rows: u32, _: u32, _: u32, session: &mut Session) -> Result<(), Self::Error> {
        session.data(channel, format!("\r\nsize {cols}x{rows}\r\n{GREETING}").into_bytes())
    }

    async fn data(&mut self, channel: ChannelId, data: &[u8], session: &mut Session) -> Result<(), Self::Error> {
        // A tunnel's bytes go to its own stream, not to the shell.
        if self.tunnels.contains(&channel) {
            return Ok(());
        }
        session.data(channel, data.to_vec())?;
        for &byte in data {
            if byte != b'\r' {
                self.line.push(byte);
                continue;
            }
            let line = String::from_utf8_lossy(&self.line).trim().to_owned();
            self.line.clear();
            if line == "exit" {
                session.exit_status_request(channel, 0)?;
                return session.close(channel);
            }
            session.data(channel, format!("\r\nyou typed {line}\r\n{GREETING}").into_bytes())?;
        }
        Ok(())
    }
}

/// Starts a fake server on a free loopback port, letting in [`USER`] with [`PASSWORD`] or with `allowed`'s private key.
///
/// # Errors
/// When no port is free.
pub async fn start(allowed: Option<PublicKey>) -> std::io::Result<Fake> {
    let host = PrivateKey::from(Ed25519Keypair::from_seed(&[7; 32]));
    let fingerprint = host.public_key().fingerprint(HashAlg::Sha256).to_string();
    let config = Arc::new(server::Config { keys: vec![host], auth_rejection_time: std::time::Duration::ZERO, ..server::Config::default() });
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let address = listener.local_addr()?;
    let mut handler = Handler { allowed, line: Vec::new(), tunnels: std::collections::HashSet::new() };
    tokio::spawn(async move {
        let _ = handler.run_on_socket(config, &listener).await;
    });
    Ok(Fake { address, fingerprint })
}
