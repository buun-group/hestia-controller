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
| `main.rs` | The commands: `key` (a new random key), `install`, `run` (the loop the task runs), `once`, `uninstall` |
| `gateway.rs` | Reporting through a Hestia Gateway: one WebSocket held open, a report at most once a minute, each saying how often it comes so the daemon waits for it |
| `settings.rs` | `reporter.toml`: the daemon's port, the fingerprint, the connection's id and key, the interval; `%LOCALAPPDATA%\Hestia` on Windows, `~/.config/hestia` elsewhere |
| `service.rs` | Starting with the user's session: a scheduled task at logon through `conhost --headless` on Windows, a systemd user unit on Linux |
