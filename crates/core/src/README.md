# Core model

The shared language of Hestia: the `Provider` trait every adapter implements, and the resource, metric and action types the daemon stores and the client draws. Pure: no I/O, no clock, no runtime.

## Standards

Code here follows:

| Standard | What it governs |
|---|---|
| [Code organisation](../../../.standards/docs/standards/core/code-organisation.md) | One concept per module, re-exported from `lib.rs` |
| [Error handling](../../../.standards/docs/standards/core/error-handling.md) | `ProviderError` says what failed and what to check |
| [Naming](../../../.standards/docs/standards/core/naming.md) | One-word module files, so kebab-case and Rust agree |

## Local rules

| Rule | Departs from | Why |
|---|---|---|
| A new device type maps onto these types; it never adds a type the UI must special-case | - | Adding hardware must never need a UI change |
| Changing a serialised name is a breaking API change | - | The types cross the wire through `hestia-proto` |

## Contents

| Path | Purpose |
|---|---|
| `lib.rs` | Re-exports the model |
| `provider.rs` | `Provider` (discover, inventory, metrics, actions, execute), `ProviderInfo`, `ProviderKind` |
| `resource.rs` | `Resource`, `ResourceId` (provider-prefixed), `ResourceKind`, `Health`, `Inventory` |
| `job.rs` | `Job`, `JobKind`: work a resource is doing now, for the Active jobs page; `rfc3339_ms` to read its start |
| `sandbox.rs` | `Sandboxes`: a provider that can start throwaway boxes (a container, later a VM clone or a pod) for one piece of work, such as a Claude agent; `SandboxSpec`, `SandboxState`, `Room`, and `place`, which picks the idlest machine that fits |
| `review.rs` | `Effect` and `plain`: what a change would really do, for the owner to read before approving it |
| `metric.rs` | `Metric`, `MetricKey`, `Unit`: raw values; the client formats them |
| `action.rs` | `ActionSpec` (with `destructive`), `Action`, `ActionResult` |
| `error.rs` | `ProviderError` and `Result` |
