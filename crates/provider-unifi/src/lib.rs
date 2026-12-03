//! UniFi Network, through the console's official local integration API with an API key (Network 9 and later). Shows
//! the gateway, its networks, every switch and access point with their ports, the clients on each, CPU, memory and
//! WAN traffic; restarts a device and power-cycles a port's power over Ethernet.
//!
//! A poll reads the site's devices, then each device's ports and latest readings, then its clients. It is kept for a
//! few seconds so the metrics and actions asked for straight after reuse it.

mod map;
mod shapes;

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use hestia_core::{Action, ActionResult, ActionSpec, Inventory, Metric, Provider, ProviderError, ProviderInfo, ProviderKind, Resource, ResourceId, Result};
use hestia_net::{Client, NetError, Trust};
use serde::de::DeserializeOwned;
use serde_json::json;

use map::Act;
use shapes::{Lab, Network, Page, Seen, Site, Stats};

/// The adapter's name in `config.toml` and the API.
pub const ADAPTER: &str = "unifi";
/// Where a UniFi OS console serves the Network integration API, when the address gives no path.
const INTEGRATION: &str = "/proxy/network/integration";
/// How long one poll is reused.
const CACHE_FOR: Duration = Duration::from_secs(4);
/// Items per page; the API's most.
const PAGE: usize = 200;
/// The most items read from one list, so a huge client list cannot stall a poll.
const MAX_ITEMS: usize = 5000;
/// The status a console answers for a list its Network version does not have.
const MISSING: [u16; 2] = [400, 404];

/// What the adapter needs to connect.
pub struct Settings {
    /// The provider id.
    pub id: String,
    /// The words the UI shows for it.
    pub label: String,
    /// The console's address, such as `https://192.168.1.1`. A path, such as a self-hosted Network app's
    /// `https://unifi.lan:8443/integration`, is used as it is.
    pub url: String,
    /// The API key, from the Network app's Settings, Control Plane, Integrations.
    pub key: String,
    /// The site's name, such as `Default`; the first site when empty.
    pub site: Option<String>,
    /// The certificate to accept, shared with the caller so it can read what the console showed.
    pub trust: Arc<Trust>,
}

/// One UniFi site.
pub struct UnifiProvider {
    info: ProviderInfo,
    client: Client,
    wanted: Option<String>,
    site: Mutex<Option<String>>,
    cache: Mutex<Option<(Instant, Arc<Lab>)>>,
}

/// The address to call: the integration path is added when the address has none.
fn base(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/');
    let after_scheme = trimmed.split_once("://").map_or(trimmed, |(_, rest)| rest);
    if after_scheme.contains('/') { trimmed.to_owned() } else { format!("{trimmed}{INTEGRATION}") }
}

fn read<T: DeserializeOwned>(value: serde_json::Value) -> std::result::Result<T, NetError> {
    serde_json::from_value(value).map_err(|error| NetError::Unreadable(error.to_string()))
}

/// Every item of a paged list.
fn all<T: DeserializeOwned>(client: &Client, path: &str) -> std::result::Result<Vec<T>, NetError> {
    let mut items = Vec::new();
    loop {
        let page: Page<T> = read(client.get(&format!("{path}?offset={}&limit={PAGE}", items.len()))?)?;
        let got = page.data.len();
        items.extend(page.data);
        if got == 0 || items.len() >= page.total_count || items.len() >= MAX_ITEMS {
            return Ok(items);
        }
    }
}

/// The id of the site named `wanted`, or the first.
fn site_id(client: &Client, wanted: Option<&str>) -> std::result::Result<String, NetError> {
    let sites: Vec<Site> = all(client, "/v1/sites")?;
    let matches = |site: &&Site| {
        wanted.is_none_or(|wanted| [&site.name, &site.internal_reference].into_iter().flatten().any(|name| name.eq_ignore_ascii_case(wanted.trim())))
    };
    sites.iter().find(matches).map(|site| site.id.clone()).ok_or_else(|| {
        let names: Vec<&str> = sites.iter().filter_map(|site| site.name.as_deref()).collect();
        NetError::Unreadable(format!("the console has no site {:?}. Its sites are: {}.", wanted.unwrap_or_default(), names.join(", ")))
    })
}

/// One poll of the site.
fn poll(client: &Client, site: &str) -> std::result::Result<Lab, NetError> {
    let root = format!("/v1/sites/{site}");
    let listed: Vec<shapes::Device> = all(client, &format!("{root}/devices"))?;
    let mut devices = Vec::with_capacity(listed.len());
    for summary in listed {
        let path = format!("{root}/devices/{}", summary.id);
        let device = client.get(&path).and_then(read).unwrap_or(summary);
        let stats: Option<Stats> = client.get(&format!("{path}/statistics/latest")).and_then(read).ok();
        devices.push(Seen { device, stats });
    }
    let clients = all(client, &format!("{root}/clients"))?;
    let networks = match all::<Network>(client, &format!("{root}/networks")) {
        Err(NetError::Status { code, .. }) if MISSING.contains(&code) => Vec::new(),
        other => other?,
    };
    Ok(Lab { devices, clients, networks })
}

impl UnifiProvider {
    /// A provider for the site `settings` names.
    ///
    /// # Errors
    /// When the address cannot be used.
    pub fn new(settings: Settings) -> Result<Self> {
        let client = Client::new(&base(&settings.url), Arc::clone(&settings.trust))
            .map_err(|error| ProviderError::Unreachable { provider: settings.id.clone(), reason: error.to_string() })?
            .header("X-API-KEY", settings.key.trim())
            .header("Accept", "application/json");
        let info = ProviderInfo {
            id: settings.id,
            kind: ProviderKind::Network,
            label: settings.label,
            adapter: ADAPTER.to_owned(),
            brand: Some("ubiquiti".to_owned()),
        };
        let wanted = settings.site.map(|site| site.trim().to_owned()).filter(|site| !site.is_empty());
        Ok(Self { info, client, wanted, site: Mutex::new(None), cache: Mutex::new(None) })
    }

    fn failed(&self, error: NetError) -> ProviderError {
        let provider = self.info.id.clone();
        match error {
            NetError::Unauthorized(_) => ProviderError::Unauthorized { provider },
            error @ (NetError::Status { .. } | NetError::Unreadable(_)) => ProviderError::Protocol { provider, reason: error.to_string() },
            error => ProviderError::Unreachable { provider, reason: error.to_string() },
        }
    }

    async fn blocking<T: Send + 'static>(&self, work: impl FnOnce(Client) -> std::result::Result<T, NetError> + Send + 'static) -> Result<T> {
        let client = self.client.clone();
        match tokio::task::spawn_blocking(move || work(client)).await {
            Ok(outcome) => outcome.map_err(|error| self.failed(error)),
            Err(error) => Err(ProviderError::Protocol { provider: self.info.id.clone(), reason: error.to_string() }),
        }
    }

    async fn site(&self) -> Result<String> {
        if let Some(site) = self.site.lock().unwrap_or_else(PoisonError::into_inner).clone() {
            return Ok(site);
        }
        let wanted = self.wanted.clone();
        let site = self.blocking(move |client| site_id(&client, wanted.as_deref())).await?;
        *self.site.lock().unwrap_or_else(PoisonError::into_inner) = Some(site.clone());
        Ok(site)
    }

    async fn fetch(&self) -> Result<Arc<Lab>> {
        let site = self.site().await?;
        let lab = Arc::new(self.blocking(move |client| poll(&client, &site)).await?);
        *self.cache.lock().unwrap_or_else(PoisonError::into_inner) = Some((Instant::now(), Arc::clone(&lab)));
        Ok(lab)
    }

    async fn recent(&self) -> Result<Arc<Lab>> {
        let cached = self.cache.lock().unwrap_or_else(PoisonError::into_inner).clone();
        match cached {
            Some((at, lab)) if at.elapsed() < CACHE_FOR => Ok(lab),
            _ => self.fetch().await,
        }
    }

    fn local(resource: &ResourceId) -> &str {
        resource.as_str().split_once(ResourceId::SEPARATOR).map_or("", |(_, local)| local)
    }
}

#[async_trait]
impl Provider for UnifiProvider {
    fn info(&self) -> ProviderInfo {
        self.info.clone()
    }

    async fn discover(&self) -> Result<Vec<Resource>> {
        Ok(map::resources(&self.info.id, &*self.fetch().await?).into_iter().filter(|resource| resource.parent.is_none()).collect())
    }

    async fn inventory(&self) -> Result<Inventory> {
        Ok(Inventory { resources: map::resources(&self.info.id, &*self.fetch().await?) })
    }

    async fn metrics(&self) -> Result<Vec<Metric>> {
        Ok(map::metrics(&self.info.id, &*self.recent().await?))
    }

    async fn actions(&self, resource: &ResourceId) -> Result<Vec<ActionSpec>> {
        Ok(map::actions(&*self.recent().await?, Self::local(resource)).into_iter().map(|(spec, _)| spec).collect())
    }

    async fn execute(&self, action: Action) -> Result<ActionResult> {
        let lab = self.recent().await?;
        let unknown = || ProviderError::UnknownAction { resource: action.resource.clone(), action: action.action.clone() };
        let (_, act) = map::actions(&lab, Self::local(&action.resource)).into_iter().find(|(spec, _)| spec.id == action.action).ok_or_else(unknown)?;
        let site = self.site().await?;
        let name = |id: &str| lab.devices.iter().find(|seen| seen.device.id == id).and_then(|seen| seen.device.name.clone()).unwrap_or_else(|| id.to_owned());
        let (path, message) = match &act {
            Act::Restart { device } => (format!("/v1/sites/{site}/devices/{device}/actions"), format!("{} is restarting.", name(device))),
            Act::PowerCycle { device, port } => {
                (format!("/v1/sites/{site}/devices/{device}/interfaces/ports/{port}/actions"), format!("Port {port} on {} is cycling its power.", name(device)))
            }
        };
        let body = json!({ "action": if matches!(act, Act::Restart { .. }) { "RESTART" } else { "POWER_CYCLE" } });
        self.blocking(move |client| client.post_json(&path, &body)).await?;
        *self.cache.lock().unwrap_or_else(PoisonError::into_inner) = None;
        Ok(ActionResult { ok: true, message })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_console_address_gets_the_integration_path() {
        assert_eq!(base("https://192.168.1.1/"), "https://192.168.1.1/proxy/network/integration");
        assert_eq!(base("https://unifi.lan:8443/integration"), "https://unifi.lan:8443/integration");
    }
}
