//! Host key fingerprints in both spellings. OpenSSH writes a key's SHA-256 as `SHA256:` and unpadded base64; Hestia
//! pins devices by the same 32 bytes as colon-separated hex (`AB:CD:...`). Turning one into the other lets an SSH
//! host key go through the same test, trust and pin steps as a device certificate.

use std::fmt::Write as _;

/// The base64 alphabet.
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
/// OpenSSH's prefix.
const PREFIX: &str = "SHA256:";
/// Bits in a base64 digit and in a byte.
const DIGIT_BITS: u32 = 6;
const BYTE_BITS: u32 = 8;
const BYTE_MASK: u32 = 0xFF;
const DIGIT_MASK: u32 = 0x3F;

/// `SHA256:base64` into `AB:CD:...`; none when it is not base64.
#[must_use]
pub fn to_hex(openssh: &str) -> Option<String> {
    let digits = openssh.trim().strip_prefix(PREFIX).unwrap_or(openssh.trim()).trim_end_matches('=');
    let (mut bytes, mut buffer, mut bits) = (Vec::new(), 0u32, 0u32);
    for digit in digits.bytes() {
        let value = u32::try_from(ALPHABET.iter().position(|&each| each == digit)?).ok()?;
        buffer = (buffer << DIGIT_BITS) | value;
        bits += DIGIT_BITS;
        if bits >= BYTE_BITS {
            bits -= BYTE_BITS;
            bytes.push(u8::try_from((buffer >> bits) & BYTE_MASK).ok()?);
        }
    }
    Some(bytes.iter().enumerate().fold(String::new(), |mut text, (index, byte)| {
        if index > 0 {
            text.push(':');
        }
        let _ = write!(text, "{byte:02X}");
        text
    }))
}

/// `AB:CD:...` into `SHA256:base64`; none when it is not hex.
#[must_use]
pub fn to_openssh(hex: &str) -> Option<String> {
    let clean: String = hex.chars().filter(char::is_ascii_hexdigit).collect();
    let bytes: Vec<u8> = (0..clean.len() / 2).map(|index| u8::from_str_radix(clean.get(index * 2..index * 2 + 2)?, 16).ok()).collect::<Option<_>>()?;
    let mut text = String::from(PREFIX);
    let (mut buffer, mut bits) = (0u32, 0u32);
    for byte in bytes {
        buffer = (buffer << BYTE_BITS) | u32::from(byte);
        bits += BYTE_BITS;
        while bits >= DIGIT_BITS {
            bits -= DIGIT_BITS;
            text.push(char::from(ALPHABET[((buffer >> bits) & DIGIT_MASK) as usize]));
        }
    }
    if bits > 0 {
        text.push(char::from(ALPHABET[((buffer << (DIGIT_BITS - bits)) & DIGIT_MASK) as usize]));
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPENSSH: &str = "SHA256:47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU";

    #[test]
    fn a_fingerprint_survives_both_ways() {
        let hex = to_hex(OPENSSH);
        assert_eq!(hex.as_deref().map(|hex| hex.split(':').count()), Some(32));
        assert_eq!(hex.as_deref().and_then(to_openssh).as_deref(), Some(OPENSSH));
    }

    #[test]
    fn the_empty_digest_has_its_known_hex() {
        assert_eq!(to_hex(OPENSSH).as_deref().map(|hex| &hex[..11]), Some("E3:B0:C4:42"));
    }
}
