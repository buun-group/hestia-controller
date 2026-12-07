//! The reporter's settings file: where the daemon is, the fingerprint to pin, and the connection's id and key. It
//! lives in the user's own folder (`%LOCALAPPDATA%\Hestia` on Windows, `~/.config/hestia` elsewhere), readable by its
//! owner only, because it holds the key.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::ReporterError;

/// The file's name.
const FILE: &str = "reporter.toml";
/// The folder under the user's settings folder.
const FOLDER: &str = "Hestia";
/// The same folder on Linux and macOS, lower case like other tools there.
const FOLDER_UNIX: &str = "hestia";
/// How often to send when the file names no interval, in seconds.
pub const DEFAULT_INTERVAL: u64 = 15;

/// The settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// The daemon's reporter port, such as `https://192.168.1.10:7421`.
    pub daemon: String,
    /// The SHA-256 of the port's certificate, as the connection's row shows it; empty through a gateway.
    #[serde(default)]
    pub fingerprint: String,
    /// The gateway's client token, when `daemon` is a Hestia Gateway (`wss://`) rather than the reporter port.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gateway_token: Option<String>,
    /// The connection's id in Hestia.
    pub id: String,
    /// The connection's key.
    pub key: String,
    /// Seconds between reports.
    #[serde(default = "default_interval")]
    pub interval_seconds: u64,
    /// The link that lets the daemon reach this machine's own SSH server through the gateway; none while it is off.
    /// Only `hestia-reporter link`, run on this machine, turns it on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<LinkSettings>,
}

/// A link's keys and the SSH port it reaches on loopback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkSettings {
    /// This machine's private Noise key for the link, in hex. It never leaves this file.
    pub identity: String,
    /// The daemon's public Noise key, in hex: the only daemon the link answers.
    pub daemon: String,
    /// The SSH server's port on loopback.
    #[serde(default = "default_port")]
    pub port: u16,
}

fn default_interval() -> u64 {
    DEFAULT_INTERVAL
}

fn default_port() -> u16 {
    hestia_link::machine::DEFAULT_PORT
}

/// Where the file lives for this user.
///
/// # Errors
/// When the user's settings folder is unknown.
pub fn path() -> Result<PathBuf, ReporterError> {
    let folder = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(|base| PathBuf::from(base).join(FOLDER))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
            .map(|base| base.join(FOLDER_UNIX))
    };
    folder.map(|folder| folder.join(FILE)).ok_or(ReporterError::NoHome)
}

/// Reads the file.
///
/// # Errors
/// When it is missing or unreadable.
pub fn load() -> Result<Settings, ReporterError> {
    let path = path()?;
    let text = std::fs::read_to_string(&path).map_err(|source| ReporterError::Read { path: path.clone(), source })?;
    toml::from_str(&text).map_err(|error| ReporterError::Parse { path, reason: error.to_string() })
}

/// Writes the file, readable by its owner only.
///
/// # Errors
/// When it cannot be written.
pub fn save(settings: &Settings) -> Result<PathBuf, ReporterError> {
    let path = path()?;
    let write = |path: &PathBuf| -> std::io::Result<()> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let text = toml::to_string(settings).map_err(std::io::Error::other)?;
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        std::io::Write::write_all(&mut options.open(path)?, text.as_bytes())
    };
    write(&path).map_err(|source| ReporterError::Write { path: path.clone(), source })?;
    Ok(path)
}

/// Removes the file, if it is there.
///
/// # Errors
/// When it is there and cannot be removed.
pub fn remove() -> Result<(), ReporterError> {
    let path = path()?;
    match std::fs::remove_file(&path) {
        Err(source) if source.kind() != std::io::ErrorKind::NotFound => Err(ReporterError::Write { path, source }),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_interval_defaults_when_left_out() -> Result<(), toml::de::Error> {
        let settings: Settings = toml::from_str("daemon = \"https://h:7421\"\nfingerprint = \"AB\"\nid = \"win\"\nkey = \"k\"\n")?;
        assert_eq!(settings.interval_seconds, DEFAULT_INTERVAL);
        assert!(settings.gateway_token.is_none());
        Ok(())
    }

    #[test]
    fn a_gateway_needs_no_fingerprint() -> Result<(), toml::de::Error> {
        let settings: Settings = toml::from_str("daemon = \"wss://g.example\"\ngateway_token = \"t\"\nid = \"win\"\nkey = \"k\"\n")?;
        assert_eq!(settings.fingerprint, "");
        assert_eq!(settings.gateway_token.as_deref(), Some("t"));
        Ok(())
    }
}
