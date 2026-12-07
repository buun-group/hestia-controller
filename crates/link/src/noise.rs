//! Noise between an app and the daemon, through the gateway. A paired app and the daemon run `XX` and each checks the
//! other's static key against the one it kept. Pairing runs `XXpsk3`, keyed by the one-time code the daemon showed, so
//! both ends know they reached the other before either keeps a key. The gateway sees only these messages.

use snow::resolvers::{DefaultResolver, FallbackResolver, RingResolver};
use snow::{Builder, HandshakeState, TransportState};

use crate::code::pairing_key;
use crate::{LinkError, from_hex, to_hex};

/// The handshake between a paired app and the daemon.
const PATTERN: &str = "Noise_XX_25519_ChaChaPoly_SHA256";
/// The handshake that pairs an app, keyed by the code.
const PAIRING: &str = "Noise_XXpsk3_25519_ChaChaPoly_SHA256";
/// Where the code's key goes in the pairing handshake.
const PSK_AT: u8 = 3;
/// The largest Noise message.
pub const MAX_MESSAGE: usize = 65535;
/// What Noise adds to each message.
const TAG: usize = 16;
/// The most plaintext one message carries.
pub const MAX_PLAIN: usize = MAX_MESSAGE - TAG;

/// An end's long-lived Noise key pair. The private half never leaves the machine that made it.
#[derive(Clone)]
pub struct Identity {
    private: Vec<u8>,
    public: Vec<u8>,
}

impl Identity {
    /// A new random key pair.
    ///
    /// # Errors
    /// When the system gives no randomness.
    pub fn generate() -> Result<Self, LinkError> {
        let pair = builder(PATTERN)?.generate_keypair().map_err(noise)?;
        Ok(Self { private: pair.private, public: pair.public })
    }

    /// The key pair whose private half is `hex`, as [`Identity::private_hex`] wrote it.
    ///
    /// # Errors
    /// When `hex` is not a 32-byte key in hex.
    pub fn from_private_hex(hex: &str) -> Result<Self, LinkError> {
        let private = from_hex(hex).filter(|bytes| bytes.len() == 32).ok_or(LinkError::BadKey)?;
        let public = derive_public(&private)?;
        Ok(Self { private, public })
    }

    /// The private half, in hex, for the owner-only file that keeps it.
    #[must_use]
    pub fn private_hex(&self) -> String {
        to_hex(&self.private)
    }

    /// The public half, in hex: this end's identity.
    #[must_use]
    pub fn public_hex(&self) -> String {
        to_hex(&self.public)
    }
}

/// The public key that goes with `private`, found by a throwaway handshake so no second curve library is needed.
fn derive_public(private: &[u8]) -> Result<Vec<u8>, LinkError> {
    let mut initiator = builder(PATTERN)?.local_private_key(private).map_err(noise)?.build_initiator().map_err(noise)?;
    let other = builder(PATTERN)?.generate_keypair().map_err(noise)?;
    let mut responder = builder(PATTERN)?.local_private_key(&other.private).map_err(noise)?.build_responder().map_err(noise)?;
    let mut message = vec![0_u8; MAX_MESSAGE];
    let mut payload = vec![0_u8; MAX_MESSAGE];
    for step in 0..3 {
        let (from, to) = if step % 2 == 0 { (&mut initiator, &mut responder) } else { (&mut responder, &mut initiator) };
        let written = from.write_message(&[], &mut message).map_err(noise)?;
        to.read_message(&message[..written], &mut payload).map_err(noise)?;
    }
    responder.get_remote_static().map(<[u8]>::to_vec).ok_or(LinkError::BadKey)
}

/// One side of a handshake in progress.
pub struct Handshake {
    state: HandshakeState,
}

impl Handshake {
    /// The app's side: paired when `code` is none, else pairing with that code.
    ///
    /// # Errors
    /// When the code is malformed.
    pub fn initiator(identity: &Identity, code: Option<&str>) -> Result<Self, LinkError> {
        Self::build(identity, code, true)
    }

    /// The daemon's side, for the app's chosen mode: paired when `code` is none, else pairing with that code.
    ///
    /// # Errors
    /// When the code is malformed.
    pub fn responder(identity: &Identity, code: Option<&str>) -> Result<Self, LinkError> {
        Self::build(identity, code, false)
    }

    fn build(identity: &Identity, code: Option<&str>, initiator: bool) -> Result<Self, LinkError> {
        let psk = code.map(pairing_key).transpose()?;
        let builder = builder(if psk.is_some() { PAIRING } else { PATTERN })?.local_private_key(&identity.private).map_err(noise)?;
        let builder = match &psk {
            Some(key) => builder.psk(PSK_AT, key).map_err(noise)?,
            None => builder,
        };
        let state = if initiator { builder.build_initiator() } else { builder.build_responder() }.map_err(noise)?;
        Ok(Self { state })
    }

    /// The next message to send, carrying `payload`.
    ///
    /// # Errors
    /// When it is not this side's turn.
    pub fn write(&mut self, payload: &[u8]) -> Result<Vec<u8>, LinkError> {
        let mut message = vec![0_u8; MAX_MESSAGE];
        let written = self.state.write_message(payload, &mut message).map_err(noise)?;
        message.truncate(written);
        Ok(message)
    }

    /// Reads the other side's message and answers its payload.
    ///
    /// # Errors
    /// When the message is not a valid next step, such as a wrong pairing code.
    pub fn read(&mut self, message: &[u8]) -> Result<Vec<u8>, LinkError> {
        let mut payload = vec![0_u8; MAX_MESSAGE];
        let read = self.state.read_message(message, &mut payload).map_err(|_| LinkError::Handshake)?;
        payload.truncate(read);
        Ok(payload)
    }

    /// True once both sides have spoken their part.
    #[must_use]
    pub fn finished(&self) -> bool {
        self.state.is_handshake_finished()
    }

    /// The other side's static key, in hex, once it has sent it.
    #[must_use]
    pub fn remote_hex(&self) -> Option<String> {
        self.state.get_remote_static().map(to_hex)
    }

    /// The session the finished handshake set up.
    ///
    /// # Errors
    /// When the handshake has not finished.
    pub fn into_session(self) -> Result<Session, LinkError> {
        Ok(Session { state: self.state.into_transport_mode().map_err(noise)? })
    }
}

/// An established session: each message sealed for, and opened from, the other side only.
pub struct Session {
    state: TransportState,
}

impl Session {
    /// `plain` sealed into one message; at most [`MAX_PLAIN`] bytes.
    ///
    /// # Errors
    /// When `plain` is too long.
    pub fn seal(&mut self, plain: &[u8]) -> Result<Vec<u8>, LinkError> {
        let mut message = vec![0_u8; plain.len() + TAG];
        let written = self.state.write_message(plain, &mut message).map_err(noise)?;
        message.truncate(written);
        Ok(message)
    }

    /// The plaintext of one message from the other side.
    ///
    /// # Errors
    /// When the message was changed, replayed, or not sealed for this session.
    pub fn open(&mut self, message: &[u8]) -> Result<Vec<u8>, LinkError> {
        let mut plain = vec![0_u8; message.len()];
        let read = self.state.read_message(message, &mut plain).map_err(|_| LinkError::Tampered)?;
        plain.truncate(read);
        Ok(plain)
    }
}

fn builder(pattern: &str) -> Result<Builder<'static>, LinkError> {
    let params = pattern.parse().map_err(noise)?;
    Ok(Builder::with_resolver(params, Box::new(FallbackResolver::new(Box::new(RingResolver), Box::new(DefaultResolver)))))
}

#[allow(clippy::needless_pass_by_value)]
fn noise(error: snow::Error) -> LinkError {
    LinkError::Noise(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::{Handshake, Identity};
    use crate::LinkError;
    use crate::code::new_code;

    fn run(app: &Identity, daemon: &Identity, app_code: Option<&str>, daemon_code: Option<&str>) -> Result<(String, String), LinkError> {
        let mut initiator = Handshake::initiator(app, app_code)?;
        let mut responder = Handshake::responder(daemon, daemon_code)?;
        let first = initiator.write(&[])?;
        responder.read(&first)?;
        let second = responder.write(&[])?;
        initiator.read(&second)?;
        let third = initiator.write(b"laptop")?;
        assert_eq!(responder.read(&third)?, b"laptop");
        assert!(initiator.finished() && responder.finished());
        let seen = (initiator.remote_hex().unwrap_or_default(), responder.remote_hex().unwrap_or_default());
        let (mut a, mut d) = (initiator.into_session()?, responder.into_session()?);
        let sealed = a.seal(b"GET /v1/snapshot")?;
        assert_eq!(d.open(&sealed)?, b"GET /v1/snapshot");
        assert!(d.open(&sealed).is_err(), "a replayed message must not open");
        Ok(seen)
    }

    #[test]
    fn a_paired_app_and_the_daemon_learn_each_others_keys() -> Result<(), LinkError> {
        let (app, daemon) = (Identity::generate()?, Identity::generate()?);
        let (daemon_seen_by_app, app_seen_by_daemon) = run(&app, &daemon, None, None)?;
        assert_eq!(daemon_seen_by_app, daemon.public_hex());
        assert_eq!(app_seen_by_daemon, app.public_hex());
        Ok(())
    }

    #[test]
    fn pairing_works_with_the_code_and_fails_with_another() -> Result<(), LinkError> {
        let (app, daemon) = (Identity::generate()?, Identity::generate()?);
        let code = new_code()?;
        run(&app, &daemon, Some(&code.to_lowercase()), Some(&code))?;
        let other = new_code()?;
        assert!(run(&app, &daemon, Some(&other), Some(&code)).is_err());
        Ok(())
    }

    #[test]
    fn a_key_survives_its_hex() -> Result<(), LinkError> {
        let identity = Identity::generate()?;
        let back = Identity::from_private_hex(&identity.private_hex())?;
        assert_eq!(back.public_hex(), identity.public_hex());
        Ok(())
    }
}
