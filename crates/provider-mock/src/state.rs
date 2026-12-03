//! What actions have changed in the simulated lab. Everything else is derived from the clock.

use std::collections::{BTreeMap, BTreeSet};

/// How long a simulated reboot or port restart takes, in seconds.
pub const BUSY_SECONDS: f64 = 12.0;

/// The VMs that start powered off.
const STOPPED_AT_START: [&str; 1] = ["vm/104"];

/// The mutable part of the simulated lab.
#[derive(Debug)]
pub struct LabState {
    /// Ports switched off, by number.
    pub disabled_ports: BTreeSet<u8>,
    /// Resources restarting, by local id, with the time they are back.
    pub busy_until: BTreeMap<String, f64>,
    /// Containers stopped, by local id.
    pub stopped_containers: BTreeSet<String>,
    /// VMs powered off, by local id.
    pub stopped_vms: BTreeSet<String>,
}

impl Default for LabState {
    fn default() -> Self {
        Self {
            disabled_ports: BTreeSet::new(),
            busy_until: BTreeMap::new(),
            stopped_containers: BTreeSet::new(),
            stopped_vms: STOPPED_AT_START.iter().map(|&id| id.to_owned()).collect(),
        }
    }
}

impl LabState {
    /// True while a resource is still restarting.
    pub fn is_busy(&self, local: &str, now: f64) -> bool {
        self.busy_until.get(local).is_some_and(|&until| until > now)
    }

    /// Marks a resource as restarting for [`BUSY_SECONDS`] from `now`.
    pub fn start_busy(&mut self, local: &str, now: f64) {
        self.busy_until.insert(local.to_owned(), now + BUSY_SECONDS);
    }
}
