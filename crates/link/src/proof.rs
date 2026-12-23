//! How a window tells its own daemon from another program on the same port before it sends the API token: the window
//! sends a fresh challenge, and only a program that already holds the token can sign it.

use std::fmt::Write;

use hestia_proto::proof_message;
use ring::hmac;
use ring::rand::{SecureRandom, SystemRandom};

/// Random bytes in a challenge; it is sent as hex.
const CHALLENGE_BYTES: usize = 32;

/// A fresh challenge in hex; none when the system has no randomness to give.
#[must_use]
pub fn challenge() -> Option<String> {
    let mut bytes = [0u8; CHALLENGE_BYTES];
    SystemRandom::new().fill(&mut bytes).ok()?;
    Some(hex(&bytes))
}

/// Signs `challenge` with `token`, in hex.
#[must_use]
pub fn prove(token: &str, challenge: &str) -> String {
    hex(hmac::sign(&key(token), proof_message(challenge).as_bytes()).as_ref())
}

/// Whether `proof` is `challenge` signed with `token`, compared in constant time.
#[must_use]
pub fn proves(token: &str, challenge: &str, proof: &str) -> bool {
    let bytes: Option<Vec<u8>> = (0..proof.len()).step_by(2).map(|at| proof.get(at..at + 2).and_then(|pair| u8::from_str_radix(pair, 16).ok())).collect();
    bytes.is_some_and(|tag| hmac::verify(&key(token), proof_message(challenge).as_bytes(), &tag).is_ok())
}

fn key(token: &str) -> hmac::Key {
    hmac::Key::new(hmac::HMAC_SHA256, token.as_bytes())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_holder_of_the_token_proves_it() {
        let (Some(first), Some(second)) = (challenge(), challenge()) else { return };
        assert_ne!(first, second);
        assert!(hestia_proto::CHALLENGE_LEN.contains(&first.len()));
        let proof = prove("one", &first);
        assert!(proves("one", &first, &proof));
        assert!(!proves("two", &first, &proof), "another token");
        assert!(!proves("one", &second, &proof), "an answer heard before");
        for junk in ["", "zz", "abc", &proof[2..], "\u{e9}\u{e9}"] {
            assert!(!proves("one", &first, junk), "{junk}");
        }
    }
}
