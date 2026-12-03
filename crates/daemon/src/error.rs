//! The daemon's own errors. Each says what to fix; `main` prints it once and exits.

use std::path::PathBuf;

use thiserror::Error;

/// What can stop the daemon starting or serving.
#[derive(Debug, Error)]
pub enum DaemonError {
    /// The config file could not be read.
    #[error("cannot read {path}: {source}. Pass --config with the path to your config.toml (copy config.example.toml to start).")]
    ConfigRead {
        /// The file.
        path: PathBuf,
        /// Why.
        source: std::io::Error,
    },
    /// The config file is not valid.
    #[error("{path} is not a valid config: {reason}")]
    ConfigParse {
        /// The file.
        path: PathBuf,
        /// What is wrong.
        reason: String,
    },
    /// The config asks for something unsafe or impossible.
    #[error("{0}")]
    Unsafe(String),
    /// A provider names an adapter that does not exist.
    #[error("provider {id} names adapter {adapter:?}, which Hestia does not have. Available: {available}.")]
    UnknownAdapter {
        /// The provider id.
        id: String,
        /// The adapter asked for.
        adapter: String,
        /// The adapters there are.
        available: String,
    },
    /// The storage directory or token file could not be written.
    #[error("cannot use {path}: {source}. Check storage.dir in config.toml and its permissions.")]
    Storage {
        /// The path.
        path: PathBuf,
        /// Why.
        source: std::io::Error,
    },
    /// The database failed.
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
    /// The API could not listen.
    #[error("cannot listen on {addr}: {source}. Another controllerd may be running; stop it or change api.bind.")]
    Listen {
        /// The address.
        addr: std::net::SocketAddr,
        /// Why.
        source: std::io::Error,
    },
    /// A request asked for something that cannot be: a blank name, an unknown id.
    #[error("{0}")]
    Invalid(String),
    /// The system's random source failed while making a token.
    #[error("cannot generate an API token: {0}")]
    Random(String),
}
