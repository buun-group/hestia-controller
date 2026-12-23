# hestia-proto

The controllerd API contract, shared by the daemon and every client, so neither side can drift from the other.

## Standards

Code here follows:

| Standard | What it governs |
|---|---|
| [API clients](../../../.standards/docs/standards/core/api-clients.md) | Routes under `/v1`, JSON bodies, errors as `{ "error": "..." }` |
| [Security](../../../.standards/docs/standards/core/security.md) | No answer type carries a device key or a token, except the one-time agent token and `RevealResponse`, answered only for the owner's reveal code |

## Local rules

| Rule | Departs from | Why |
|---|---|---|
| Never rename a field a shipped client reads | - | Old clients keep working against a new daemon |
| A request may carry a device key; an answer never does | - | The key goes to the daemon once and stays there |

## Contents

| Path | Purpose |
|---|---|
| `lib.rs` | Routes, auth header, snapshot (with a newer release when there is one), actions, execute, audit, the repository address |
| `agents.rs` | Agents, their one-time tokens, approvals with what each would do and the digest and code an answer carries |
| `alerts.rs` | Alerts the daemon opens after a poll and resolves when the problem ends; marking them seen |
| `connections.rs` | Adapters the app can connect, connections, test, add, re-pin |
| `credentials.rs` | Saved credentials: a name, a user and a key kept once and picked in the add form; requests carry the key, answers never |
| `dashboards.rs` | Dashboards: the YAML schema (widgets, selectors), and the list, document and source bodies |
| `dashboards/icon.rs` | The fixed set of glyphs a dashboard widget may show beside its title |
| `manifest.rs` | Importing a YAML manifest: the plan or the applied steps, each with its outcome |
| `quick.rs` | The terminal lock (the reveal code before any terminal opens) and quick commands, saved lines the terminal types in one click |
| `shells.rs` | SSH logins (test, keep, made keys) and the terminal stream's framing |
| `fleet.rs` | Compute agents: the machines lent to Claude agents and their limits, the runs, and setting the Claude and git tokens (in, never out) |
| `gateway.rs` | The Hestia Gateway's wire: its paths, the text messages it relays between the daemon, apps and reporters, and the daemon's pairing routes |
| `history.rs` | A resource's readings over the last hour, day or week, for its charts |
| `link.rs` | Links: a machine's SSH server reached through the gateway by way of its reporter; the link code and status |
| `notifications.rs` | Notification channels (ntfy, Discord, Slack, webhook): which alerts each hears, its last result; its URL only ever in a request |
| `saved.rs` | What is set on a kept connection or SSH login: its icon (`logo:<brand>` or `icon:<glyph>`), and the reveal code and reveal answer |
