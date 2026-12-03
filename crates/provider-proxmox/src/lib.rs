//! Proxmox VE, through its REST API with an API token. Shows every node, VM, container, template and storage in the
//! cluster, with CPU, memory, uptime and space used, and starts, shuts down, reboots and force-stops guests.
//!
//! One call to `/cluster/resources` answers a whole poll; it is kept for a moment so the metrics and actions asked
//! for straight after the inventory reuse it.

mod map;

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use hestia_core::{Action, ActionResult, ActionSpec, Inventory, Metric, Provider, ProviderError, ProviderInfo, ProviderKind, Resource, ResourceId, Result};
use hestia_net::{Client, NetError, Trust};
use serde::Deserialize;

pub use map::Entry;

/// The adapter's name in `config.toml` and the API.
pub const ADAPTER: &str = "proxmox";
/// Where the cluster's resources are listed.
const RESOURCES: &str = "/api2/json/cluster/resources";
/// The API's root, before a node path.
const API_ROOT: &str = "/api2/json/";
/// How long one `/cluster/resources` answer is reused.
const CACHE_FOR: Duration = Duration::from_secs(2);
/// The guest power actions Proxmox accepts at `status/<action>`.
const POWER_ACTIONS: [&str; 5] = ["start", "shutdown", "reboot", "stop", "resume"];

/// What the adapter needs to connect.
pub struct Settings {
    /// The provider id.
    pub id: String,
    /// The words the UI shows for it.
    pub label: String,
    /// The API address, such as `https://pve.lan:8006`.
    pub url: String,
    /// The API token's id, such as `hestia@pve!controller`.
    pub token_id: String,
    /// The API token's secret.
    pub secret: String,
    /// The certificate to accept, shared with the caller so it can read what the cluster showed.
    pub trust: Arc<Trust>,
}

#[derive(Deserialize)]
struct Answer<T> {
    data: T,
}

/// A Proxmox VE cluster or single node.
pub struct ProxmoxProvider {
    info: ProviderInfo,
    client: Client,
    cache: Mutex<Option<(Instant, Arc<Vec<Entry>>)>>,
}

impl ProxmoxProvider {
    /// A provider for the cluster `settings` names.
    ///
    /// # Errors
    /// When the address or token id cannot be used.
    pub fn new(settings: Settings) -> Result<Self> {
        let unusable = |reason: String| ProviderError::Unreachable { provider: settings.id.clone(), reason };
        if !settings.token_id.contains('@') || !settings.token_id.contains('!') {
            return Err(unusable(format!("the token id {:?} should look like user@realm!name, such as hestia@pve!controller", settings.token_id)));
        }
        let client = Client::new(&settings.url, Arc::clone(&settings.trust))
            .map_err(|error| unusable(error.to_string()))?
            .header("Authorization", &format!("PVEAPIToken={}={}", settings.token_id, settings.secret));
        let info =
            ProviderInfo { id: settings.id, kind: ProviderKind::Compute, label: settings.label, adapter: ADAPTER.to_owned(), brand: Some(ADAPTER.to_owned()) };
        Ok(Self { info, client, cache: Mutex::new(None) })
    }

    async fn call(&self, work: impl FnOnce(Client) -> std::result::Result<serde_json::Value, NetError> + Send + 'static) -> Result<serde_json::Value> {
        let client = self.client.clone();
        let provider = self.info.id.clone();
        match tokio::task::spawn_blocking(move || work(client)).await {
            Ok(Ok(value)) => Ok(value),
            Ok(Err(NetError::Unauthorized(_))) => Err(ProviderError::Unauthorized { provider }),
            Ok(Err(error @ (NetError::Status { .. } | NetError::Unreadable(_)))) => Err(ProviderError::Protocol { provider, reason: error.to_string() }),
            Ok(Err(error)) => Err(ProviderError::Unreachable { provider, reason: error.to_string() }),
            Err(error) => Err(ProviderError::Protocol { provider, reason: error.to_string() }),
        }
    }

    async fn fetch(&self) -> Result<Arc<Vec<Entry>>> {
        let value = self.call(|client| client.get(RESOURCES)).await?;
        let answer: Answer<Vec<Entry>> =
            serde_json::from_value(value).map_err(|error| ProviderError::Protocol { provider: self.info.id.clone(), reason: error.to_string() })?;
        let entries = Arc::new(answer.data);
        *self.cache.lock().unwrap_or_else(PoisonError::into_inner) = Some((Instant::now(), Arc::clone(&entries)));
        Ok(entries)
    }

    async fn recent(&self) -> Result<Arc<Vec<Entry>>> {
        let cached = self.cache.lock().unwrap_or_else(PoisonError::into_inner).clone();
        match cached {
            Some((at, entries)) if at.elapsed() < CACHE_FOR => Ok(entries),
            _ => self.fetch().await,
        }
    }

    async fn entry(&self, resource: &ResourceId) -> Result<Entry> {
        let local = resource.as_str().strip_prefix(&format!("{}{}", self.info.id, ResourceId::SEPARATOR)).unwrap_or_default();
        self.recent().await?.iter().find(|entry| entry.id == local).cloned().ok_or_else(|| ProviderError::UnknownResource(resource.clone()))
    }
}

#[async_trait]
impl Provider for ProxmoxProvider {
    fn info(&self) -> ProviderInfo {
        self.info.clone()
    }

    async fn discover(&self) -> Result<Vec<Resource>> {
        let entries = self.fetch().await?;
        Ok(map::resources(&self.info.id, &entries).into_iter().filter(|resource| resource.parent.is_none()).collect())
    }

    async fn inventory(&self) -> Result<Inventory> {
        let entries = self.fetch().await?;
        Ok(Inventory { resources: map::resources(&self.info.id, &entries) })
    }

    async fn metrics(&self) -> Result<Vec<Metric>> {
        Ok(map::metrics(&self.info.id, &self.recent().await?))
    }

    async fn actions(&self, resource: &ResourceId) -> Result<Vec<ActionSpec>> {
        Ok(map::actions(&self.entry(resource).await?))
    }

    async fn execute(&self, action: Action) -> Result<ActionResult> {
        let entry = self.entry(&action.resource).await?;
        let unknown = || ProviderError::UnknownAction { resource: action.resource.clone(), action: action.action.clone() };
        let offered = map::actions(&entry).iter().any(|spec| spec.id == action.action);
        let verb = POWER_ACTIONS.iter().find(|verb| **verb == action.action.0).filter(|_| offered).ok_or_else(unknown)?;
        let path = entry.guest_path().ok_or_else(unknown)?;
        let route = format!("{API_ROOT}{path}/status/{verb}");
        self.call(move |client| client.post(&route, &[])).await?;
        *self.cache.lock().unwrap_or_else(PoisonError::into_inner) = None;
        let name = entry.name.clone().unwrap_or_else(|| entry.id.clone());
        Ok(ActionResult { ok: true, message: format!("Proxmox accepted {verb} for {name}; it runs as a task on {}.", entry.node.unwrap_or_default()) })
    }
}
