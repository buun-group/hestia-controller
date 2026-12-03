# Mock provider

A simulated home lab shaped like the reference setup, so the daemon and the client can be built and tested without hardware. Readings drift with the clock; actions change the simulated state.

## Standards

Code here follows:

| Standard | What it governs |
|---|---|
| [Code organisation](../../../.standards/docs/standards/core/code-organisation.md) | One file per simulated device family |
| [Testing](../../../.standards/docs/standards/core/testing-strategy.md) | Whole-provider behaviour in `tests.rs` |

## Local rules

| Rule | Departs from | Why |
|---|---|---|
| Implement only through the `Provider` trait; never add an API the daemon calls directly | - | It must behave exactly like a real adapter, so swapping it out changes nothing |

## Contents

| Path | Purpose |
|---|---|
| `lib.rs` | `MockProvider` and `Profile`; the `Provider` implementation |
| `network.rs` | UniFi gateway, VLANs, switch ports, access points; restart and disable ports, reboot APs |
| `storage.rs` | Synology NAS, volume, disks, shares, containers; start, stop, restart containers |
| `compute.rs` | Proxmox host, VMs, golden template; start, shut down, reboot VMs |
| `state.rs` | What actions have changed: stopped VMs and containers, disabled ports, restarts in progress |
| `sim.rs` | Builders: drifting readings, resources, metrics, actions |
| `tests.rs` | Tree order, actions changing state, unknown actions refused |
