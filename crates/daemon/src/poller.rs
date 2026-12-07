//! Polls every provider on the configured interval, or sooner when an action asks, and publishes the result as the
//! current [`Snapshot`]. A provider that fails or hangs is reported in its own entry and never holds up the others.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hestia_core::{Health, Provider};
use hestia_proto::{ProviderSnapshot, Snapshot};
use tokio::sync::{Notify, RwLock};

use crate::registry::{Providers, Registry};
use crate::secrets::Secrets;
use crate::store::Store;

/// How long one provider's poll may take before it is reported as down.
const POLL_TIMEOUT: Duration = Duration::from_secs(10);

/// The latest snapshot, shared with the API.
pub type Shared = Arc<RwLock<Snapshot>>;

/// Runs forever: poll, publish, keep the readings, wait for the interval or a nudge.
pub async fn run(registry: Registry, store: Store, secrets: Secrets, snapshot: Shared, interval: Duration, nudge: Arc<Notify>) {
    let settle = Arc::new(std::sync::Mutex::new(crate::alerts::Settle::default()));
    loop {
        let mut polled = poll_all(&registry.current()).await;
        let metrics: Vec<_> = polled.providers.iter().flat_map(|provider| provider.metrics.clone()).collect();
        let at = polled.polled_at;
        let (alert_store, judged, settle) = (store.clone(), polled.clone(), settle.clone());
        match tokio::task::spawn_blocking(move || {
            let mut settle = settle.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            crate::alerts::evaluate(&alert_store, &mut settle, &judged, at)
        })
        .await
        {
            Ok(Ok(evaluated)) => {
                polled.alerts = evaluated.open;
                if !evaluated.events.is_empty() {
                    // Sending can take seconds per channel; the poll never waits for it.
                    let (store, secrets) = (store.clone(), secrets.clone());
                    tokio::task::spawn_blocking(move || {
                        if let Err(error) = crate::notify::deliver(&store, &secrets, &evaluated.events, at) {
                            tracing::warn!(%error, "notifications not sent");
                        }
                    });
                }
            }
            Ok(Err(error)) => tracing::warn!(%error, "alerts not updated"),
            Err(error) => tracing::warn!(%error, "alert task failed"),
        }
        *snapshot.write().await = polled;

        let store = store.clone();
        match tokio::task::spawn_blocking(move || store.record_metrics(at, &metrics)).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!(%error, "metric history not written"),
            Err(error) => tracing::warn!(%error, "metric history task failed"),
        }

        tokio::select! {
            () = tokio::time::sleep(interval) => {}
            () = nudge.notified() => {}
        }
    }
}

/// Polls every provider at once.
pub async fn poll_all(providers: &Providers) -> Snapshot {
    let polls = providers.iter().map(|provider| poll_one(Arc::clone(provider)));
    let mut results = Vec::with_capacity(providers.len());
    for handle in polls.map(tokio::spawn).collect::<Vec<_>>() {
        if let Ok(result) = handle.await {
            results.push(result);
        }
    }
    Snapshot { polled_at: now_ms(), providers: results, update: None, alerts: Vec::new() }
}

async fn poll_one(provider: Arc<dyn Provider>) -> ProviderSnapshot {
    let info = provider.info();
    let patience = provider.patience().map_or(POLL_TIMEOUT, |longer| longer.max(POLL_TIMEOUT));
    let polled = tokio::time::timeout(patience, async { (provider.inventory().await, provider.metrics().await) }).await;
    match polled {
        Ok((Ok(inventory), Ok(metrics))) => ProviderSnapshot { info, health: Health::Healthy, error: None, resources: inventory.resources, metrics },
        Ok((Err(error), _) | (_, Err(error))) => {
            tracing::warn!(provider = %info.id, %error, "poll failed");
            failed(info, error.to_string())
        }
        Err(_) => {
            tracing::warn!(provider = %info.id, "poll timed out");
            failed(info, format!("did not answer within {} seconds", patience.as_secs()))
        }
    }
}

fn failed(info: hestia_core::ProviderInfo, error: String) -> ProviderSnapshot {
    ProviderSnapshot { info, health: Health::Down, error: Some(error), resources: Vec::new(), metrics: Vec::new() }
}

/// The time now, in Unix milliseconds.
pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX))
}
