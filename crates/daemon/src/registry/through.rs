//! A device reached through a saved SSH login: a tunnel opens on this machine's loopback, the adapter connects to it
//! in place of the device's address, and the tunnel lives as long as the provider. The device's certificate is still
//! pinned, and pinning ignores the name, so `https://127.0.0.1:<port>` checks the same certificate the device shows.

use std::sync::Arc;

use hestia_core::{Action, ActionResult, ActionSpec, Effect, Inventory, Metric, Provider, ProviderInfo, Resource, ResourceId, Result};
use hestia_ssh::{Target, Tunnel};

use crate::error::DaemonError;

/// The ports a URL means when it names none.
const HTTPS_PORT: u16 = 443;
const HTTP_PORT: u16 = 80;

/// A provider and the tunnel it reaches its device through.
pub struct Through {
    inner: Arc<dyn Provider>,
    _tunnel: Tunnel,
}

/// The parts of a device's address: scheme, host, port, and the rest (path and query).
fn split(url: &str) -> Option<(&str, &str, u16, &str)> {
    let (scheme, rest) = url.trim().split_once("://")?;
    let (authority, path) = rest.find('/').map_or((rest, ""), |at| rest.split_at(at));
    let default = if scheme.eq_ignore_ascii_case("http") { HTTP_PORT } else { HTTPS_PORT };
    // A bracketed IPv6 host keeps its colons.
    let (host, port) = match authority.strip_prefix('[') {
        Some(bracketed) => {
            let (host, after) = bracketed.split_once(']')?;
            (host, after.strip_prefix(':').map(str::parse).transpose().ok()?.unwrap_or(default))
        }
        None => match authority.rsplit_once(':') {
            Some((host, port)) => (host, port.parse().ok()?),
            None => (authority, default),
        },
    };
    (!host.is_empty()).then_some((scheme, host, port, path))
}

/// Opens a tunnel through `via` to the device at `url`, and answers the address to connect to in its place.
///
/// # Errors
/// When the address cannot be read or no loopback port can be had.
pub fn open(url: &str, via: Target) -> std::result::Result<(Tunnel, String), DaemonError> {
    let (scheme, host, port, path) =
        split(url).ok_or_else(|| DaemonError::Invalid(format!("{url:?} is not an address Hestia can reach through SSH. Write it as https://host:port.")))?;
    let tunnel = hestia_ssh::forward(via, host.to_owned(), port).map_err(|error| DaemonError::Invalid(format!("could not open a tunnel: {error}")))?;
    let local = format!("{scheme}://127.0.0.1:{}{path}", tunnel.port);
    Ok((tunnel, local))
}

/// Wraps `inner` so `tunnel` closes only when the provider is dropped.
#[must_use]
pub fn keep(inner: Arc<dyn Provider>, tunnel: Tunnel) -> Arc<dyn Provider> {
    Arc::new(Through { inner, _tunnel: tunnel })
}

#[async_trait::async_trait]
impl Provider for Through {
    fn info(&self) -> ProviderInfo {
        self.inner.info()
    }

    fn patience(&self) -> Option<std::time::Duration> {
        self.inner.patience()
    }

    async fn discover(&self) -> Result<Vec<Resource>> {
        self.inner.discover().await
    }

    async fn inventory(&self) -> Result<Inventory> {
        self.inner.inventory().await
    }

    async fn metrics(&self) -> Result<Vec<Metric>> {
        self.inner.metrics().await
    }

    async fn actions(&self, resource: &ResourceId) -> Result<Vec<ActionSpec>> {
        self.inner.actions(resource).await
    }

    async fn execute(&self, action: Action) -> Result<ActionResult> {
        self.inner.execute(action).await
    }

    async fn apply(&self, object: &serde_json::Value) -> Result<ActionResult> {
        self.inner.apply(object).await
    }

    fn review(&self, object: &serde_json::Value) -> Vec<Effect> {
        self.inner.review(object)
    }

    fn sandboxes(&self) -> Option<&dyn hestia_core::Sandboxes> {
        self.inner.sandboxes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_splits_into_its_parts() {
        assert_eq!(split("https://127.0.0.1:6443"), Some(("https", "127.0.0.1", 6443, "")));
        assert_eq!(split("https://k3s.lan/base"), Some(("https", "k3s.lan", 443, "/base")));
        assert_eq!(split("http://[::1]:8080/x"), Some(("http", "::1", 8080, "/x")));
        assert_eq!(split("k3s.lan:6443"), None);
        assert_eq!(split("https://:6443"), None);
    }
}
