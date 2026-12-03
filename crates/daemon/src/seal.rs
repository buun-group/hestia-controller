//! The key that seals `secrets.json`, and sealing itself: ChaCha20-Poly1305 from `ring`, a fresh random nonce every
//! write. The key comes from an environment variable, or else from a key file the daemon makes outside the storage
//! directory, so a backup of that directory alone opens nothing.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use ring::aead::{Aad, CHACHA20_POLY1305, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use ring::hmac;
use ring::rand::{SecureRandom, SystemRandom};

use crate::error::DaemonError;

/// The key's length in bytes.
pub const KEY_LEN: usize = 32;
/// The key file's name inside its folder.
pub const KEY_FILE: &str = "secrets.key";
/// The folder under the user's config folder the key file goes in.
const KEY_FOLDER: &str = "hestia";
/// Bound into every sealed file, so a file sealed for something else never opens as secrets.
const AAD: &[u8] = b"hestia-secrets-v1";

/// Where the key came from, for the startup log.
#[derive(Debug)]
pub enum KeySource {
    /// The environment variable named.
    Env(String),
    /// The key file at this path.
    File(PathBuf),
}

/// The secrets key. Never logged and never answered.
#[derive(Clone)]
pub struct Key([u8; KEY_LEN]);

/// A sealed file's parts: the nonce and the ciphertext with its tag.
pub struct Sealed {
    /// The nonce, unique to this write.
    pub nonce: [u8; NONCE_LEN],
    /// The ciphertext, tag on the end.
    pub data: Vec<u8>,
}

impl Key {
    /// A key from its 64 hex characters.
    ///
    /// # Errors
    /// When `text` is not 64 hex characters.
    pub fn from_hex(text: &str) -> Result<Self, DaemonError> {
        let bytes = from_hex(text.trim()).filter(|bytes| bytes.len() == KEY_LEN);
        let bytes = bytes.ok_or_else(|| DaemonError::Unsafe(format!("the secrets key must be {} hex characters.", KEY_LEN * 2)))?;
        let mut key = [0; KEY_LEN];
        key.copy_from_slice(&bytes);
        Ok(Self(key))
    }

    /// A new random key.
    ///
    /// # Errors
    /// When the system has no randomness to give.
    pub fn new() -> Result<Self, DaemonError> {
        let mut key = [0; KEY_LEN];
        SystemRandom::new().fill(&mut key).map_err(|_| DaemonError::Unsafe("the system gave no randomness for the secrets key.".to_owned()))?;
        Ok(Self(key))
    }

    fn aead(&self) -> Result<LessSafeKey, DaemonError> {
        UnboundKey::new(&CHACHA20_POLY1305, &self.0).map(LessSafeKey::new).map_err(|_| DaemonError::Unsafe("the secrets key could not be used.".to_owned()))
    }

    /// Seals `plain` under a fresh nonce.
    ///
    /// # Errors
    /// When the system has no randomness, or the key cannot be used.
    pub fn seal(&self, plain: &[u8]) -> Result<Sealed, DaemonError> {
        let mut nonce = [0; NONCE_LEN];
        SystemRandom::new().fill(&mut nonce).map_err(|_| DaemonError::Unsafe("the system gave no randomness to seal the secrets.".to_owned()))?;
        let mut data = plain.to_vec();
        self.aead()?
            .seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(AAD), &mut data)
            .map_err(|_| DaemonError::Unsafe("the secrets could not be sealed.".to_owned()))?;
        Ok(Sealed { nonce, data })
    }

    /// Opens what [`Key::seal`] sealed; None when this key did not seal it or it was changed.
    pub fn open(&self, sealed: &Sealed) -> Option<Vec<u8>> {
        let mut data = sealed.data.clone();
        let plain = self.aead().ok()?.open_in_place(Nonce::assume_unique_for_key(sealed.nonce), Aad::from(AAD), &mut data).ok()?;
        Some(plain.to_vec())
    }

    /// HMAC-SHA256 of `message` under this key, for checking the reveal code without keeping it.
    pub fn sign(&self, message: &[u8]) -> Vec<u8> {
        hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, &self.0), message).as_ref().to_vec()
    }

    /// True when `tag` is this key's HMAC of `message`, compared in constant time.
    pub fn verify(&self, message: &[u8], tag: &[u8]) -> bool {
        hmac::verify(&hmac::Key::new(hmac::HMAC_SHA256, &self.0), message, tag).is_ok()
    }
}

/// The key: from `env` when it is set, else from `file` (or the default path), made there on first start.
///
/// # Errors
/// When the variable or file holds no valid key, the file sits inside `storage`, or it cannot be written.
pub fn resolve(env: &str, file: Option<&Path>, storage: &Path) -> Result<(Key, KeySource), DaemonError> {
    if let Ok(value) = std::env::var(env) {
        return Ok((Key::from_hex(&value)?, KeySource::Env(env.to_owned())));
    }
    let path = file
        .map(Path::to_path_buf)
        .or_else(default_path)
        .ok_or_else(|| DaemonError::Unsafe(format!("no place for the secrets key: set {env}, or [storage] secrets_key_file in config.toml.")))?;
    let inside = |key: &Path, storage: &Path| key.starts_with(storage);
    let plain = std::path::absolute(&path).ok().zip(std::path::absolute(storage).ok()).is_some_and(|(key, storage)| inside(&key, &storage));
    let real =
        path.parent().and_then(|parent| fs::canonicalize(parent).ok()).zip(fs::canonicalize(storage).ok()).is_some_and(|(key, storage)| inside(&key, &storage));
    if plain || real {
        return Err(DaemonError::Unsafe(format!(
            "the secrets key file {} is inside storage.dir: move it elsewhere, so a backup of the storage carries no key.",
            path.display()
        )));
    }
    match fs::read_to_string(&path) {
        Ok(text) => Ok((Key::from_hex(&text)?, KeySource::File(path))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let key = Key::new()?;
            write_key(&path, &key)?;
            Ok((key, KeySource::File(path)))
        }
        Err(source) => Err(DaemonError::Storage { path, source }),
    }
}

/// `$XDG_CONFIG_HOME/hestia/secrets.key`, or `~/.config/hestia/secrets.key`, or `%APPDATA%\hestia\secrets.key`.
fn default_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))?;
    Some(base.join(KEY_FOLDER).join(KEY_FILE))
}

fn write_key(path: &Path, key: &Key) -> Result<(), DaemonError> {
    let storage = |source| DaemonError::Storage { path: path.to_owned(), source };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(storage)?;
        owner_only_dir(parent)?;
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(storage)?;
    file.write_all(to_hex(&key.0).as_bytes()).map_err(storage)?;
    file.sync_all().map_err(storage)
}

/// Makes `dir` readable by its owner only, where the system has such a thing.
///
/// # Errors
/// When the permissions cannot be set.
pub fn owner_only_dir(dir: &Path) -> Result<(), DaemonError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).map_err(|source| DaemonError::Storage { path: dir.to_owned(), source })?;
    }
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

/// Bytes as lowercase hex.
pub fn to_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// Hex as bytes; None when it is not hex.
pub fn from_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len()).step_by(2).map(|at| text.get(at..at + 2).and_then(|pair| u8::from_str_radix(pair, 16).ok())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_one_key_seals_only_that_key_opens() -> Result<(), DaemonError> {
        let (key, other) = (Key::new()?, Key::new()?);
        let sealed = key.seal(b"s3cret")?;
        assert_eq!(key.open(&sealed).as_deref(), Some(&b"s3cret"[..]));
        assert_eq!(other.open(&sealed), None);
        assert!(!sealed.data.windows(6).any(|window| window == b"s3cret"));
        Ok(())
    }

    #[test]
    fn a_key_round_trips_through_hex_and_signs() -> Result<(), DaemonError> {
        let key = Key::new()?;
        let again = Key::from_hex(&to_hex(&key.0))?;
        let tag = key.sign(b"123456");
        assert!(again.verify(b"123456", &tag));
        assert!(!again.verify(b"654321", &tag));
        assert!(Key::from_hex("abc").is_err());
        Ok(())
    }

    #[test]
    fn the_key_file_is_made_once_and_refused_inside_storage() -> Result<(), DaemonError> {
        let root = tempfile::tempdir().map_err(|source| DaemonError::Storage { path: PathBuf::new(), source })?;
        let storage = root.path().join("store");
        fs::create_dir_all(&storage).map_err(|source| DaemonError::Storage { path: storage.clone(), source })?;
        let file = root.path().join("keys").join(KEY_FILE);
        let (first, _) = resolve("HESTIA_TEST_UNSET_KEY", Some(&file), &storage)?;
        let (second, _) = resolve("HESTIA_TEST_UNSET_KEY", Some(&file), &storage)?;
        assert_eq!(first.0, second.0);
        assert!(resolve("HESTIA_TEST_UNSET_KEY", Some(&storage.join(KEY_FILE)), &storage).is_err());
        Ok(())
    }
}
