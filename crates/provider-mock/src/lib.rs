//! A simulated home lab, with made-up names and addresses: a UniFi gateway with its VLANs, switch and access points; a
//! Synology NAS with volumes, disks and containers; a Proxmox host with VMs and a golden template.
//!
//! Contributors develop the daemon and the client against it without any hardware. Readings drift over time, and
//! actions change the simulated state (a stopped VM starts, a rebooting access point comes back), so the UI can be
//! exercised end to end. It is selected with `adapter = "mock"` in `config.toml`.

mod compute;
mod network;
mod sim;
mod state;
mod storage;

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use hestia_core::{Action, ActionResult, ActionSpec, Inventory, Metric, Provider, ProviderError, ProviderInfo, ProviderKind, Resource, ResourceId, Result};

use state::LabState;

/// Which part of the lab a mock provider plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    /// A UniFi gateway, switch, access points and networks.
    Network,
    /// A Synology NAS.
    Storage,
    /// A Proxmox host.
    Compute,
}

impl Profile {
    /// Reads a profile name from config: `network`, `storage` or `compute`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "network" => Some(Self::Network),
            "storage" => Some(Self::Storage),
            "compute" => Some(Self::Compute),
            _ => None,
        }
    }
}

/// A simulated provider.
pub struct MockProvider {
    id: String,
    label: String,
    profile: Profile,
    state: Mutex<LabState>,
}

impl MockProvider {
    /// A mock provider with this id and label, playing one part of the lab.
    #[must_use]
    pub fn new(id: &str, label: &str, profile: Profile) -> Self {
        Self { id: id.to_owned(), label: label.to_owned(), profile, state: Mutex::new(LabState::default()) }
    }

    fn state(&self) -> MutexGuard<'_, LabState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn resources(&self) -> Vec<Resource> {
        let now = now_seconds();
        let state = self.state();
        match self.profile {
            Profile::Network => network::resources(&self.id, &state, now),
            Profile::Storage => storage::resources(&self.id, &state),
            Profile::Compute => compute::resources(&self.id, &state, now),
        }
    }
}

#[async_trait]
impl Provider for MockProvider {
    fn info(&self) -> ProviderInfo {
        let kind = match self.profile {
            Profile::Network => ProviderKind::Network,
            Profile::Storage => ProviderKind::Storage,
            Profile::Compute => ProviderKind::Compute,
        };
        let brand = match self.profile {
            Profile::Network => "ubiquiti",
            Profile::Storage => "synology",
            Profile::Compute => "proxmox",
        };
        ProviderInfo { id: self.id.clone(), kind, label: self.label.clone(), adapter: "mock".to_owned(), brand: Some(brand.to_owned()) }
    }

    async fn discover(&self) -> Result<Vec<Resource>> {
        Ok(self.resources().into_iter().filter(|resource| resource.parent.is_none()).collect())
    }

    async fn inventory(&self) -> Result<Inventory> {
        Ok(Inventory { resources: self.resources() })
    }

    async fn metrics(&self) -> Result<Vec<Metric>> {
        let now = now_seconds();
        let state = self.state();
        Ok(match self.profile {
            Profile::Network => network::metrics(&self.id, &state, now),
            Profile::Storage => storage::metrics(&self.id, &state, now),
            Profile::Compute => compute::metrics(&self.id, &state, now),
        })
    }

    async fn actions(&self, resource: &ResourceId) -> Result<Vec<ActionSpec>> {
        if !self.resources().iter().any(|known| &known.id == resource) {
            return Err(ProviderError::UnknownResource(resource.clone()));
        }
        let local = local_id(resource);
        let state = self.state();
        Ok(match self.profile {
            Profile::Network => network::actions(local, &state, now_seconds()),
            Profile::Storage => storage::actions(local, &state),
            Profile::Compute => compute::actions(local, &state),
        })
    }

    async fn execute(&self, action: Action) -> Result<ActionResult> {
        let offered = self.actions(&action.resource).await?;
        if !offered.iter().any(|spec| spec.id == action.action) {
            return Err(ProviderError::UnknownAction { resource: action.resource, action: action.action });
        }
        let local = local_id(&action.resource).to_owned();
        let mut state = self.state();
        let message = match self.profile {
            Profile::Network => network::execute(&local, &action.action.0, &mut state, now_seconds()),
            Profile::Storage => storage::execute(&local, &action.action.0, &mut state),
            Profile::Compute => compute::execute(&local, &action.action.0, &mut state),
        };
        Ok(ActionResult { ok: true, message })
    }
}

/// The adapter's own part of a resource id: everything after the provider prefix.
fn local_id(resource: &ResourceId) -> &str {
    resource.as_str().split_once(ResourceId::SEPARATOR).map_or("", |(_, local)| local)
}

/// Seconds since the Unix epoch, as a float, for the drifting readings.
fn now_seconds() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |elapsed| elapsed.as_secs_f64())
}

#[cfg(test)]
mod tests;
