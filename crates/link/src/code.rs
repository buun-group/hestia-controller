//! One-time pairing codes: the daemon shows one, the app being paired takes it, and its digest keys the pairing
//! handshake, so both ends prove they saw the same code before either keeps the other's key.

use ring::digest::{SHA256, digest};
use ring::rand::{SecureRandom, SystemRandom};

use crate::LinkError;

/// What the code's key is derived under, so it is used for nothing else.
const PAIR_CONTEXT: &[u8] = b"hestia-gateway-pair\0";
/// A code's characters: Crockford's base32, without the letters people misread.
const CODE_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// A code's length, without its dashes: 60 random bits.
const CODE_LEN: usize = 12;
/// Characters between a code's dashes.
const CODE_GROUP: usize = 4;

/// A new one-time pairing code, such as `K7QF-3MZD-9WXR`.
///
/// # Errors
/// When the system gives no randomness.
pub fn new_code() -> Result<String, LinkError> {
    let mut bytes = [0_u8; CODE_LEN];
    SystemRandom::new().fill(&mut bytes).map_err(|_| LinkError::Random)?;
    let chars: Vec<char> = bytes.iter().map(|byte| char::from(CODE_ALPHABET[usize::from(byte % 32)])).collect();
    Ok(chars.chunks(CODE_GROUP).map(|group| group.iter().collect::<String>()).collect::<Vec<_>>().join("-"))
}

/// `code` as typed, upper case without dashes or spaces, with the letters people confuse read as the digits they
/// look like; none when it is not a code.
#[must_use]
pub fn normalise_code(code: &str) -> Option<String> {
    let cleaned: String = code
        .chars()
        .filter(|c| !matches!(c, '-' | ' '))
        .map(|c| match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            other => other,
        })
        .collect();
    (cleaned.len() == CODE_LEN && cleaned.bytes().all(|byte| CODE_ALPHABET.contains(&byte))).then_some(cleaned)
}

/// The pairing handshake's key for `code`.
pub(crate) fn pairing_key(code: &str) -> Result<[u8; 32], LinkError> {
    let code = normalise_code(code).ok_or(LinkError::BadCode)?;
    let mut input = PAIR_CONTEXT.to_vec();
    input.extend_from_slice(code.as_bytes());
    let mut key = [0_u8; 32];
    key.copy_from_slice(digest(&SHA256, &input).as_ref());
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::normalise_code;

    #[test]
    fn codes_read_forgivingly() {
        assert_eq!(normalise_code("k7qf-3mzd 9wxr").as_deref(), Some("K7QF3MZD9WXR"));
        assert_eq!(normalise_code("O1IL-0000-0000").as_deref(), Some("011100000000"));
        assert!(normalise_code("short").is_none() && normalise_code("UUUU-UUUU-UUUU").is_none());
    }
}
