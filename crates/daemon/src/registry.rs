//! The one place that knows which adapters exist: a new adapter crate is added here and nowhere else in the daemon.
//! Builds providers from `config.toml` and from connections added in the app, and holds the live list, which changes
//! when the owner adds or removes a connection.

use std::sync::{Arc, PoisonError, RwLock};

use hestia_core::Provider;
use hestia_net::{Pin, Trust};
use hestia_provider_github::GithubProvider;
use hestia_provider_host::HostProvider;
use hestia_provider_kubernetes::KubernetesProvider;
use hestia_provider_mock::{MockProvider, Profile};
use hestia_provider_proxmox::ProxmoxProvider;
use hestia_provider_unifi::UnifiProvider;

use crate::config::ProviderConfig;
use crate::error::DaemonError;
use crate::reporters;

mod specs;
mod through;

pub use specs::specs;
pub use through::open as tunnel;

/// The adapters this build has.
const ADAPTERS: [&str; 8] = [
    "mock",
    hestia_provider_unifi::ADAPTER,
    hestia_provider_proxmox::ADAPTER,
    hestia_provider_kubernetes::ADAPTER,
    hestia_provider_github::ADAPTER,
    hestia_provider_host::ADAPTER,
    hestia_provider_host::WINDOWS_ADAPTER,
    hestia_provider_host::REPORTER_ADAPTER,
];
/// Adapters that talk to a public cloud API, whose certificate a public authority vouches for, so none is pinned.
const PUBLIC: [&str; 1] = [hestia_provider_github::ADAPTER];

/// True when this build has `adapter`.
pub fn known(adapter: &str) -> bool {
    ADAPTERS.contains(&adapter)
}

/// Every adapter this build has, for an error.
pub fn names() -> String {
    ADAPTERS.join(", ")
}

/// The address an adapter uses when a connection gives none: GitHub's API.
pub fn default_url(adapter: &str) -> Option<String> {
    (adapter == hestia_provider_github::ADAPTER).then(|| hestia_provider_github::API.to_owned())
}

/// True when `adapter` pins its device's certificate, so adding it needs a trusted fingerprint.
pub fn pins(adapter: &str) -> bool {
    !PUBLIC.contains(&adapter)
}

/// True when adding a connection to `url` with `adapter` needs a trusted fingerprint first: a pinned adapter over
/// HTTPS (its certificate) or SSH (its host key), but not the machine the daemon runs on. Asked the other way round, so
/// an address spelled in a way not thought of here (`HTTPS://`) needs one too: only plain HTTP, which the client allows
/// to this machine alone, this machine itself and a machine that reports in have nothing to pin.
pub fn needs_pin(adapter: &str, url: &str) -> bool {
    let url = url.trim();
    let plain = url.split_once("://").is_some_and(|(scheme, _)| scheme.eq_ignore_ascii_case("http"));
    pins(adapter) && adapter != hestia_provider_host::REPORTER_ADAPTER && !plain && !hestia_provider_host::is_local(url)
}

/// What applying `object` through a connection of `adapter` would do, before that connection exists to ask.
pub fn review(adapter: &str, object: &serde_json::Value) -> Vec<hestia_core::Effect> {
    if adapter == hestia_provider_kubernetes::ADAPTER {
        return hestia_provider_kubernetes::review(object);
    }
    vec![hestia_core::Effect::risk("Unknown", "Hestia cannot read what this does. Read the manifest before applying it.")]
}

/// A fingerprint as written in config or a manifest, in Hestia's hex: a certificate's in any hex spelling, or an SSH
/// host key as `ssh-keygen -lf` prints it (`SHA256:...`).
pub fn read_fingerprint(text: &str) -> Option<String> {
    hestia_net::normalise(text).or_else(|| hestia_provider_host::host_key_hex(text))
}

/// True when a connection needs a key or password: every one but the machine the daemon runs on.
pub fn needs_secret(adapter: &str, url: &str) -> bool {
    !([hestia_provider_host::ADAPTER, hestia_provider_host::WINDOWS_ADAPTER].contains(&adapter) && hestia_provider_host::is_local(url))
}

/// Every provider at one moment, in order.
pub type Providers = Arc<Vec<Arc<dyn Provider>>>;

/// The live list of providers, cheap to clone. Readers take a snapshot, so a poll or an action is never cut short by
/// a connection being added.
#[derive(Clone)]
pub struct Registry(Arc<RwLock<Providers>>);

impl Registry {
    /// A registry holding `providers`.
    pub fn new(providers: Vec<Arc<dyn Provider>>) -> Self {
        Self(Arc::new(RwLock::new(Arc::new(providers))))
    }

    /// Every provider now.
    pub fn current(&self) -> Providers {
        Arc::clone(&self.0.read().unwrap_or_else(PoisonError::into_inner))
    }

    /// The provider with id `provider_id`.
    pub fn owner(&self, provider_id: &str) -> Option<Arc<dyn Provider>> {
        self.current().iter().find(|provider| provider.info().id == provider_id).cloned()
    }

    /// Adds a provider, or replaces the one with its id.
    pub fn put(&self, provider: Arc<dyn Provider>) {
        let mut guard = self.0.write().unwrap_or_else(PoisonError::into_inner);
        let id = provider.info().id;
        let mut next: Vec<_> = guard.iter().filter(|existing| existing.info().id != id).cloned().collect();
        next.push(provider);
        *guard = Arc::new(next);
    }

    /// Removes the provider with id `provider_id`; answers whether there was one.
    pub fn remove(&self, provider_id: &str) -> bool {
        let mut guard = self.0.write().unwrap_or_else(PoisonError::into_inner);
        let before = guard.len();
        let next: Vec<_> = guard.iter().filter(|existing| existing.info().id != provider_id).cloned().collect();
        let removed = next.len() != before;
        *guard = Arc::new(next);
        removed
    }
}

/// What it takes to connect a real device, from either the config or the app.
pub struct Device<'a> {
    /// The provider id.
    pub id: &'a str,
    /// The adapter.
    pub adapter: &'a str,
    /// The words the UI shows.
    pub label: &'a str,
    /// The address.
    pub url: &'a str,
    /// The account, when the adapter takes one.
    pub account: Option<&'a str>,
    /// The key or password.
    pub secret: &'a str,
    /// The certificate to accept, shared so the caller can read what the device showed.
    pub trust: Arc<Trust>,
}

/// Connects a real device, through a tunnel over `via` when it is given, for a device only that machine can see.
///
/// # Errors
/// As [`connect`], and when the tunnel cannot open.
pub fn connect_through(device: Device<'_>, via: Option<hestia_ssh::Target>) -> Result<Arc<dyn Provider>, DaemonError> {
    let Some(via) = via else { return connect(device) };
    let (tunnel, url) = through::open(device.url, via)?;
    let provider = connect(Device { url: &url, ..device })?;
    Ok(through::keep(provider, tunnel))
}

/// Connects a real device.
///
/// # Errors
/// When the adapter is unknown or cannot connect from the app, or its settings are unusable.
pub fn connect(device: Device<'_>) -> Result<Arc<dyn Provider>, DaemonError> {
    match device.adapter {
        hestia_provider_unifi::ADAPTER => {
            let settings = hestia_provider_unifi::Settings {
                id: device.id.to_owned(),
                label: device.label.to_owned(),
                url: device.url.to_owned(),
                key: device.secret.trim().to_owned(),
                site: device.account.map(str::to_owned),
                trust: device.trust,
            };
            Ok(Arc::new(UnifiProvider::new(settings).map_err(|error| DaemonError::Invalid(error.to_string()))?))
        }
        hestia_provider_proxmox::ADAPTER => {
            let token_id = device
                .account
                .filter(|account| !account.trim().is_empty())
                .ok_or_else(|| DaemonError::Invalid("Proxmox needs the API token ID.".to_owned()))?;
            let settings = hestia_provider_proxmox::Settings {
                id: device.id.to_owned(),
                label: device.label.to_owned(),
                url: device.url.to_owned(),
                token_id: token_id.trim().to_owned(),
                secret: device.secret.trim().to_owned(),
                trust: device.trust,
            };
            Ok(Arc::new(ProxmoxProvider::new(settings).map_err(|error| DaemonError::Invalid(error.to_string()))?))
        }
        hestia_provider_kubernetes::ADAPTER => {
            let settings = hestia_provider_kubernetes::Settings {
                id: device.id.to_owned(),
                label: device.label.to_owned(),
                url: device.url.to_owned(),
                token: device.secret.trim().to_owned(),
                trust: device.trust,
            };
            Ok(Arc::new(KubernetesProvider::new(settings).map_err(|error| DaemonError::Invalid(error.to_string()))?))
        }
        hestia_provider_github::ADAPTER => {
            let scope = device
                .account
                .filter(|account| !account.trim().is_empty())
                .ok_or_else(|| DaemonError::Invalid("GitHub needs the organisation or repository.".to_owned()))?;
            let settings = hestia_provider_github::Settings {
                id: device.id.to_owned(),
                label: device.label.to_owned(),
                url: device.url.to_owned(),
                scope: scope.to_owned(),
                token: device.secret.trim().to_owned(),
            };
            Ok(Arc::new(GithubProvider::new(settings).map_err(|error| DaemonError::Invalid(error.to_string()))?))
        }
        hestia_provider_host::ADAPTER | hestia_provider_host::WINDOWS_ADAPTER | hestia_provider_host::REPORTER_ADAPTER => {
            if device.adapter == hestia_provider_host::REPORTER_ADAPTER {
                reporters::check_key(device.secret)?;
            }
            let settings = hestia_provider_host::Settings {
                id: device.id.to_owned(),
                label: device.label.to_owned(),
                url: device.url.to_owned(),
                user: device.account.map(str::to_owned),
                secret: device.secret.to_owned(),
                trust: device.trust,
                windows: device.adapter == hestia_provider_host::WINDOWS_ADAPTER,
                pushed: device.adapter == hestia_provider_host::REPORTER_ADAPTER,
            };
            Ok(Arc::new(HostProvider::new(settings).map_err(|error| DaemonError::Invalid(error.to_string()))?))
        }
        other => Err(DaemonError::UnknownAdapter { id: device.id.to_owned(), adapter: other.to_owned(), available: ADAPTERS.join(", ") }),
    }
}

/// Builds the provider one `[providers.<id>]` table describes.
///
/// # Errors
/// When it names an adapter this build lacks, or misses a setting the adapter needs.
pub fn from_config(id: &str, config: &ProviderConfig) -> Result<Arc<dyn Provider>, DaemonError> {
    if config.adapter == "mock" {
        let name = config.profile.as_deref().unwrap_or_default();
        let profile =
            Profile::parse(name).ok_or_else(|| DaemonError::Unsafe(format!("providers.{id}.profile must be network, storage or compute, not {name:?}.")))?;
        return Ok(Arc::new(MockProvider::new(id, &config.label, profile)));
    }
    let missing = |key: &str| DaemonError::Unsafe(format!("providers.{id}.{key} is needed for the {} adapter (config.example.toml shows it).", config.adapter));
    let url = config.url.as_deref().ok_or_else(|| missing("url"))?;
    let secret = if needs_secret(&config.adapter, url) {
        let env = config.secret_env.as_deref().ok_or_else(|| missing("secret_env"))?;
        std::env::var(env)
            .ok()
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| DaemonError::Unsafe(format!("providers.{id}.secret_env names {env}, which is not set. Set it before starting controllerd.")))?
    } else {
        String::new()
    };
    let pin = if needs_pin(&config.adapter, url) {
        let text = config.fingerprint.as_deref().ok_or_else(|| missing("fingerprint"))?;
        Pin::Exactly(read_fingerprint(text).ok_or_else(|| DaemonError::Unsafe(format!("providers.{id}.fingerprint is not a SHA-256 fingerprint.")))?)
    } else {
        Pin::Learn
    };
    connect(Device { id, adapter: &config.adapter, label: &config.label, url, account: config.account.as_deref(), secret: &secret, trust: Trust::new(pin) })
        .map_err(|error| match error {
            DaemonError::Invalid(reason) => DaemonError::Unsafe(format!("providers.{id}: {reason}")),
            other => other,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_pinned_however_it_is_spelled() {
        for url in ["https://k3s.lan:6443", "HTTPS://k3s.lan:6443", " Https://k3s.lan", "hTTps://192.0.2.1"] {
            assert!(needs_pin(hestia_provider_kubernetes::ADAPTER, url), "{url}");
        }
        assert!(needs_pin(hestia_provider_host::ADAPTER, "ssh://runner.lan") && needs_pin(hestia_provider_host::ADAPTER, "SSH://runner.lan"));
        assert!(!needs_pin(hestia_provider_host::ADAPTER, "local"));
        assert!(!needs_pin(hestia_provider_kubernetes::ADAPTER, "http://127.0.0.1:8001"));
        assert!(!needs_pin(hestia_provider_host::REPORTER_ADAPTER, "reporter://desk"));
        assert!(!needs_pin(hestia_provider_github::ADAPTER, hestia_provider_github::API));
    }
}
