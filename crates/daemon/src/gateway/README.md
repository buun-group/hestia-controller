# Gateway

The daemon's end of the Hestia Gateway (`infra/gateway`): one socket dialled out, a Noise session per app, and every stream inside one served by the API's own router. The Rust rules in [CLAUDE.md](../../../../CLAUDE.md) and the parent [README](../README.md) apply; the wire is in [`crates/proto/src/gateway.rs`](../../../proto/src/gateway.rs) and [`crates/link`](../../../link/src/README.md).

## Contents

| Path | Purpose |
|---|---|
| `hub.rs` | Dials the gateway with the daemon token and backs off when it fails; per app, the `XX` handshake for a paired key or `XXpsk3` for the pairing code, refusing and kicking any other; relays reporters' readings through the reporter port's key check |
| `serve.rs` | Serves each tunnelled stream with the API router over an in-memory pipe, putting the daemon's own token on each request, since only a paired app can open one |
