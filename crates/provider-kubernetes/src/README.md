# hestia-provider-kubernetes

Kubernetes, k3s included, through its API with a service account token, behind Hestia's `Provider` trait.

## Standards

Code here follows:

| Standard | What it governs |
|---|---|
| [Code organisation](../../../.standards/docs/standards/core/code-organisation.md) | Pure mapping in `map.rs`, I/O in `lib.rs` |
| [Security](../../../.standards/docs/standards/core/security.md) | The token is sent only to the pinned API server |

## Local rules

| Rule | Departs from | Why |
|---|---|---|
| A pod shows only while it is in trouble | - | A healthy cluster stays short; workloads carry the count |
| Stop keeps the replica count in an annotation | - | Start brings back as many pods as there were |
| Manifests never carry a Secret | - | A key in a manifest file ends up in git |

## Contents

| Path | Purpose |
|---|---|
| `lib.rs` | The provider: polls nodes, workloads, pods and metrics-server; runs patches and deletes |
| `map.rs` | API answers into resources, metrics and actions. Pure, tested against recorded JSON |
| `objects.rs` | The parts of API answers the adapter reads |
| `quantity.rs` | Quantities such as `250m` and `16Gi` as numbers |
| `apply.rs` | Where a manifest object goes: kind and version to the path server-side apply patches. Refuses a Secret |
| `clock.rs` | The time now as RFC 3339, for the restart annotation |

## The account

Give Hestia a service account with a ClusterRole that can `get`, `list` nodes, pods and `apps` workloads, `patch` deployments, stateful sets, daemon sets and nodes, `delete` pods, and `patch` (server-side apply) the kinds you deploy from manifests. Read-only (`view` plus nodes) works too: actions then fail with HTTP 403.
