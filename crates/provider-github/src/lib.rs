//! GitHub Actions self-hosted runners, for an organisation (`buun-group`) or one repository (`buun-group/hestia`),
//! through the GitHub REST API with a fine-grained token. Shows each runner online, offline or running a job, and
//! removes a dead one. GitHub's certificate is checked against the public roots, not pinned, since it rotates.

mod map;

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use hestia_core::{Action, ActionResult, ActionSpec, Inventory, Metric, Provider, ProviderError, ProviderInfo, ProviderKind, Resource, ResourceId, Result};
use hestia_net::{Client, NetError, Pin, Trust};

use map::{Runner, Runners};

/// The adapter's name in `config.toml` and the API.
pub const ADAPTER: &str = "github";
/// GitHub's API, when the connection gives no address.
pub const API: &str = "https://api.github.com";
/// How long one poll's answer is reused. GitHub allows 5,000 calls an hour per token; polling every few seconds with
/// this cache stays well under.
const CACHE_FOR: Duration = Duration::from_secs(15);
/// Runners per page; GitHub's most.
const PER_PAGE: u32 = 100;

/// What the adapter needs to connect.
pub struct Settings {
    /// The provider id.
    pub id: String,
    /// The words the UI shows for it.
    pub label: String,
    /// The API address: `https://api.github.com`, or a GitHub Enterprise Server's `https://ghe.example/api/v3`.
    pub url: String,
    /// An organisation (`buun-group`) or a repository (`buun-group/hestia`).
    pub scope: String,
    /// A fine-grained token with Self-hosted runners read and write.
    pub token: String,
}

/// One organisation's or repository's runners.
pub struct GithubProvider {
    info: ProviderInfo,
    client: Client,
    scope: String,
    base: String,
    cache: Mutex<Option<(Instant, Arc<Vec<Runner>>)>>,
}

impl GithubProvider {
    /// A provider for the runners `settings` names.
    ///
    /// # Errors
    /// When the scope is not `org` or `owner/repo`, or the address cannot be used.
    pub fn new(settings: Settings) -> Result<Self> {
        let scope = settings.scope.trim().trim_matches('/').to_owned();
        let invalid = |reason: String| ProviderError::Protocol { provider: settings.id.clone(), reason };
        let base = match scope.split('/').collect::<Vec<_>>().as_slice() {
            [org] if !org.is_empty() => format!("/orgs/{org}/actions/runners"),
            [owner, repo] if !owner.is_empty() && !repo.is_empty() => format!("/repos/{owner}/{repo}/actions/runners"),
            _ => return Err(invalid(format!("{scope:?} is not an organisation or owner/repository. Write it like buun-group or buun-group/hestia."))),
        };
        let url = if settings.url.trim().is_empty() { API } else { settings.url.as_str() };
        let client = Client::new(url, Trust::new(Pin::Public))
            .map_err(|error| invalid(error.to_string()))?
            .header("Authorization", &format!("Bearer {}", settings.token.trim()))
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .header("User-Agent", "hestia-controller");
        let info = ProviderInfo {
            id: settings.id,
            kind: ProviderKind::Services,
            label: settings.label,
            adapter: ADAPTER.to_owned(),
            brand: Some("github".to_owned()),
        };
        Ok(Self { info, client, scope, base, cache: Mutex::new(None) })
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

    async fn runners(&self) -> Result<Arc<Vec<Runner>>> {
        let cached = self.cache.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if let Some((at, runners)) = cached
            && at.elapsed() < CACHE_FOR
        {
            return Ok(runners);
        }
        let base = self.base.clone();
        let mut all = Vec::new();
        let mut page = 1;
        loop {
            let path = format!("{base}?per_page={PER_PAGE}&page={page}");
            let value = self.blocking(move |client| client.get(&path)).await?;
            let found = serde_json::from_value::<Runners>(value).map_err(|error| self.failed(NetError::Unreadable(error.to_string())))?.runners;
            let full = found.len() == PER_PAGE as usize;
            all.extend(found);
            if !full {
                break;
            }
            page += 1;
        }
        let runners = Arc::new(all);
        *self.cache.lock().unwrap_or_else(PoisonError::into_inner) = Some((Instant::now(), Arc::clone(&runners)));
        Ok(runners)
    }

    fn local(resource: &ResourceId) -> &str {
        resource.as_str().split_once(ResourceId::SEPARATOR).map_or("", |(_, local)| local)
    }
}

#[async_trait]
impl Provider for GithubProvider {
    fn info(&self) -> ProviderInfo {
        self.info.clone()
    }

    async fn discover(&self) -> Result<Vec<Resource>> {
        Ok(map::resources(&self.info.id, &self.scope, &self.runners().await?).into_iter().take(1).collect())
    }

    async fn inventory(&self) -> Result<Inventory> {
        Ok(Inventory { resources: map::resources(&self.info.id, &self.scope, &self.runners().await?) })
    }

    async fn metrics(&self) -> Result<Vec<Metric>> {
        Ok(map::metrics(&self.info.id, &self.runners().await?))
    }

    async fn actions(&self, resource: &ResourceId) -> Result<Vec<ActionSpec>> {
        Ok(map::actions(&self.runners().await?, Self::local(resource)).map(|(_, specs)| specs).unwrap_or_default())
    }

    async fn execute(&self, action: Action) -> Result<ActionResult> {
        let runners = self.runners().await?;
        let unknown = || ProviderError::UnknownAction { resource: action.resource.clone(), action: action.action.clone() };
        let (runner, specs) = map::actions(&runners, Self::local(&action.resource)).ok_or_else(unknown)?;
        if !specs.iter().any(|spec| spec.id == action.action) {
            return Err(unknown());
        }
        let (path, name) = (format!("{}/{}", self.base, runner.id), runner.name.clone());
        self.blocking(move |client| client.delete(&path)).await?;
        *self.cache.lock().unwrap_or_else(PoisonError::into_inner) = None;
        Ok(ActionResult { ok: true, message: format!("Removed {name} from GitHub.") })
    }
}
