//! The WebSocket to the gateway: TLS checked against the Mozilla roots, since the gateway answers with Cloudflare's
//! public certificate, and the role's bearer token. Plain `ws://` is taken only to this machine, for `wrangler dev`.

use std::sync::Arc;

use rustls::pki_types::ServerName;
use rustls::{ClientConfig, RootCertStore};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;

use crate::LinkError;

/// The secure scheme, and its port when the address names none.
const SECURE: &str = "wss://";
const SECURE_PORT: u16 = 443;
/// The plain scheme, for the gateway running on this machine.
const PLAIN: &str = "ws://";
const PLAIN_PORT: u16 = 80;
/// The largest message taken from the gateway: a Noise message and its channel, or a report.
const MAX_MESSAGE: usize = 2 << 20;

/// Anything a WebSocket can run over: TLS to the gateway, or plain TCP to this machine.
pub trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

/// An open socket to the gateway.
pub type Socket = WebSocketStream<Box<dyn Io>>;

/// Opens the gateway's `path` at `url` with bearer `token`.
///
/// # Errors
/// When the address is not a gateway address, the gateway cannot be reached or its certificate is not vouched for,
/// or it refuses the token.
pub async fn dial(url: &str, path: &str, token: &str) -> Result<Socket, LinkError> {
    let url = url.trim().trim_end_matches('/');
    let (secure, rest) = if let Some(rest) = url.strip_prefix(SECURE) {
        (true, rest)
    } else if let Some(rest) = url.strip_prefix(PLAIN) {
        (false, rest)
    } else {
        return Err(LinkError::BadUrl(url.to_owned()));
    };
    let authority = rest.split('/').next().unwrap_or_default();
    let (host, port) = split_host(authority, if secure { SECURE_PORT } else { PLAIN_PORT }).ok_or_else(|| LinkError::BadUrl(url.to_owned()))?;
    if !secure && !is_loopback(&host) {
        return Err(LinkError::PlainRemote(url.to_owned()));
    }
    let tcp = TcpStream::connect((host.as_str(), port)).await.map_err(|error| LinkError::Unreachable(format!("{host}:{port}: {error}")))?;
    let _ = tcp.set_nodelay(true);
    let io: Box<dyn Io> = if secure {
        let name = ServerName::try_from(host.clone()).map_err(|_| LinkError::BadUrl(url.to_owned()))?;
        Box::new(TlsConnector::from(public_tls()?).connect(name, tcp).await.map_err(|error| LinkError::Unreachable(format!("{host}: {error}")))?)
    } else {
        Box::new(tcp)
    };
    let mut request = format!("{url}{path}").into_client_request().map_err(|_| LinkError::BadUrl(url.to_owned()))?;
    let bearer = HeaderValue::from_str(&format!("Bearer {}", token.trim())).map_err(|_| LinkError::BadToken)?;
    request.headers_mut().insert("authorization", bearer);
    let config = WebSocketConfig::default().max_message_size(Some(MAX_MESSAGE)).max_frame_size(Some(MAX_MESSAGE));
    let (socket, _) = tokio_tungstenite::client_async_with_config(request, io, Some(config)).await.map_err(|error| refused(&error))?;
    Ok(socket)
}

/// TLS that accepts a certificate a public authority vouches for, on the workspace's ring provider.
fn public_tls() -> Result<Arc<ClientConfig>, LinkError> {
    let roots = RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    let config = ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|error| LinkError::Unreachable(error.to_string()))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(config))
}

/// The gateway's refusal in words: a wrong token says so.
fn refused(error: &tokio_tungstenite::tungstenite::Error) -> LinkError {
    use tokio_tungstenite::tungstenite::Error;
    match error {
        Error::Http(response) if response.status().as_u16() == 401 => LinkError::Refused,
        Error::Http(response) => LinkError::Unreachable(format!("the gateway answered {}", response.status())),
        other => LinkError::Unreachable(other.to_string()),
    }
}

/// `authority`'s host and port, `fallback` when it names none; an IPv6 address keeps no brackets.
fn split_host(authority: &str, fallback: u16) -> Option<(String, u16)> {
    if authority.is_empty() {
        return None;
    }
    if let Some(rest) = authority.strip_prefix('[') {
        let (host, after) = rest.split_once(']')?;
        let port = after.strip_prefix(':').map_or(Some(fallback), |port| port.parse().ok())?;
        return Some((host.to_owned(), port));
    }
    match authority.rsplit_once(':') {
        Some((host, port)) => Some((host.to_owned(), port.parse().ok()?)),
        None => Some((authority.to_owned(), fallback)),
    }
}

fn is_loopback(host: &str) -> bool {
    host == "localhost" || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

#[cfg(test)]
mod tests {
    use super::split_host;

    #[test]
    fn hosts_and_ports_read() {
        assert_eq!(split_host("gw.workers.dev", 443), Some(("gw.workers.dev".to_owned(), 443)));
        assert_eq!(split_host("127.0.0.1:8787", 80), Some(("127.0.0.1".to_owned(), 8787)));
        assert_eq!(split_host("[::1]:8787", 80), Some(("::1".to_owned(), 8787)));
        assert_eq!(split_host("", 80), None);
    }
}
