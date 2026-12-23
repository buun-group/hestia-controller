//! controllerd: the headless half of Hestia. Polls every configured provider, keeps inventory, metric history and the
//! audit log, and serves the API the desktop client (and later a CLI or web client) talks to. Credentials live here
//! and nowhere else.

mod admin;
mod agents;
mod alerts;
mod api;
mod approvals;
mod audit;
mod channels;
mod config;
mod connections;
mod credentials;
mod dashboards;
mod download;
mod error;
mod fleet;
mod gateway;
#[cfg(test)]
mod guards;
mod history;
mod hosts;
mod icons;
mod import;
mod linked;
mod manifest;
mod mcp;
mod monitor;
mod notify;
mod paths;
mod poller;
mod quick;
mod registry;
mod reporters;
mod reveal;
mod run;
mod saved;
mod seal;
mod secrets;
mod service;
mod shells;
mod steps;
mod store;
mod terminal;
mod token;
mod tools;
mod updates;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use clap::Parser;
use tokio::sync::{Notify, RwLock};
use tracing_subscriber::EnvFilter;

use crate::config::Config;
use crate::error::DaemonError;
use crate::token::TokenSource;

/// The log filter when `RUST_LOG` is unset.
const DEFAULT_LOG: &str = "info,hestia_daemon=debug";

/// The Hestia controller daemon.
#[derive(Parser)]
#[command(name = "controllerd", version, about)]
struct Args {
    /// The config file. Without it, the one in the platform's config folder, made on first start.
    #[arg(long, env = "HESTIA_CONFIG")]
    config: Option<PathBuf>,
    /// Runs controllerd now and at every login, as this user, with the default config, then exits.
    #[arg(long, conflicts_with = "uninstall_service")]
    install_service: bool,
    /// Stops the login service and removes it, then exits.
    #[arg(long)]
    uninstall_service: bool,
    /// Forgets the reveal code, so a new one can be set in Settings, then exits. Run it with the daemon stopped.
    #[arg(long)]
    forget_reveal_code: bool,
}

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt().with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(DEFAULT_LOG))).init();
    let args = Args::parse();
    let done = if args.install_service {
        service::install()
    } else if args.uninstall_service {
        service::uninstall()
    } else {
        serve(args).await
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error}");
            ExitCode::FAILURE
        }
    }
}

async fn serve(args: Args) -> Result<(), DaemonError> {
    let path = match args.config {
        Some(path) => path,
        None => paths::default_config()?,
    };
    let config = Config::load(&path)?;
    std::fs::create_dir_all(&config.storage.dir).map_err(|source| DaemonError::Storage { path: config.storage.dir.clone(), source })?;
    seal::owner_only_dir(&config.storage.dir)?;
    let (key, key_source) = seal::resolve(&config.storage.secrets_key_env, config.storage.secrets_key_file.as_deref(), &config.storage.dir)?;
    match key_source {
        seal::KeySource::Env(name) => tracing::info!(env = %name, "secrets key from the environment"),
        seal::KeySource::File(path) => tracing::info!(path = %path.display(), "secrets key from its file"),
    }

    let (token, source) = token::resolve(&config.api.token_env, &config.storage.dir)?;
    match source {
        TokenSource::Env(name) => tracing::info!(env = %name, "API token from the environment"),
        TokenSource::File(path) => tracing::info!(path = %path.display(), "API token from the generated file"),
    }

    let store = store::Store::open(&config.storage.dir)?;
    let secrets = secrets::Secrets::open(&config.storage.dir, key)?;
    if args.forget_reveal_code {
        secrets.remove(reveal::CODE_ID)?;
        tracing::info!("reveal code forgotten; set a new one in Settings");
        return Ok(());
    }
    let mut providers = config.providers.iter().map(|(id, provider)| registry::from_config(id, provider)).collect::<Result<Vec<_>, _>>()?;
    let configured: Vec<String> = config.providers.keys().cloned().collect();
    providers.extend(connections::restore(&store, &secrets, &configured)?);
    let registry = registry::Registry::new(providers);
    let snapshot = Arc::new(RwLock::new(hestia_proto::Snapshot::default()));
    let nudge = Arc::new(Notify::new());
    let interval = Duration::from_secs(config.poll.interval_seconds);

    tokio::spawn(poller::run(registry.clone(), store.clone(), secrets.clone(), Arc::clone(&snapshot), interval, Arc::clone(&nudge)));

    let latest = updates::Latest::default();
    if config.updates.check {
        tokio::spawn(updates::run(Arc::clone(&latest)));
    }

    let mcp_endpoint = format!("http://{}{}", config.api.bind, hestia_proto::routes::MCP);
    let count = registry.current().len();
    let reporter = match &config.reporters {
        Some(reporters) => Some(std::sync::Arc::new(reporters::start(reporters.bind, reporters.address.clone(), store.clone(), secrets.clone()).await?)),
        None => None,
    };
    let state = api::AppState {
        snapshot,
        providers: registry,
        store,
        token: token.into(),
        nudge,
        mcp_endpoint: mcp_endpoint.into(),
        secrets,
        configured: config.connections().into(),
        own_variables: config.own_variables().into(),
        latest,
        made: shells::Made::default(),
        reveal: reveal::Guard::default(),
        github: fleet::github::Github::new(config.github.client_id.clone()),
        reporter,
        gateway: gateway::Gateway::default(),
    };
    gateway::boot(&state, config.gateway.as_ref());
    tokio::spawn(fleet::watch::follow(state.clone()));
    let listener = tokio::net::TcpListener::bind(config.api.bind).await.map_err(|source| DaemonError::Listen { addr: config.api.bind, source })?;
    tracing::info!(addr = %config.api.bind, providers = count, "controllerd listening");

    axum::serve(listener, api::router(state))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
            tracing::info!("shutting down");
        })
        .await
        .map_err(|source| DaemonError::Listen { addr: config.api.bind, source })
}
