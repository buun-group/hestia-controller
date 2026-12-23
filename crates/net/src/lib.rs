//! The HTTPS client every adapter shares. A device's certificate is pinned by its SHA-256 and checked inside the TLS
//! handshake, so a key never goes to a machine pretending to be the device. Plain HTTP is refused except to this
//! machine. Calls block: adapters run them on tokio's blocking pool.

pub mod installer;
mod pin;
mod tls;

use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use thiserror::Error;
use ureq::Agent;
use ureq::http::Uri;
use ureq::unversioned::resolver::DefaultResolver;
use ureq::unversioned::transport::{Connector, TcpConnector};

pub use pin::{Pin, Trust, fingerprint, normalise};
pub use tls::shown;

/// How long one request may take, from connecting to the last byte.
const TIMEOUT: Duration = Duration::from_secs(8);
/// The largest answer read from a device.
const MAX_BODY: u64 = 16 * 1024 * 1024;
/// How much of an error answer is kept for the message.
const ERROR_SNIPPET: usize = 200;
/// HTTP statuses that mean the credentials were refused.
const REFUSED: [u16; 2] = [401, 403];
/// The first status that is an error.
const FIRST_ERROR: u16 = 400;
/// The content type of a JSON body.
const JSON: &str = "application/json";

/// What can go wrong talking to a device.
#[derive(Debug, Error)]
pub enum NetError {
    /// The address cannot be used.
    #[error("{0}")]
    BadUrl(String),
    /// The device showed a certificate other than the trusted one.
    #[error("the device's certificate changed. Trusted {expected}, shown {seen}. If you renewed it, trust the new one in Connections")]
    CertificateChanged {
        /// The pinned fingerprint.
        expected: String,
        /// The one the device showed.
        seen: String,
    },
    /// The device did not answer.
    #[error("{0}")]
    Unreachable(String),
    /// The device refused the credentials.
    #[error("the device refused the credentials (HTTP {0})")]
    Unauthorized(u16),
    /// The device answered with an error.
    #[error("the device answered HTTP {code}: {body}")]
    Status {
        /// The status.
        code: u16,
        /// The start of its answer.
        body: String,
    },
    /// The device's answer was not JSON.
    #[error("the device's answer was not JSON: {0}")]
    Unreadable(String),
}

/// A client for one device.
#[derive(Clone)]
pub struct Client {
    agent: Agent,
    base: String,
    trust: Arc<Trust>,
    headers: Vec<(String, String)>,
}

impl Client {
    /// A client for the device at `url` (scheme, host and port; a path is kept as a prefix), accepting what `trust`
    /// pins. The caller keeps a clone of `trust` to read the fingerprint the device showed.
    ///
    /// # Errors
    /// When the address is not a URL, or is plain HTTP to another machine.
    pub fn new(url: &str, trust: Arc<Trust>) -> Result<Self, NetError> {
        let base = url.trim().trim_end_matches('/').to_owned();
        let uri: Uri = base.parse().map_err(|_| NetError::BadUrl(format!("{base} is not a URL. Write it like https://pve.lan:8006")))?;
        let host = uri.host().ok_or_else(|| NetError::BadUrl(format!("{base} has no host")))?.to_owned();
        match uri.scheme_str() {
            Some("https") => {}
            Some("http") if is_loopback(&host) => {}
            Some("http") => return Err(NetError::BadUrl(format!("{base} is plain HTTP, which would send the key unencrypted. Use https://"))),
            _ => return Err(NetError::BadUrl(format!("{base} must start with https://"))),
        }
        let config = Agent::config_builder().timeout_global(Some(TIMEOUT)).http_status_as_error(false).build();
        let agent = if *trust.pin() == Pin::Public {
            // ureq's own TLS, which checks the certificate against the Mozilla roots and the host name.
            Agent::new_with_config(config)
        } else {
            let tls = tls::PinnedTls::new(Arc::clone(&trust)).map_err(|error| NetError::BadUrl(error.to_string()))?;
            Agent::with_parts(config, ().chain(TcpConnector::default()).chain(tls), DefaultResolver::default())
        };
        Ok(Self { agent, base, trust, headers: Vec::new() })
    }

    /// Sends `value` in header `name` on every request.
    #[must_use]
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    /// What this client trusts and what the device last showed.
    #[must_use]
    pub fn trust(&self) -> &Arc<Trust> {
        &self.trust
    }

    /// GETs `path` and reads the answer as JSON.
    ///
    /// # Errors
    /// See [`NetError`].
    pub fn get(&self, path: &str) -> Result<Value, NetError> {
        let mut request = self.agent.get(format!("{}{path}", self.base));
        for (name, value) in &self.headers {
            request = request.header(name, value);
        }
        self.read(request.call())
    }

    /// POSTs `form` to `path` and reads the answer as JSON.
    ///
    /// # Errors
    /// See [`NetError`].
    pub fn post(&self, path: &str, form: &[(&str, &str)]) -> Result<Value, NetError> {
        let mut request = self.agent.post(format!("{}{path}", self.base));
        for (name, value) in &self.headers {
            request = request.header(name, value);
        }
        let sent = if form.is_empty() { request.send_empty() } else { request.send_form(form.iter().copied()) };
        self.read(sent)
    }

    /// POSTs `body` as JSON to `path`, such as a UniFi action, and reads the answer as JSON.
    ///
    /// # Errors
    /// See [`NetError`].
    pub fn post_json(&self, path: &str, body: &Value) -> Result<Value, NetError> {
        let mut request = self.agent.post(format!("{}{path}", self.base)).header("Content-Type", JSON);
        for (name, value) in &self.headers {
            request = request.header(name, value);
        }
        self.read(request.send(body.to_string()))
    }

    /// Sends `body` of `content_type` to `path` as a PATCH, such as a Kubernetes merge patch, and reads the answer as JSON.
    ///
    /// # Errors
    /// See [`NetError`].
    pub fn patch(&self, path: &str, content_type: &str, body: &str) -> Result<Value, NetError> {
        let mut request = self.agent.patch(format!("{}{path}", self.base)).header("Content-Type", content_type);
        for (name, value) in &self.headers {
            request = request.header(name, value);
        }
        self.read(request.send(body))
    }

    /// Sends a DELETE to `path`; an empty answer reads as JSON null.
    ///
    /// # Errors
    /// See [`NetError`].
    pub fn delete(&self, path: &str) -> Result<Value, NetError> {
        let mut request = self.agent.delete(format!("{}{path}", self.base));
        for (name, value) in &self.headers {
            request = request.header(name, value);
        }
        self.read(request.call())
    }

    /// GETs `path` and answers its bytes, following redirects, for a file larger or slower than a JSON answer: at most
    /// `max` bytes within `timeout`.
    ///
    /// # Errors
    /// See [`NetError`]; a body over `max` is [`NetError::Unreachable`].
    pub fn download(&self, path: &str, max: u64, timeout: Duration) -> Result<Vec<u8>, NetError> {
        let mut request = self.agent.get(format!("{}{path}", self.base)).config().timeout_global(Some(timeout)).build();
        for (name, value) in &self.headers {
            request = request.header(name, value);
        }
        let mut response = request.call().map_err(|error| self.failed(&error))?;
        let code = response.status().as_u16();
        if REFUSED.contains(&code) {
            return Err(NetError::Unauthorized(code));
        }
        if code >= FIRST_ERROR {
            return Err(NetError::Status { code, body: String::new() });
        }
        response.body_mut().with_config().limit(max).read_to_vec().map_err(|error| self.failed(&error))
    }

    fn read(&self, sent: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<Value, NetError> {
        let mut response = sent.map_err(|error| self.failed(&error))?;
        let code = response.status().as_u16();
        let text = response.body_mut().with_config().limit(MAX_BODY).read_to_string().map_err(|error| self.failed(&error))?;
        if REFUSED.contains(&code) {
            return Err(NetError::Unauthorized(code));
        }
        if code >= FIRST_ERROR {
            return Err(NetError::Status { code, body: text.chars().take(ERROR_SNIPPET).collect() });
        }
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(&text).map_err(|error| NetError::Unreadable(error.to_string()))
    }

    fn failed(&self, error: &ureq::Error) -> NetError {
        if self.trust.changed()
            && let (Pin::Exactly(expected), Some(seen)) = (self.trust.pin(), self.trust.seen())
        {
            return NetError::CertificateChanged { expected: expected.clone(), seen };
        }
        NetError::Unreachable(format!("cannot reach {}: {error}", self.base))
    }
}

fn is_loopback(host: &str) -> bool {
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    bare == "localhost" || bare.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_http_to_another_machine_is_refused() {
        assert!(matches!(Client::new("http://pve.lan:8006", Trust::new(Pin::Learn)), Err(NetError::BadUrl(_))));
        assert!(Client::new("http://127.0.0.1:8006", Trust::new(Pin::Learn)).is_ok());
        assert!(Client::new("https://pve.lan:8006/", Trust::new(Pin::Learn)).is_ok());
    }

    #[test]
    fn a_non_url_is_refused() {
        assert!(matches!(Client::new("pve lan", Trust::new(Pin::Learn)), Err(NetError::BadUrl(_))));
        assert!(matches!(Client::new("ftp://pve.lan", Trust::new(Pin::Learn)), Err(NetError::BadUrl(_))));
    }
}
