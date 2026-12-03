//! Key pairs Hestia makes for a machine: Ed25519, the private half kept by the daemon, the public half for the owner
//! to add to the machine's `~/.ssh/authorized_keys`.

use russh::keys::ssh_key::LineEnding;
use russh::keys::ssh_key::private::Ed25519Keypair;
use russh::keys::{PrivateKey, decode_secret_key};

use crate::SshError;

/// The bytes of an Ed25519 seed.
const SEED: usize = 32;

/// A key pair, both halves as OpenSSH text.
pub struct KeyPair {
    /// `-----BEGIN OPENSSH PRIVATE KEY-----` text. Kept by the daemon, never answered.
    pub private: String,
    /// One `ssh-ed25519 AAAA... comment` line, for `authorized_keys`.
    pub public: String,
}

/// A new Ed25519 key pair, its public line ending in `comment`.
///
/// # Errors
/// When the system has no randomness to give, or the key cannot be written out.
pub fn new_key(comment: &str) -> Result<KeyPair, SshError> {
    let mut seed = [0u8; SEED];
    getrandom::fill(&mut seed).map_err(|error| SshError::BadKey(format!("no randomness: {error}")))?;
    let mut key = PrivateKey::from(Ed25519Keypair::from_seed(&seed));
    seed.fill(0);
    key.set_comment(comment);
    let private = key.to_openssh(LineEnding::LF).map_err(|error| SshError::BadKey(error.to_string()))?.to_string();
    let public = key.public_key().to_openssh().map_err(|error| SshError::BadKey(error.to_string()))?;
    Ok(KeyPair { private, public })
}

/// The `authorized_keys` line for an OpenSSH private key.
///
/// # Errors
/// When the text is not an unencrypted OpenSSH private key.
pub fn public_key(private: &str) -> Result<String, SshError> {
    let key = decode_secret_key(private.trim(), None).map_err(|error| SshError::BadKey(error.to_string()))?;
    key.public_key().to_openssh().map_err(|error| SshError::BadKey(error.to_string()))
}
