//! Where an installed `controllerd` keeps its files when no `--config` is given: the config in the platform's config
//! folder, made on first start, and the database, token and secrets in its data folder. A developer's `--config`
//! (as `pnpm dev` passes) always wins.

use std::path::{Path, PathBuf};

use crate::error::DaemonError;

/// The folder under each platform folder.
const APP_FOLDER: &str = "hestia";
/// The config file's name.
const CONFIG_FILE: &str = "config.toml";
/// The storage folder inside the data folder, apart from the secrets key.
const STORAGE_FOLDER: &str = "data";
/// Where an installed daemon listens: the address the window looks for first.
const DEFAULT_BIND: &str = "127.0.0.1:7420";

/// The platform's folder for settings: `~/.config/hestia`, `~/Library/Application Support/hestia` or
/// `%APPDATA%\hestia`.
#[must_use]
pub fn config_dir() -> Option<PathBuf> {
    let base = if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        home().map(|home| home.join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| home().map(|home| home.join(".config")))
    };
    base.map(|base| base.join(APP_FOLDER))
}

/// The platform's folder for data: `~/.local/share/hestia`, `~/Library/Application Support/hestia` or
/// `%LOCALAPPDATA%\hestia`.
#[must_use]
pub fn data_dir() -> Option<PathBuf> {
    let base = if cfg!(target_os = "windows") {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        home().map(|home| home.join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| home().map(|home| home.join(".local/share")))
    };
    base.map(|base| base.join(APP_FOLDER))
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// The config an installed daemon uses: the one in the config folder, written with safe defaults when missing.
///
/// # Errors
/// When the platform has no home folder, or the file cannot be written.
pub fn default_config() -> Result<PathBuf, DaemonError> {
    let missing = || DaemonError::Invalid("there is no home folder to keep the config in. Pass --config with the path to your config.toml.".to_owned());
    let path = config_dir().ok_or_else(missing)?.join(CONFIG_FILE);
    if path.exists() {
        return Ok(path);
    }
    let storage = data_dir().ok_or_else(missing)?.join(STORAGE_FOLDER);
    write_default(&path, &storage)?;
    tracing::info!(path = %path.display(), "wrote a default config");
    Ok(path)
}

/// The text of a first config: loopback only, storage in the data folder, no devices (they are added in the app).
fn default_text(storage: &Path) -> String {
    let dir = toml::Value::String(storage.display().to_string());
    format!("# Written by controllerd on first start. Every setting is in config.example.toml.\n\n[api]\nbind = \"{DEFAULT_BIND}\"\n\n[storage]\ndir = {dir}\n")
}

fn write_default(path: &Path, storage: &Path) -> Result<(), DaemonError> {
    let failed = |source| DaemonError::Storage { path: path.to_owned(), source };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(failed)?;
    }
    std::fs::write(path, default_text(storage)).map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    #[test]
    fn the_default_config_loads_and_keeps_its_storage_path() -> Result<(), DaemonError> {
        let folder = std::env::temp_dir().join(format!("hestia-paths-{}", std::process::id()));
        let storage = folder.join("data \"quoted\"");
        let path = folder.join(CONFIG_FILE);
        write_default(&path, &storage)?;
        let config = Config::load(&path)?;
        assert_eq!(config.storage.dir, storage);
        assert_eq!(config.api.bind.to_string(), DEFAULT_BIND);
        assert!(config.providers.is_empty());
        std::fs::remove_dir_all(&folder).map_err(|source| DaemonError::Storage { path: folder.clone(), source })?;
        Ok(())
    }
}
