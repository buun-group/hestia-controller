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
| A pod shows only while it is in trouble or running a job (a GitHub Actions runner pod, a Job's pod) | - | A healthy cluster stays short; a busy one shows its work. Workloads carry the count |
| A job pod's CPU is a share of its node's cores | metrics-server, which gives cores | A busy runner reads like what it takes from the machine |
| Stop keeps the replica count in an annotation | - | Start brings back as many pods as there were |
| Manifests never carry a Secret | - | A key in a manifest file ends up in git |
| Restart is destructive unless a deployment's other pods keep serving; Cordon always is | - | An agent runs a safe action alone, and safe means nothing stops |
| A runner pod counts as a job only when its ephemeral runner names a repository | - | A pool's idle runners (`minRunners`) are waiting, not working |

## Contents

| Path | Purpose |
|---|---|
| `lib.rs` | The provider: polls nodes, workloads, pods and metrics-server; runs patches and deletes |
| `map.rs` | API answers into resources and actions. Pure, tested against recorded JSON |
| `metrics.rs` | API answers into readings: nodes, workloads, and each job pod's CPU and memory. Pure |
| `objects.rs` | The parts of API answers the adapter reads |
| `pod.rs` | Pods: when one is in trouble, when it runs a job, and its usage |
| `read.rs` | The same mapping from `kubectl get -o json` answers another adapter collected (the host adapter finding k3s on a machine), read only |
| `runners.rs` | GitHub's Actions Runner Controller: each runner scale set as a pool with its runner pods under it, and which runners have a job |
| `quantity.rs` | Quantities such as `250m` and `16Gi` as numbers |
| `apply.rs` | Where a manifest object goes: kind and version to the path server-side apply patches. Refuses a Secret |
| `review.rs` | What a manifest object would really do, for the owner to read before approving: privileges, host access, accounts, images, ports. A kind or field it does not know is named as such. Pure |
| `clock.rs` | The time now as RFC 3339, for the restart annotation |

## The account

Give Hestia a service account with a ClusterRole that can `get`, `list` nodes, pods and `apps` workloads (and `metrics.k8s.io` nodes and pods, for CPU and memory), `patch` deployments, stateful sets, daemon sets and nodes, `delete` pods, and `patch` (server-side apply) the kinds you deploy from manifests. To show GitHub runner pools, it also needs `get`, `list` on `autoscalingrunnersets` and `ephemeralrunners` in `actions.github.com`; without them the runner pods still show while busy. Read-only (`view` plus nodes) works too: actions then fail with HTTP 403.
