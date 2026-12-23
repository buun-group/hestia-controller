//! `config.toml`: every environment specific lives here, never in code. Secrets are never in the file: it names the
//! environment variable that holds each one.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::DaemonError;

/// The environment variable the API token is read from when the config names none.
const DEFAULT_TOKEN_ENV: &str = "HESTIA_API_TOKEN";
/// The variable holding the gateway's daemon token when `[gateway]` names none.
const DEFAULT_GATEWAY_TOKEN_ENV: &str = "HESTIA_GATEWAY_TOKEN";
/// The variable holding the gateway's client token when `[gateway]` names none.
const DEFAULT_GATEWAY_CLIENT_TOKEN_ENV: &str = "HESTIA_GATEWAY_CLIENT_TOKEN";
/// The variable holding the secrets key when `[storage] secrets_key_env` is unset.
const DEFAULT_SECRETS_KEY_ENV: &str = "HESTIA_SECRETS_KEY";
/// How often providers are polled when the config does not say.
const DEFAULT_POLL_SECONDS: u64 = 5;
/// The fewest seconds between polls, so a typo cannot hammer a device.
const MIN_POLL_SECONDS: u64 = 1;

/// The whole file.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Where and how the API listens.
    pub api: ApiConfig,
    /// Where the daemon keeps its database and generated token.
    pub storage: StorageConfig,
    /// How often providers are polled.
    #[serde(default)]
    pub poll: PollConfig,
    /// Whether the daemon asks GitHub for a newer release.
    #[serde(default)]
    pub updates: UpdatesConfig,
    /// Signing in to GitHub for compute agents.
    #[serde(default)]
    pub github: GithubConfig,
    /// The reporter port, for machines that send their own readings; off when absent.
    #[serde(default)]
    pub reporters: Option<ReportersConfig>,
    /// The Hestia Gateway the daemon dials out to, for apps and reporters elsewhere; off when absent.
    #[serde(default)]
    pub gateway: Option<GatewayConfig>,
    /// Every provider, by id. The id prefixes its resources' ids, so never rename one that holds history.
    #[serde(default)]
    pub providers: BTreeMap<String, ProviderConfig>,
}

/// The `[api]` table.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApiConfig {
    /// The address to listen on, such as `127.0.0.1:7420`.
    pub bind: SocketAddr,
    /// The environment variable holding the API token. When it is unset the daemon generates one into the storage
    /// directory, for a client on the same machine.
    #[serde(default = "default_token_env")]
    pub token_env: String,
}

/// The `[gateway]` table: the self-deployed relay (`infra/gateway`) the daemon dials out to.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GatewayConfig {
    /// The gateway's address, such as `wss://hestia-gateway.you.workers.dev`.
    pub url: String,
    /// The environment variable holding the gateway's daemon token.
    #[serde(default = "default_gateway_token_env")]
    pub token_env: String,
    /// The environment variable holding the gateway's client token, which installs give to reporters.
    #[serde(default = "default_gateway_client_token_env")]
    pub client_token_env: String,
}

fn default_gateway_token_env() -> String {
    DEFAULT_GATEWAY_TOKEN_ENV.to_owned()
}

fn default_gateway_client_token_env() -> String {
    DEFAULT_GATEWAY_CLIENT_TOKEN_ENV.to_owned()
}

/// The `[reporters]` table.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportersConfig {
    /// Where the reporter port listens, such as `0.0.0.0:7421`. It answers only HTTPS, and only reports.
    pub bind: SocketAddr,
    /// The address other machines reach this one at, such as `192.168.1.10` or `hestia.lan`, for installs the daemon
    /// runs itself. Left out, the daemon uses its own address on the route to each machine.
    #[serde(default)]
    pub address: Option<String>,
}

/// The `[storage]` table.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StorageConfig {
    /// The directory for `hestia.db` and the generated token, relative to the working directory.
    pub dir: PathBuf,
    /// The environment variable holding the key that seals `secrets.json`, as 64 hex characters.
    #[serde(default = "default_secrets_key_env")]
    pub secrets_key_env: String,
    /// Where the daemon keeps the secrets key when that variable is unset; outside `dir`. Defaults to
    /// `~/.config/hestia/secrets.key`.
    pub secrets_key_file: Option<PathBuf>,
}

/// The `[poll]` table.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PollConfig {
    /// Seconds between polls.
    pub interval_seconds: u64,
}

impl Default for PollConfig {
    fn default() -> Self {
        Self { interval_seconds: DEFAULT_POLL_SECONDS }
    }
}

/// The `[github]` table.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GithubConfig {
    /// The client id of a GitHub OAuth app with device flow on, for Sign in with GitHub. Public, not a secret. The
    /// environment variable `HESTIA_GITHUB_CLIENT_ID` overrides it.
    pub client_id: Option<String>,
}

/// The `[updates]` table.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdatesConfig {
    /// Ask GitHub twice a day for a newer release, so the app can offer it. On unless set to false.
    #[serde(default = "yes")]
    pub check: bool,
}

impl Default for UpdatesConfig {
    fn default() -> Self {
        Self { check: true }
    }
}

const fn yes() -> bool {
    true
}

/// One `[providers.<id>]` table.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderConfig {
    /// The adapter: `mock`, `unifi`, `proxmox`, `kubernetes` or `github` today; `synology` and `vsphere` as they land.
    pub adapter: String,
    /// The words the UI shows for it.
    pub label: String,
    /// For `mock`: which part of the lab it plays, `network`, `storage` or `compute`.
    pub profile: Option<String>,
    /// For a real device: its address, such as `https://pve.lan:8006`.
    pub url: Option<String>,
    /// For a real device: the account it signs in as, such as a Proxmox token id.
    pub account: Option<String>,
    /// For a real device: the environment variable holding its key. The key itself is never in this file.
    pub secret_env: Option<String>,
    /// For a real device over HTTPS: the SHA-256 of the certificate to trust, as `openssl x509 -fingerprint -sha256`
    /// prints it.
    pub fingerprint: Option<String>,
}

fn default_token_env() -> String {
    DEFAULT_TOKEN_ENV.to_owned()
}

fn default_secrets_key_env() -> String {
    DEFAULT_SECRETS_KEY_ENV.to_owned()
}

impl Config {
    /// Reads and checks the file at `path`.
    ///
    /// # Errors
    /// When the file cannot be read, is not valid TOML of this shape, or asks for something unsafe.
    pub fn load(path: &Path) -> Result<Self, DaemonError> {
        let text = std::fs::read_to_string(path).map_err(|source| DaemonError::ConfigRead { path: path.to_owned(), source })?;
        let config: Self = toml::from_str(&text).map_err(|source| DaemonError::ConfigParse { path: path.to_owned(), reason: source.to_string() })?;
        config.check()?;
        Ok(config)
    }

    /// The environment variables that hold Hestia's own keys: the ones this file names and their defaults. A manifest may
    /// not name one as a connection's key, or the key would be sent to that connection's address.
    pub fn own_variables(&self) -> Vec<String> {
        let defaults = [DEFAULT_TOKEN_ENV, DEFAULT_SECRETS_KEY_ENV, DEFAULT_GATEWAY_TOKEN_ENV, DEFAULT_GATEWAY_CLIENT_TOKEN_ENV];
        let mut names: Vec<String> = defaults.into_iter().map(str::to_owned).collect();
        names.extend([self.api.token_env.clone(), self.storage.secrets_key_env.clone()]);
        names.extend(self.gateway.iter().flat_map(|gateway| [gateway.token_env.clone(), gateway.client_token_env.clone()]));
        names
    }

    /// Every provider table as a connection, without its key, for the connections list.
    pub fn connections(&self) -> Vec<hestia_proto::ConnectionInfo> {
        self.providers
            .iter()
            .map(|(id, provider)| hestia_proto::ConnectionInfo {
                id: id.clone(),
                adapter: provider.adapter.clone(),
                label: provider.label.clone(),
                url: provider.url.clone(),
                account: provider.account.clone(),
                fingerprint: provider.fingerprint.as_deref().and_then(hestia_net::normalise),
                source: hestia_proto::ConnectionSource::Config,
                created_at: 0,
                icon: None,
                via: None,
            })
            .collect()
    }

    fn check(&self) -> Result<(), DaemonError> {
        // TLS is not wired yet, so the API may only listen where nothing else on the network can reach it.
        if !self.api.bind.ip().is_loopback() {
            return Err(DaemonError::Unsafe(format!(
                "api.bind is {}, which other machines can reach, and TLS is not configured yet. Bind to 127.0.0.1 until TLS lands (docs/security.md).",
                self.api.bind
            )));
        }
        if self.poll.interval_seconds < MIN_POLL_SECONDS {
            return Err(DaemonError::Unsafe(format!("poll.interval_seconds must be at least {MIN_POLL_SECONDS}.")));
        }
        if self.providers.keys().any(|id| id.is_empty() || id.contains(hestia_core::ResourceId::SEPARATOR)) {
            return Err(DaemonError::Unsafe("a provider id must be non-empty and must not contain ':'.".to_owned()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Config, DaemonError> {
        let config: Config = toml::from_str(text).map_err(|source| DaemonError::ConfigParse { path: PathBuf::new(), reason: source.to_string() })?;
        config.check()?;
        Ok(config)
    }

    #[test]
    fn a_loopback_config_with_a_mock_provider_loads() -> Result<(), DaemonError> {
        let config = parse(
            "[api]\nbind = \"127.0.0.1:7420\"\n[storage]\ndir = \".hestia\"\n[providers.lab]\nadapter = \"mock\"\nlabel = \"Lab\"\nprofile = \"network\"\n",
        )?;
        assert_eq!(config.api.token_env, DEFAULT_TOKEN_ENV);
        assert_eq!(config.poll.interval_seconds, DEFAULT_POLL_SECONDS);
        assert_eq!(config.providers.len(), 1);
        Ok(())
    }

    #[test]
    fn binding_beyond_loopback_without_tls_is_refused() {
        let outcome = parse("[api]\nbind = \"0.0.0.0:7420\"\n[storage]\ndir = \".hestia\"\n");
        assert!(matches!(outcome, Err(DaemonError::Unsafe(_))));
    }

    #[test]
    fn hestias_own_variables_are_the_named_ones_and_the_defaults() -> Result<(), DaemonError> {
        let config = parse(
            "[api]\nbind = \"127.0.0.1:7420\"\ntoken_env = \"MY_TOKEN\"\n[storage]\ndir = \".hestia\"\nsecrets_key_env = \"MY_KEY\"\n[gateway]\nurl = \"wss://g.example\"\ntoken_env = \"MY_GATEWAY\"\n",
        )?;
        let names = config.own_variables();
        for name in ["MY_TOKEN", "MY_KEY", "MY_GATEWAY", "HESTIA_API_TOKEN", "HESTIA_SECRETS_KEY", "HESTIA_GATEWAY_TOKEN", "HESTIA_GATEWAY_CLIENT_TOKEN"] {
            assert!(names.iter().any(|each| each == name), "{name}");
        }
        assert!(!names.iter().any(|each| each == "HESTIA_K3S_TOKEN"), "a connection's own variable stays usable");
        Ok(())
    }

    #[test]
    fn an_unknown_key_is_refused() {
        assert!(parse("[api]\nbind = \"127.0.0.1:7420\"\npassword = \"x\"\n[storage]\ndir = \".hestia\"\n").is_err());
    }
}
