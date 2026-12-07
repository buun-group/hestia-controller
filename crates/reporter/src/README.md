# hestia-reporter

Runs on a machine Hestia watches but cannot log in to. It reads the machine with the same script the daemon runs over SSH, from `hestia-provider-host`, and sends the output to the daemon's reporter port. Nothing listens on the machine, and the reporter only reads.

## Standards

| Standard | What it governs |
|---|---|
| [Security](../../../.standards/docs/standards/core/security.md) | The port's certificate is pinned by its SHA-256; the key lives in an owner-only file in the user's own folder and goes only to that port |
| [Error handling](../../../.standards/docs/standards/core/error-handling.md) | `ReporterError` says what to fix: the settings file, the daemon, the system tool |
| [Dependencies](../../../.standards/docs/standards/core/dependencies.md) | No new crates: the workspace's `hestia-net`, `hestia-link`, `tokio`, `futures-util`, `tokio-tungstenite`, `clap`, `toml` and `getrandom` |

## Contents

| Path | Purpose |
|---|---|
| `main.rs` | The commands: `key` (a new random key), `install` (with `--enroll <code>`, the gateway gives the id, key and token), `run` (the loop the service runs), `once`, `uninstall` |
| `gateway.rs` | Reporting through a Hestia Gateway: one WebSocket held open, a report at most once a minute, each saying how often it comes so the daemon waits for it; enrolling with a one-time code from Add a machine |
| `link.rs` | The link: `link` and `unlink`, run on this machine, and the running reporter holding the link open so the daemon reaches this machine's own SSH server through the gateway, nothing else |
| `settings.rs` | `reporter.toml`: the daemon's port, the fingerprint, the connection's id and key, the interval; `%LOCALAPPDATA%\Hestia` on Windows, `~/.config/hestia` elsewhere |
| `service.rs` | Running as a service from boot: a scheduled task at startup and logon as the user (S4U) on Windows; a system unit as root, or a user unit with lingering, on Linux; restarted if it stops |
