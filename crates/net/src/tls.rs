//! The TLS step of ureq's connector chain, with Hestia's own verifier in place of ureq's. ureq offers public roots or
//! no checks at all; a pinned device needs neither, so this step builds the rustls connection itself.

use std::fmt;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;

use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, StreamOwned};
use ureq::unversioned::transport::{Buffers, ConnectionDetails, Connector, Either, LazyBuffers, NextTimeout, Transport, TransportAdapter};

use crate::NetError;
use crate::pin::{Pin, PinnedVerifier, Trust};

/// How long connecting, and each step of a handshake, may take when only the certificate is asked for.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(6);
/// The port an `https://` address means when it names none.
const HTTPS_PORT: u16 = 443;

/// The SHA-256 of the certificate the device at `url` shows, from a handshake alone: no request follows it, so nothing
/// secret can be sent before the owner has read the fingerprint.
///
/// # Errors
/// When the address is not `https://`, or nothing there finishes a TLS handshake.
pub fn shown(url: &str) -> Result<String, NetError> {
    let url = url.trim();
    let uri: ureq::http::Uri = url.parse().map_err(|_| NetError::BadUrl(format!("{url} is not a URL. Write it like https://pve.lan:8006")))?;
    if uri.scheme_str() != Some("https") {
        return Err(NetError::BadUrl(format!("{url} must start with https://")));
    }
    let host = uri.host().unwrap_or_default().trim_start_matches('[').trim_end_matches(']').to_owned();
    let name = ServerName::try_from(host.clone()).map_err(|_| NetError::BadUrl(format!("{url} has no usable host name")))?;
    let unreachable = |error: std::io::Error| NetError::Unreachable(error.to_string());
    let mut last = NetError::Unreachable(format!("{host} has no address"));
    for address in (host.as_str(), uri.port_u16().unwrap_or(HTTPS_PORT)).to_socket_addrs().map_err(unreachable)? {
        let mut tcp = match TcpStream::connect_timeout(&address, HANDSHAKE_TIMEOUT) {
            Ok(tcp) => tcp,
            Err(error) => {
                last = unreachable(error);
                continue;
            }
        };
        tcp.set_read_timeout(Some(HANDSHAKE_TIMEOUT)).map_err(unreachable)?;
        tcp.set_write_timeout(Some(HANDSHAKE_TIMEOUT)).map_err(unreachable)?;
        let trust = Trust::new(Pin::Learn);
        let tls = PinnedTls::new(Arc::clone(&trust)).map_err(|error| NetError::BadUrl(error.to_string()))?;
        let mut conn = ClientConnection::new(tls.config, name.clone()).map_err(|error| NetError::Unreachable(error.to_string()))?;
        while conn.is_handshaking() {
            conn.complete_io(&mut tcp).map_err(unreachable)?;
        }
        conn.send_close_notify();
        let _ = conn.complete_io(&mut tcp);
        return trust.seen().ok_or_else(|| NetError::Unreachable(format!("{host} showed no certificate")));
    }
    Err(last)
}

/// Wraps the TCP transport in TLS that accepts only the pinned certificate.
pub(crate) struct PinnedTls {
    config: Arc<ClientConfig>,
}

impl fmt::Debug for PinnedTls {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PinnedTls")
    }
}

impl PinnedTls {
    /// The step for one connection's trust.
    ///
    /// # Errors
    /// When rustls has no protocol version both it and its crypto provider support, which never happens with ring.
    pub(crate) fn new(trust: Arc<Trust>) -> Result<Self, rustls::Error> {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let verifier = Arc::new(PinnedVerifier::new(trust, &provider));
        let config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()?
            .dangerous()
            .with_custom_certificate_verifier(verifier)
            .with_no_client_auth();
        Ok(Self { config: Arc::new(config) })
    }
}

impl<In: Transport> Connector<In> for PinnedTls {
    type Out = Either<In, PinnedTransport>;

    fn connect(&self, details: &ConnectionDetails, chained: Option<In>) -> Result<Option<Self::Out>, ureq::Error> {
        let Some(transport) = chained else { return Ok(None) };
        if !details.needs_tls() || transport.is_tls() {
            return Ok(Some(Either::A(transport)));
        }
        let host = details.uri.host().unwrap_or_default().trim_start_matches('[').trim_end_matches(']');
        let name = ServerName::try_from(host.to_owned()).map_err(|_| ureq::Error::Tls("the device's address is not a valid host name"))?;
        let mut conn = ClientConnection::new(Arc::clone(&self.config), name).map_err(ureq::Error::Rustls)?;
        let mut sock = TransportAdapter::new(transport.boxed(), Arc::clone(&details.current_time));
        sock.set_timeout(details.timeout);
        conn.complete_io(&mut sock)?;
        let buffers = LazyBuffers::new(details.config.input_buffer_size(), details.config.output_buffer_size());
        Ok(Some(Either::B(PinnedTransport { buffers, stream: StreamOwned { conn, sock } })))
    }
}

/// A TLS connection to a pinned device.
pub struct PinnedTransport {
    buffers: LazyBuffers,
    stream: StreamOwned<ClientConnection, TransportAdapter>,
}

impl fmt::Debug for PinnedTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PinnedTransport")
    }
}

impl Transport for PinnedTransport {
    fn buffers(&mut self) -> &mut dyn Buffers {
        &mut self.buffers
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), ureq::Error> {
        self.stream.get_mut().set_timeout(timeout);
        let output = self.buffers.output().get(..amount).ok_or(ureq::Error::Tls("output past its buffer"))?;
        self.stream.write_all(output)?;
        Ok(())
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, ureq::Error> {
        self.stream.get_mut().set_timeout(timeout);
        let input = self.buffers.input_append_buf();
        let amount = self.stream.read(input)?;
        self.buffers.input_appended(amount);
        Ok(amount > 0)
    }

    fn is_open(&mut self) -> bool {
        self.stream.get_mut().get_mut().is_open()
    }

    fn is_tls(&self) -> bool {
        true
    }
}
