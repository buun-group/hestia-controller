//! SSH for Hestia's terminal: connect to a machine, check its host key against the one the owner trusted, log in with
//! a key or a password, and open a shell on a pseudo-terminal or run one command. Nothing here reads a file or a config: the daemon hands
//! in the target and its secret, and keeps both.
//!
//! A host key is pinned the way a device certificate is: by its SHA-256, in OpenSSH's form (`SHA256:...`, as
//! `ssh-keygen -lf` prints it). Connecting without a pin learns the key and reports it, for the owner to compare.

#[cfg(any(test, feature = "fake-server"))]
pub mod fake;
mod keys;
mod run;
mod shell;
mod tunnel;

use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use russh::client;
use russh::keys::{HashAlg, PrivateKeyWithHashAlg, PublicKeyOrCertificate};
use tokio::io::DuplexStream;

pub use keys::{KeyPair, new_key, public_key};
pub use run::{Finished, Ran, run, run_with};
pub use shell::{Output, Reader, Shell, Size, Writer};
pub use tunnel::{Tunnel, forward};

/// How long the connection and handshake may take before the machine is reported unreachable. A machine on the
/// network answers in milliseconds; waiting longer only delays the same answer when a firewall drops the port.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(6);
/// How often an idle session is kept alive, so a terminal left open survives a quiet NAT.
const KEEPALIVE: Duration = Duration::from_secs(30);

/// What went wrong, in words that say what to fix.
#[derive(Debug, thiserror::Error)]
pub enum SshError {
    /// The machine did not answer.
    #[error("could not reach {host}: {reason}. Check the address and port, and that SSH runs there")]
    Unreachable {
        /// The address tried.
        host: String,
        /// Why.
        reason: String,
    },
    /// The host key is not the one trusted.
    #[error("the machine's host key changed: it shows {shown}, but {trusted} is trusted. If you reinstalled it, trust the new key.")]
    HostKeyChanged {
        /// The pinned fingerprint.
        trusted: String,
        /// The one the machine showed.
        shown: String,
    },
    /// The login was refused.
    #[error("{user} could not log in. Check the user, and that the public key is in its ~/.ssh/authorized_keys.")]
    Refused {
        /// The user tried.
        user: String,
    },
    /// The key could not be read.
    #[error("the private key could not be read: {0}. Paste an unencrypted OpenSSH key, or make one in Hestia.")]
    BadKey(String),
    /// The session failed after it started.
    #[error("the SSH session failed: {0}")]
    Session(String),
}

/// How to log in.
#[derive(Clone)]
pub enum Login {
    /// An OpenSSH private key, as `-----BEGIN OPENSSH PRIVATE KEY-----` text.
    Key(String),
    /// A password.
    Password(String),
}

/// Opens the byte stream a session runs over when it does not run over TCP to `host:port`, such as the machine's own
/// SSH server reached through the gateway link of its reporter. SSH runs end to end over the stream, so whatever
/// carries it sees only ciphertext, and the host key is checked as on any other route.
pub type Through = Arc<dyn Fn() -> Pin<Box<dyn Future<Output = std::io::Result<DuplexStream>> + Send>> + Send + Sync>;

/// A machine to open a shell on.
#[derive(Clone)]
pub struct Target {
    /// Its address or host name.
    pub host: String,
    /// Its SSH port, usually 22.
    pub port: u16,
    /// The user to log in as.
    pub user: String,
    /// How to log in.
    pub login: Login,
    /// The host key to accept, as `SHA256:...`; none learns the key the machine shows.
    pub fingerprint: Option<String>,
    /// The stream to run over instead of TCP to `host:port`; none dials TCP.
    pub through: Option<Through>,
}

/// Checks the host key against the pin, and remembers the one shown.
struct Checker {
    pin: Option<String>,
    seen: Arc<Mutex<Option<String>>>,
}

// russh's trait method is async; the check answers at once.
#[allow(clippy::unused_async_trait_impl)]
impl client::Handler for Checker {
    type Error = russh::Error;

    async fn check_server_key(&mut self, key: &PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        let shown = match key {
            PublicKeyOrCertificate::PublicKey { key, .. } => key.fingerprint(HashAlg::Sha256).to_string(),
            PublicKeyOrCertificate::Certificate(certificate) => certificate.public_key().fingerprint(HashAlg::Sha256).to_string(),
        };
        let accepted = self.pin.as_deref().is_none_or(|pin| same_fingerprint(pin, &shown));
        *self.seen.lock().unwrap_or_else(PoisonError::into_inner) = Some(shown);
        Ok(accepted)
    }
}

/// Whether two fingerprints name the same key; the `SHA256:` prefix and surrounding space are optional.
#[must_use]
pub fn same_fingerprint(a: &str, b: &str) -> bool {
    let bare = |text: &str| text.trim().trim_start_matches("SHA256:").trim_end_matches('=').to_owned();
    bare(a) == bare(b)
}

/// A logged-in session, with the host key the machine showed.
struct Connected {
    handle: client::Handle<Checker>,
    fingerprint: String,
}

/// Connects to `target` and checks its host key. Nothing of the login is sent yet.
async fn connect(target: &Target) -> Result<Connected, SshError> {
    let address = format!("{}:{}", target.host.trim(), target.port);
    let unreachable = |reason: String| SshError::Unreachable { host: address.clone(), reason };
    let seen = Arc::new(Mutex::new(None));
    let checker = Checker { pin: target.fingerprint.clone(), seen: Arc::clone(&seen) };
    let config = Arc::new(client::Config { keepalive_interval: Some(KEEPALIVE), ..client::Config::default() });
    let connecting = async {
        match &target.through {
            Some(open) => client::connect_stream(config, open().await?, checker).await,
            None => client::connect(config, (target.host.trim(), target.port), checker).await,
        }
    };
    let outcome = tokio::time::timeout(CONNECT_TIMEOUT, connecting).await.map_err(|_| {
        unreachable(format!("no answer in {} seconds. If the machine answers ping, its firewall is dropping this port", CONNECT_TIMEOUT.as_secs()))
    })?;
    let shown = seen.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let handle = match (outcome, &target.fingerprint, shown) {
        (Ok(handle), ..) => handle,
        (Err(_), Some(trusted), Some(shown)) if !same_fingerprint(trusted, &shown) => {
            return Err(SshError::HostKeyChanged { trusted: trusted.clone(), shown });
        }
        (Err(error), ..) => return Err(unreachable(error.to_string())),
    };
    let fingerprint = seen.lock().unwrap_or_else(PoisonError::into_inner).clone().unwrap_or_default();
    Ok(Connected { handle, fingerprint })
}

/// Connects to `target` and logs in.
async fn login(target: &Target) -> Result<Connected, SshError> {
    let Connected { mut handle, fingerprint } = connect(target).await?;
    let user = target.user.trim().to_owned();
    let accepted = match &target.login {
        Login::Key(text) => {
            let key = russh::keys::decode_secret_key(text.trim(), None).map_err(|error| SshError::BadKey(error.to_string()))?;
            let hash = handle.best_supported_rsa_hash().await.map_err(|error| SshError::Session(error.to_string()))?.flatten();
            handle.authenticate_publickey(user.clone(), PrivateKeyWithHashAlg::new(Arc::new(key), hash)).await
        }
        Login::Password(password) => handle.authenticate_password(user.clone(), password.clone()).await,
    }
    .map_err(|error| SshError::Session(error.to_string()))?;
    if !accepted.success() {
        return Err(SshError::Refused { user });
    }
    Ok(Connected { handle, fingerprint })
}

/// Connects and hangs up without logging in: answers the host key the machine shows, as `SHA256:...`, for the owner to
/// read before a password or key is used there.
///
/// # Errors
/// When the machine cannot be reached, or shows another host key than the pinned one.
pub async fn host_key(target: &Target) -> Result<String, SshError> {
    let connected = connect(target).await?;
    let _ = connected.handle.disconnect(russh::Disconnect::ByApplication, "", "en").await;
    Ok(connected.fingerprint)
}

/// Connects and logs in, then hangs up: answers the host key the machine showed, as `SHA256:...`.
///
/// # Errors
/// When the machine cannot be reached, shows another host key than the pinned one, or refuses the login.
pub async fn probe(target: &Target) -> Result<String, SshError> {
    let connected = login(target).await?;
    let _ = connected.handle.disconnect(russh::Disconnect::ByApplication, "", "en").await;
    Ok(connected.fingerprint)
}

/// Connects, logs in and opens a shell on a terminal of `size`.
///
/// # Errors
/// As [`probe`], or when the machine will not open a shell.
pub async fn open(target: &Target, size: Size) -> Result<Shell, SshError> {
    let connected = login(target).await?;
    Shell::start(connected.handle, size, None).await
}

/// Connects, logs in and runs `command` on a terminal of `size`, such as attaching to a session in a container.
///
/// # Errors
/// As [`probe`], or when the machine will not run it.
pub async fn open_command(target: &Target, size: Size, command: &str) -> Result<Shell, SshError> {
    let connected = login(target).await?;
    Shell::start(connected.handle, size, Some(command)).await
}

#[cfg(test)]
mod tests;
