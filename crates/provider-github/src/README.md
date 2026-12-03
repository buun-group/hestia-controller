# hestia-provider-github

GitHub Actions self-hosted runners for an organisation or a repository, behind Hestia's `Provider` trait.

## Standards

Code here follows:

| Standard | What it governs |
|---|---|
| [Code organisation](../../../.standards/docs/standards/core/code-organisation.md) | Pure mapping in `map.rs`, I/O in `lib.rs` |
| [Security](../../../.standards/docs/standards/core/security.md) | A fine-grained token with the least it needs |

## Local rules

| Rule | Departs from | Why |
|---|---|---|
| GitHub's certificate is checked against the public roots, not pinned | `hestia-net` pins devices | A cloud API rotates its certificate without notice; a device on the network does not |
| Only an offline runner can be removed | - | Removing a live one would cut a job short |
| One poll is reused for 15 seconds | Other adapters reuse 2 | GitHub limits a token to 5,000 calls an hour |

## Contents

| Path | Purpose |
|---|---|
| `lib.rs` | The provider: pages through the runner list, removes a runner |
| `map.rs` | The runner list into a pool, runners, metrics and actions. Pure, tested against a recorded answer |

## The token

Make a fine-grained personal access token (Settings, Developer settings, Fine-grained tokens). For an organisation, grant **Self-hosted runners: Read and write** under Organization permissions. For one repository, grant **Administration: Read and write** on it. Read-only works for watching; Remove then fails with HTTP 403.
