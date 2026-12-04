//! The reporter port's TLS: a self-signed certificate made once and kept sealed in `secrets.json`, so its fingerprint
//! never changes and every reporter can pin it, and a listener that finishes each handshake on its own task, so a
//! slow or silent client never holds up the others.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use rustls::ServerConfig;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::server::TlsStream;

use crate::error::DaemonError;
use crate::seal::{from_hex, to_hex};
use crate::secrets::Secrets;

/// Where the certificate and its key are kept in `secrets.json`, in hex.
const CERT_ID: &str = "tls:reporter-cert";
const KEY_ID: &str = "tls:reporter-key";
/// The name in the certificate. Reporters pin it by fingerprint, so the name is never checked.
const NAME: &str = "hestia";
/// How long a client has to finish its handshake.
const HANDSHAKE: Duration = Duration::from_secs(10);
/// Finished handshakes waiting for the server to take them.
const QUEUE: usize = 64;
/// How long to wait after a failed accept, such as when the process is out of file handles.
const RETRY: Duration = Duration::from_millis(100);

/// The certificate and key, made on first use.
///
/// # Errors
/// When one cannot be made or kept.
pub fn identity(secrets: &Secrets) -> Result<(CertificateDer<'static>, PrivateKeyDer<'static>), DaemonError> {
    let kept = secrets.get(CERT_ID).and_then(|cert| from_hex(&cert)).zip(secrets.get(KEY_ID).and_then(|key| from_hex(&key)));
    let (cert, key) = if let Some(both) = kept {
        both
    } else {
        let made = rcgen::generate_simple_self_signed(vec![NAME.to_owned()])
            .map_err(|error| DaemonError::Invalid(format!("could not make the reporter port's certificate: {error}")))?;
        let (cert, key) = (made.cert.der().to_vec(), made.signing_key.serialize_der());
        secrets.put(KEY_ID, &to_hex(&key))?;
        secrets.put(CERT_ID, &to_hex(&cert))?;
        (cert, key)
    };
    Ok((CertificateDer::from(cert), PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key))))
}

/// A listener that answers only TLS, for `axum::serve`.
pub struct Listener {
    finished: mpsc::Receiver<(TlsStream<TcpStream>, SocketAddr)>,
    local: SocketAddr,
}

impl Listener {
    /// Starts taking connections on `tcp` with `cert` and `key`.
    ///
    /// # Errors
    /// When rustls refuses the certificate or key.
    pub fn new(tcp: TcpListener, cert: CertificateDer<'static>, key: PrivateKeyDer<'static>) -> Result<Self, DaemonError> {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .and_then(|builder| builder.with_no_client_auth().with_single_cert(vec![cert], key))
            .map_err(|error| DaemonError::Invalid(format!("the reporter port's certificate is unusable: {error}")))?;
        let acceptor = TlsAcceptor::from(Arc::new(config));
        let local = tcp.local_addr().map_err(|source| DaemonError::Listen { addr: SocketAddr::from(([0, 0, 0, 0], 0)), source })?;
        let (send, finished) = mpsc::channel(QUEUE);
        tokio::spawn(async move {
            loop {
                let Ok((stream, peer)) = tcp.accept().await else {
                    tokio::time::sleep(RETRY).await;
                    continue;
                };
                let (acceptor, send) = (acceptor.clone(), send.clone());
                tokio::spawn(async move {
                    if let Ok(Ok(tls)) = tokio::time::timeout(HANDSHAKE, acceptor.accept(stream)).await {
                        let _ = send.send((tls, peer)).await;
                    }
                });
            }
        });
        Ok(Self { finished, local })
    }
}

impl axum::serve::Listener for Listener {
    type Io = TlsStream<TcpStream>;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            if let Some(next) = self.finished.recv().await {
                return next;
            }
            // The accepting task never ends while the listener lives; this only waits out a closed channel.
            tokio::time::sleep(RETRY).await;
        }
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        Ok(self.local)
    }
}
