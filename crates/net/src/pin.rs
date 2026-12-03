//! Certificate pinning. Home lab devices sign their own certificates, so no public authority can vouch for them.
//! Instead the owner trusts one certificate, by its SHA-256 fingerprint, the first time a device is added; from then
//! on a connection succeeds only when the device shows that same certificate and proves it holds its key.

use std::fmt::Write as _;
use std::sync::{Arc, Mutex, PoisonError};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, WebPkiSupportedAlgorithms, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, SignatureScheme};

/// Bytes in a SHA-256 fingerprint.
const FINGERPRINT_BYTES: usize = 32;

/// A certificate's SHA-256, as colon-separated uppercase hex (`AB:CD:...`), the way Proxmox, browsers and
/// `openssl x509 -fingerprint -sha256` show it, so the owner can compare it by eye.
#[must_use]
pub fn fingerprint(der: &[u8]) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, der);
    digest.as_ref().iter().enumerate().fold(String::with_capacity(FINGERPRINT_BYTES * 3), |mut text, (index, byte)| {
        if index > 0 {
            text.push(':');
        }
        let _ = write!(text, "{byte:02X}");
        text
    })
}

/// Reads a fingerprint in any common spelling (colons or not, any case) into the canonical form, or none when it is
/// not 32 bytes of hex.
#[must_use]
pub fn normalise(text: &str) -> Option<String> {
    let hex: String = text.chars().filter(|c| !matches!(c, ':' | ' ' | '-')).collect::<String>().to_ascii_uppercase();
    if hex.len() != FINGERPRINT_BYTES * 2 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let pairs: Vec<&str> = (0..FINGERPRINT_BYTES).filter_map(|index| hex.get(index * 2..index * 2 + 2)).collect();
    Some(pairs.join(":"))
}

/// Which certificate a connection accepts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pin {
    /// Exactly the certificate with this fingerprint.
    Exactly(String),
    /// Whatever the device shows, recorded so the owner can decide whether to trust it. Used only to test a new
    /// connection, never for one that is saved.
    Learn,
    /// A certificate a public authority vouches for, checked against the Mozilla roots: for a cloud API such as
    /// `api.github.com`, whose certificate rotates without notice. Never for a device on the network.
    Public,
}

/// What a connection expects and what the device last showed. Shared between the verifier and the adapter, so after a
/// failure the adapter can tell a changed certificate from an unreachable device.
#[derive(Debug)]
pub struct Trust {
    pin: Pin,
    seen: Mutex<Option<String>>,
}

impl Trust {
    /// Trust for a connection with `pin`.
    #[must_use]
    pub fn new(pin: Pin) -> Arc<Self> {
        Arc::new(Self { pin, seen: Mutex::new(None) })
    }

    /// The fingerprint the device showed on the latest handshake.
    #[must_use]
    pub fn seen(&self) -> Option<String> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Records the fingerprint a device showed by another road than TLS, such as an SSH host key in hex.
    pub fn saw(&self, fingerprint: String) {
        *self.seen.lock().unwrap_or_else(PoisonError::into_inner) = Some(fingerprint);
    }

    /// True when the device showed a certificate other than the pinned one.
    #[must_use]
    pub fn changed(&self) -> bool {
        match (&self.pin, self.seen()) {
            (Pin::Exactly(expected), Some(seen)) => *expected != seen,
            _ => false,
        }
    }

    /// The pin.
    #[must_use]
    pub fn pin(&self) -> &Pin {
        &self.pin
    }
}

/// The rustls verifier: the certificate must match the pin, and every handshake signature must verify against it.
#[derive(Debug)]
pub(crate) struct PinnedVerifier {
    trust: Arc<Trust>,
    algorithms: WebPkiSupportedAlgorithms,
}

impl PinnedVerifier {
    pub(crate) fn new(trust: Arc<Trust>, provider: &CryptoProvider) -> Self {
        Self { trust, algorithms: provider.signature_verification_algorithms }
    }
}

impl ServerCertVerifier for PinnedVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let seen = fingerprint(end_entity.as_ref());
        *self.trust.seen.lock().unwrap_or_else(PoisonError::into_inner) = Some(seen.clone());
        match &self.trust.pin {
            Pin::Learn | Pin::Public => Ok(ServerCertVerified::assertion()),
            Pin::Exactly(expected) if *expected == seen => Ok(ServerCertVerified::assertion()),
            Pin::Exactly(_) => Err(rustls::Error::General("the device's certificate is not the one you trusted".to_owned())),
        }
    }

    fn verify_tls12_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fingerprint_is_colon_separated_uppercase_hex() {
        let text = fingerprint(b"hestia");
        assert_eq!(text.len(), FINGERPRINT_BYTES * 3 - 1);
        assert_eq!(normalise(&text), Some(text.clone()));
        assert_eq!(normalise(&text.replace(':', "").to_lowercase()), Some(text));
    }

    #[test]
    fn a_short_or_non_hex_fingerprint_is_refused() {
        assert_eq!(normalise("AB:CD"), None);
        assert_eq!(normalise(&"ZZ".repeat(FINGERPRINT_BYTES)), None);
    }

    #[test]
    fn a_changed_certificate_is_told_apart() {
        let trust = Trust::new(Pin::Exactly("AA".to_owned()));
        assert!(!trust.changed());
        *trust.seen.lock().unwrap_or_else(PoisonError::into_inner) = Some("BB".to_owned());
        assert!(trust.changed());
    }
}
