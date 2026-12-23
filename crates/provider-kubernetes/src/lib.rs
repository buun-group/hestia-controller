//! Kubernetes, k3s included, through its API with a service account token. Shows the cluster, its nodes, and each
//! namespace's deployments, stateful sets and daemon sets, with pods only while they are in trouble. Restarts, stops
//! and starts workloads, deletes a stuck pod, and cordons or uncordons a node. Applies manifest objects (deployments,
//! services and the rest) with server-side apply, so deploying the same manifest twice changes nothing.

mod apply;
mod clock;
mod map;
mod metrics;
mod objects;
mod pod;
mod quantity;
pub mod read;
mod review;
mod runners;

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use hestia_core::{
    Action, ActionResult, ActionSpec, Effect, Inventory, Metric, Provider, ProviderError, ProviderInfo, ProviderKind, Resource, ResourceId, Result,
};
use hestia_net::{Client, NetError, Trust};
use serde::de::DeserializeOwned;

use map::{Act, REPLICAS_ANNOTATION};
pub use review::effects as review;

use objects::{Cluster, List, NodeUsage, PodUsage};

/// The adapter's name in `config.toml` and the API.
pub const ADAPTER: &str = "kubernetes";
/// How long one poll's answers are reused.
const CACHE_FOR: Duration = Duration::from_secs(2);
/// A JSON merge patch.
const MERGE_PATCH: &str = "application/merge-patch+json";
/// A server-side apply; JSON is YAML, so the object goes as it is.
const APPLY_PATCH: &str = "application/apply-patch+yaml";
/// The owner server-side apply records for the fields Hestia sets.
const FIELD_MANAGER: &str = "hestia";
/// The workload lists, with the kind each item is.
const WORKLOADS: [(&str, &str); 3] =
    [("/apis/apps/v1/deployments", "Deployment"), ("/apis/apps/v1/statefulsets", "StatefulSet"), ("/apis/apps/v1/daemonsets", "DaemonSet")];

/// What the adapter needs to connect.
pub struct Settings {
    /// The provider id.
    pub id: String,
    /// The words the UI shows for it.
    pub label: String,
    /// The API address, such as `https://k3s.lan:6443`.
    pub url: String,
    /// A service account token.
    pub token: String,
    /// The certificate to accept, shared with the caller.
    pub trust: Arc<Trust>,
}

/// A Kubernetes cluster.
pub struct KubernetesProvider {
    info: ProviderInfo,
    client: Client,
    cache: Mutex<Option<(Instant, Arc<Cluster>)>>,
}

impl KubernetesProvider {
    /// A provider for the cluster `settings` names.
    ///
    /// # Errors
    /// When the address cannot be used.
    pub fn new(settings: Settings) -> Result<Self> {
        let client = Client::new(&settings.url, Arc::clone(&settings.trust))
            .map_err(|error| ProviderError::Unreachable { provider: settings.id.clone(), reason: error.to_string() })?
            .header("Authorization", &format!("Bearer {}", settings.token.trim()));
        let info = ProviderInfo {
            id: settings.id,
            kind: ProviderKind::Services,
            label: settings.label,
            adapter: ADAPTER.to_owned(),
            brand: Some("kubernetes".to_owned()),
        };
        Ok(Self { info, client, cache: Mutex::new(None) })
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

    async fn fetch(&self) -> Result<Arc<Cluster>> {
        let label = self.info.label.clone();
        let polled = self
            .blocking(move |client| {
                let nodes = list(&client, "/api/v1/nodes")?;
                let mut workloads = Vec::new();
                for (path, kind) in WORKLOADS {
                    workloads.extend(list::<objects::Workload>(&client, path)?.into_iter().map(|mut workload| {
                        kind.clone_into(&mut workload.kind);
                        workload
                    }));
                }
                let pods = list(&client, "/api/v1/pods")?;
                // metrics-server is optional: without it the cluster still shows, just without node CPU and memory.
                let usage = list::<NodeUsage>(&client, "/apis/metrics.k8s.io/v1beta1/nodes").unwrap_or_default();
                let pod_usage = list::<PodUsage>(&client, "/apis/metrics.k8s.io/v1beta1/pods").unwrap_or_default();
                // So is ARC: a cluster without it, or an account that cannot read its objects, shows no pools.
                let runner_sets = list(&client, runners::SETS_PATH).unwrap_or_default();
                let runners = list(&client, runners::RUNNERS_PATH).unwrap_or_default();
                Ok(Cluster { label, nodes, workloads, pods, usage, pod_usage, runner_sets, runners })
            })
            .await?;
        let cluster = Arc::new(polled);
        *self.cache.lock().unwrap_or_else(PoisonError::into_inner) = Some((Instant::now(), Arc::clone(&cluster)));
        Ok(cluster)
    }

    async fn recent(&self) -> Result<Arc<Cluster>> {
        let cached = self.cache.lock().unwrap_or_else(PoisonError::into_inner).clone();
        match cached {
            Some((at, cluster)) if at.elapsed() < CACHE_FOR => Ok(cluster),
            _ => self.fetch().await,
        }
    }

    fn local(resource: &ResourceId) -> &str {
        resource.as_str().split_once(ResourceId::SEPARATOR).map_or("", |(_, local)| local)
    }
}

fn list<T: DeserializeOwned>(client: &Client, path: &str) -> std::result::Result<Vec<T>, NetError> {
    let value = client.get(path)?;
    serde_json::from_value::<List<T>>(value).map(|list| list.items).map_err(|error| NetError::Unreadable(format!("{path}: {error}")))
}

#[async_trait]
impl Provider for KubernetesProvider {
    fn info(&self) -> ProviderInfo {
        self.info.clone()
    }

    async fn discover(&self) -> Result<Vec<Resource>> {
        let cluster = self.fetch().await?;
        Ok(map::resources(&self.info.id, &cluster).into_iter().filter(|resource| resource.parent.is_none()).collect())
    }

    async fn inventory(&self) -> Result<Inventory> {
        Ok(Inventory { resources: map::resources(&self.info.id, &*self.fetch().await?) })
    }

    async fn metrics(&self) -> Result<Vec<Metric>> {
        Ok(metrics::metrics(&self.info.id, &*self.recent().await?))
    }

    async fn actions(&self, resource: &ResourceId) -> Result<Vec<ActionSpec>> {
        Ok(map::actions(&*self.recent().await?, Self::local(resource)).into_iter().map(|(spec, _)| spec).collect())
    }

    async fn execute(&self, action: Action) -> Result<ActionResult> {
        let cluster = self.recent().await?;
        let (spec, act) = map::actions(&cluster, Self::local(&action.resource))
            .into_iter()
            .find(|(spec, _)| spec.id == action.action)
            .ok_or_else(|| ProviderError::UnknownAction { resource: action.resource.clone(), action: action.action.clone() })?;
        let (path, body, name) = match act {
            Act::Restart(workload) => {
                let body = serde_json::json!({ "spec": { "template": { "metadata": { "annotations": { "kubectl.kubernetes.io/restartedAt": clock::rfc3339_now() } } } } });
                (workload.path(), Some(body), workload.metadata.name)
            }
            Act::Stop(workload) => {
                let (wanted, _) = workload.counts();
                let body = serde_json::json!({ "metadata": { "annotations": { REPLICAS_ANNOTATION: wanted.to_string() } }, "spec": { "replicas": 0 } });
                (workload.path(), Some(body), workload.metadata.name)
            }
            Act::Start(workload) => {
                let replicas = workload.metadata.annotations.get(REPLICAS_ANNOTATION).and_then(|text| text.parse::<u32>().ok()).filter(|n| *n > 0).unwrap_or(1);
                (workload.path(), Some(serde_json::json!({ "spec": { "replicas": replicas } })), workload.metadata.name)
            }
            Act::DeletePod(pod) => (format!("/api/v1/namespaces/{}/pods/{}", pod.metadata.namespace, pod.metadata.name), None, pod.metadata.name),
            Act::Cordon(node) => (format!("/api/v1/nodes/{node}"), Some(serde_json::json!({ "spec": { "unschedulable": true } })), node),
            Act::Uncordon(node) => (format!("/api/v1/nodes/{node}"), Some(serde_json::json!({ "spec": { "unschedulable": null } })), node),
        };
        self.blocking(move |client| match body {
            Some(json) => client.patch(&path, MERGE_PATCH, &json.to_string()),
            None => client.delete(&path),
        })
        .await?;
        *self.cache.lock().unwrap_or_else(PoisonError::into_inner) = None;
        Ok(ActionResult { ok: true, message: format!("Kubernetes accepted {} for {name}.", spec.label.to_lowercase()) })
    }

    async fn apply(&self, object: &serde_json::Value) -> Result<ActionResult> {
        let target = apply::target(object).map_err(ProviderError::Invalid)?;
        let (path, body) = (format!("{}?fieldManager={FIELD_MANAGER}&force=true", target.path), object.to_string());
        self.blocking(move |client| client.patch(&path, APPLY_PATCH, &body)).await?;
        *self.cache.lock().unwrap_or_else(PoisonError::into_inner) = None;
        Ok(ActionResult { ok: true, message: format!("Applied {}.", target.describe()) })
    }

    fn review(&self, object: &serde_json::Value) -> Vec<Effect> {
        review::effects(object)
    }
}
