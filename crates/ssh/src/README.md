# hestia-ssh

SSH for the terminal: connect to a machine, check its host key against the trusted one, log in with a key or a password, and open a shell on a pseudo-terminal. The daemon hands in the target and its secret; nothing here reads a file.

## Standards

| Standard | What it governs |
|---|---|
| [Security](../../../.standards/docs/standards/core/security.md) | The host key is pinned by its SHA-256 like a device certificate; a changed key is refused, naming both |
| [Error handling](../../../.standards/docs/standards/core/error-handling.md) | `SshError` says what to fix: the address, the host key, the user or the key |
| [Dependencies](../../../.standards/docs/standards/core/dependencies.md) | `russh` exact, on `ring` like rustls, every crate it pulls in past seven days |

## Contents

| Path | Purpose |
|---|---|
| `lib.rs` | `Target`, `Login`, `host_key` (read the host key without logging in), `probe` (log in, then hang up), `open` (a shell), `SshError` |
| `run.rs` | One command without a terminal: run it, read its standard output up to a limit, hang up; `run_with` also feeds it standard input (how a secret reaches a machine off the command line) and reports its errors and exit code |
| `shell.rs` | An open shell, split into a `Reader` (what the machine prints) and a `Writer` (keys, resize, hang up) |
| `tunnel.rs` | A loopback port that carries each connection through a login (direct-tcpip) to an address as the far machine sees it; logs in on first use, again after a drop, and closes when dropped |
| `keys.rs` | Ed25519 key pairs Hestia makes, and the public line for a pasted private key |
| `fake.rs` | A pretend server for tests and `cargo run -p hestia-ssh --features fake-server --example fake-sshd` |
| `tests.rs` | Against the fake server: pinning, both logins, a shell's whole life |
