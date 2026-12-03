# Proxmox provider

Proxmox VE through its REST API with an API token: nodes, VMs, containers, templates and storage, with CPU, memory, uptime and space used, and guest power actions.

## Standards

Code here follows:

| Standard | What it governs |
|---|---|
| [Code organisation](../../../.standards/docs/standards/core/code-organisation.md) | I/O in `lib.rs`, pure mapping in `map.rs` |
| [Testing](../../../.standards/docs/standards/core/testing-strategy.md) | Mapping tested against a recorded `/cluster/resources` answer |

## Local rules

| Rule | Departs from | Why |
|---|---|---|
| Talk to Proxmox only through `hestia_net::Client` | - | It pins the certificate; the token never goes elsewhere |
| Run only an action `map::actions` offers for the guest's current state | - | The daemon checks too, but a stale request must never reach Proxmox |

## Contents

| Path | Purpose |
|---|---|
| `lib.rs` | `ProxmoxProvider`: settings, the API token header, a two-second cache of `/cluster/resources`, power actions |
| `map.rs` | `/cluster/resources` entries into resources, metrics and actions; tests |

## Account

An API token on a dedicated user, such as `hestia@pve!controller`, with privilege separation on. Give it `PVEAuditor` on `/` to read, and `PVEVMUser` on the VMs it may power on and off.
