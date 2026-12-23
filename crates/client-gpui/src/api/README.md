# API

Parts of `api.rs`, the one module that calls controllerd. Every call blocks, so it runs on GPUI's background executor; every failure is a `ClientError` sentence. The rules in [the client's README](../README.md) apply.

## Contents

| Path | Purpose |
|---|---|
| `shells.rs` | SSH logins: list, make a key, test, save, forget. A secret is sent on test and save only |
| `agents.rs` | AI agents over MCP: list, allow one in (its token shows once), revoke; approvals and deciding one |
| `connections.rs` | Connections: the adapters on offer, test, add (the key goes once), trust a renewed certificate, remove; importing a manifest |
| `gateway.rs` | Remote access: the gateway link's state and the paired computers, a one-time pairing code for the reveal code, unpairing |
| `monitor.rs` | Installs the reporter on a terminal's machine (the daemon runs it and keeps the key), with the reveal code while terminals are locked |
| `own.rs` | Before a call carries the API token, has the program at the address prove it holds that token too; one that cannot is sent nothing |
| `quick.rs` | The terminal lock (on or off, for the reveal code) and quick commands: list, keep, forget |
| `saved.rs` | Set a connection's or login's icon; the reveal code's state, setting it, and revealing a kept secret for it |
| `history.rs` | A resource's readings over time, for its charts |
| `links.rs` | Links: whether a reporter machine is linked and online, a one-time link code for the reveal code, unlinking |
| `alerts.rs` | Alerts with the latest resolved; marking one or all seen |
| `fleet.rs` | Compute agents: the limits, the keys (sent once, never read back), the runs, stopping one |
| `channels.rs` | Notification channels: list, test, add (the URL goes once), remove |
| `credentials.rs` | Saved credentials: list, keep (the key goes once), forget |
| `dashboards.rs` | Dashboards on the daemon: list, read, make, replace and remove one |
| `updates.rs` | Whether a newer Hestia is out on the person's channel, as the daemon finds |
| `stream.rs` | A terminal's stream: a raw HTTP/1.1 upgrade to `hestia-terminal` (ureq cannot upgrade), then frames each way: data, resize, closed |
