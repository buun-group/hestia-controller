//! The API token: from the environment variable the config names, or generated once into the storage directory for a
//! client on the same machine. Never logged, never in the config file.

use std::fmt::Write as _;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::error::DaemonError;

/// The generated token's file name inside the storage directory.
pub const TOKEN_FILE: &str = "api-token";
/// Random bytes in a generated token.
const TOKEN_BYTES: usize = 32;

/// Where the token came from, for the startup log (never the token itself).
pub enum TokenSource {
    /// The named environment variable.
    Env(String),
    /// The generated file.
    File(PathBuf),
}

/// The token to require, and where it came from.
///
/// # Errors
/// When the token file cannot be read or written, or no random bytes are available.
pub fn resolve(env_name: &str, dir: &Path) -> Result<(String, TokenSource), DaemonError> {
    if let Ok(value) = std::env::var(env_name)
        && !value.trim().is_empty()
    {
        return Ok((value.trim().to_owned(), TokenSource::Env(env_name.to_owned())));
    }
    let path = dir.join(TOKEN_FILE);
    if let Ok(existing) = fs::read_to_string(&path)
        && !existing.trim().is_empty()
    {
        return Ok((existing.trim().to_owned(), TokenSource::File(path)));
    }
    let token = generate()?;
    write_private(&path, &token)?;
    Ok((token, TokenSource::File(path)))
}

/// A fresh random token, as hex.
///
/// # Errors
/// When the system has no random bytes to give.
pub(crate) fn generate() -> Result<String, DaemonError> {
    let mut bytes = [0_u8; TOKEN_BYTES];
    getrandom::fill(&mut bytes).map_err(|error| DaemonError::Random(error.to_string()))?;
    Ok(bytes.iter().fold(String::with_capacity(TOKEN_BYTES * 2), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    }))
}

/// Writes the token readable by its owner only.
fn write_private(path: &Path, token: &str) -> Result<(), DaemonError> {
    let storage = |source| DaemonError::Storage { path: path.to_owned(), source };
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(storage)?;
    file.write_all(token.as_bytes()).map_err(storage)
}

/// Compares a presented token with the expected one in time that does not depend on where they differ.
pub fn matches(expected: &str, presented: &str) -> bool {
    let (expected, presented) = (expected.as_bytes(), presented.as_bytes());
    if expected.len() != presented.len() {
        return false;
    }
    expected.iter().zip(presented).fold(0_u8, |diff, (a, b)| diff | (a ^ b)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching_needs_every_byte() {
        assert!(matches("abc123", "abc123"));
        assert!(!matches("abc123", "abc124"));
        assert!(!matches("abc123", "abc12"));
    }

    #[test]
    fn a_generated_token_is_kept_and_reused() -> Result<(), DaemonError> {
        let dir = tempfile::tempdir().map_err(|source| DaemonError::Storage { path: PathBuf::new(), source })?;
        let (first, _) = resolve("HESTIA_TEST_TOKEN_UNSET", dir.path())?;
        let (second, source) = resolve("HESTIA_TEST_TOKEN_UNSET", dir.path())?;
        assert_eq!(first, second);
        assert_eq!(first.len(), TOKEN_BYTES * 2);
        assert!(matches!(source, TokenSource::File(_)));
        Ok(())
    }
}
