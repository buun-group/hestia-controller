//! The shared model of Hestia: every adapter (UniFi, Synology, Proxmox, vSphere, Terraform) speaks it, and the UI
//! renders only it. Adding hardware never needs a UI change: an adapter maps its device onto [`Resource`]s,
//! [`Metric`]s and [`ActionSpec`]s, and the client draws those generically.
//!
//! This crate is pure: no I/O, no clock, no runtime. The daemon owns the sockets and the time.

mod action;
mod error;
mod job;
mod metric;
mod provider;
mod resource;
mod review;
mod sandbox;

pub use action::{Action, ActionId, ActionResult, ActionSpec};
pub use error::{ProviderError, Result};
pub use job::{Job, JobKind, rfc3339_ms};
pub use metric::{Metric, MetricKey, Unit};
pub use provider::{Provider, ProviderId, ProviderInfo, ProviderKind};
pub use resource::{Health, Inventory, Resource, ResourceId, ResourceKind};
pub use review::{Effect, plain};
pub use sandbox::{Candidate, Need, Room, SANDBOX_PREFIX, SandboxSpec, SandboxState, Sandboxes, TermOutput, TermReader, TermWriter, place};
