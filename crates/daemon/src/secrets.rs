//! The secrets of connections and SSH logins added in the app, in `secrets.json` beside `hestia.db`: sealed with the
//! secrets key (`seal.rs`) and readable by the daemon's user only. The database holds everything else, so a copy of
//! `hestia.db` carries no secret, and a copy of `secrets.json` without the key opens nothing. A secret comes in once,
//! from the app; it goes back out only through the reveal code (`reveal.rs`).

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use crate::error::DaemonError;
use crate::seal::{Key, Sealed, from_hex, to_hex};

/// The file's name inside the storage directory.
pub const SECRETS_FILE: &str = "secrets.json";
/// The temporary file a write goes to before it replaces the real one, so a crash never leaves half a file.
const PARTIAL_SUFFIX: &str = ".partial";
/// What a sealed file names itself.
const FORMAT: &str = "hestia-secrets-v1";

/// The file as written: the format, the nonce and the sealed JSON map, in hex.
#[derive(Serialize, Deserialize)]
struct Envelope {
    format: String,
    nonce: String,
    data: String,
}

/// The secrets, by id. Cheap to clone; writes go straight to disk, sealed.
#[derive(Clone)]
pub struct Secrets {
    path: Arc<PathBuf>,
    key: Key,
    keys: Arc<Mutex<BTreeMap<String, String>>>,
}

impl Secrets {
    /// Reads the file in `dir` with `key`, or starts empty when there is none. A file from before sealing is read
    /// as it is and sealed straight away.
    ///
    /// # Errors
    /// When the file cannot be read, was sealed with another key, or is not valid.
    pub fn open(dir: &Path, key: Key) -> Result<Self, DaemonError> {
        let path = dir.join(SECRETS_FILE);
        let invalid =
            |why: String| DaemonError::Unsafe(format!("{} is not valid ({why}). Fix it or move it aside and add the connections again.", path.display()));
        let (keys, plain) = match fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Envelope>(&text) {
                Ok(envelope) if envelope.format == FORMAT => (unseal(&key, &envelope, &path)?, false),
                Ok(envelope) => return Err(invalid(format!("unknown format {}", envelope.format))),
                Err(_) => (serde_json::from_str(&text).map_err(|error| invalid(error.to_string()))?, true),
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (BTreeMap::new(), false),
            Err(source) => return Err(DaemonError::Storage { path, source }),
        };
        let secrets = Self { path: Arc::new(path), key, keys: Arc::new(Mutex::new(keys)) };
        if plain {
            let keys = secrets.keys.lock().unwrap_or_else(PoisonError::into_inner);
            secrets.write(&keys)?;
            tracing::info!(path = %secrets.path.display(), "sealed the plain secrets file");
        }
        Ok(secrets)
    }

    /// The secret kept under `id`.
    pub fn get(&self, id: &str) -> Option<String> {
        self.keys.lock().unwrap_or_else(PoisonError::into_inner).get(id).cloned()
    }

    /// Keeps `key` under `id`. Calls block.
    ///
    /// # Errors
    /// When the file cannot be written.
    pub fn put(&self, id: &str, key: &str) -> Result<(), DaemonError> {
        let mut keys = self.keys.lock().unwrap_or_else(PoisonError::into_inner);
        keys.insert(id.to_owned(), key.to_owned());
        self.write(&keys)
    }

    /// Forgets the secret under `id`. Calls block.
    ///
    /// # Errors
    /// When the file cannot be written.
    pub fn remove(&self, id: &str) -> Result<(), DaemonError> {
        let mut keys = self.keys.lock().unwrap_or_else(PoisonError::into_inner);
        if keys.remove(id).is_some() {
            self.write(&keys)?;
        }
        Ok(())
    }

    /// The key the file is sealed with, for checking the reveal code.
    pub fn key(&self) -> &Key {
        &self.key
    }

    /// Seals the keys, then writes them to a temporary file readable by its owner only and moves it over the real one.
    fn write(&self, keys: &BTreeMap<String, String>) -> Result<(), DaemonError> {
        let plain = serde_json::to_vec(keys).map_err(|error| DaemonError::Invalid(error.to_string()))?;
        let sealed = self.key.seal(&plain)?;
        let envelope = Envelope { format: FORMAT.to_owned(), nonce: to_hex(&sealed.nonce), data: to_hex(&sealed.data) };
        let text = serde_json::to_string_pretty(&envelope).map_err(|error| DaemonError::Invalid(error.to_string()))?;
        write_private(&self.path, text.as_bytes())
    }
}

fn unseal(key: &Key, envelope: &Envelope, path: &Path) -> Result<BTreeMap<String, String>, DaemonError> {
    let bad = || DaemonError::Unsafe(format!("{} is damaged: its nonce or data is not hex.", path.display()));
    let nonce = from_hex(&envelope.nonce).and_then(|nonce| nonce.try_into().ok()).ok_or_else(bad)?;
    let data = from_hex(&envelope.data).ok_or_else(bad)?;
    let plain = key.open(&Sealed { nonce, data }).ok_or_else(|| {
        DaemonError::Unsafe(format!(
            "{} was sealed with a different secrets key. Set HESTIA_SECRETS_KEY (or the key file) back to the key it was made with.",
            path.display()
        ))
    })?;
    serde_json::from_slice(&plain).map_err(|error| DaemonError::Unsafe(format!("{} opened but is not valid ({error}).", path.display())))
}

/// Writes `bytes` to a temporary file readable by its owner only, then moves it over `path`.
fn write_private(path: &Path, bytes: &[u8]) -> Result<(), DaemonError> {
    let partial = path.with_extension(format!("json{PARTIAL_SUFFIX}"));
    let storage = |source| DaemonError::Storage { path: partial.clone(), source };
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&partial).map_err(storage)?;
    file.write_all(bytes).map_err(storage)?;
    file.sync_all().map_err(storage)?;
    fs::rename(&partial, path).map_err(|source| DaemonError::Storage { path: path.to_owned(), source })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> Result<tempfile::TempDir, DaemonError> {
        tempfile::tempdir().map_err(|source| DaemonError::Storage { path: PathBuf::new(), source })
    }

    #[test]
    fn a_key_survives_a_restart_sealed_and_can_be_forgotten() -> Result<(), DaemonError> {
        let (dir, key) = (dir()?, Key::new()?);
        Secrets::open(dir.path(), key.clone())?.put("pve", "s3cret")?;
        let on_disk = fs::read_to_string(dir.path().join(SECRETS_FILE)).map_err(|source| DaemonError::Storage { path: PathBuf::new(), source })?;
        assert!(!on_disk.contains("s3cret") && !on_disk.contains("pve"));
        let reopened = Secrets::open(dir.path(), key.clone())?;
        assert_eq!(reopened.get("pve").as_deref(), Some("s3cret"));
        assert!(Secrets::open(dir.path(), Key::new()?).is_err());
        reopened.remove("pve")?;
        assert_eq!(Secrets::open(dir.path(), key)?.get("pve"), None);
        Ok(())
    }

    #[test]
    fn a_plain_file_from_before_is_read_and_sealed() -> Result<(), DaemonError> {
        let (dir, key) = (dir()?, Key::new()?);
        let path = dir.path().join(SECRETS_FILE);
        fs::write(&path, r#"{"pve":"s3cret"}"#).map_err(|source| DaemonError::Storage { path: path.clone(), source })?;
        assert_eq!(Secrets::open(dir.path(), key.clone())?.get("pve").as_deref(), Some("s3cret"));
        let on_disk = fs::read_to_string(&path).map_err(|source| DaemonError::Storage { path: path.clone(), source })?;
        assert!(on_disk.contains(FORMAT) && !on_disk.contains("s3cret"));
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn the_file_is_readable_by_its_owner_only() -> Result<(), DaemonError> {
        use std::os::unix::fs::PermissionsExt;
        let dir = dir()?;
        Secrets::open(dir.path(), Key::new()?)?.put("pve", "s3cret")?;
        let path = dir.path().join(SECRETS_FILE);
        let mode = fs::metadata(&path).map_err(|source| DaemonError::Storage { path, source })?.permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        Ok(())
    }
}
