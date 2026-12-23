# Gateway

The daemon's end of the Hestia Gateway (`infra/gateway`): one socket dialled out, a Noise session per app, and every stream inside one served by the API's own router. The Rust rules in [CLAUDE.md](../../../../CLAUDE.md) and the parent [README](../README.md) apply; the wire is in [`crates/proto/src/gateway.rs`](../../../proto/src/gateway.rs) and [`crates/link`](../../../link/src/README.md).

## Contents

| Path | Purpose |
|---|---|
| `setup.rs` | Setting the gateway up: `[gateway]` in `config.toml` at start, or the address and tokens pasted in Settings (checked against the gateway, the address in `gateway_settings`, the tokens sealed in `secrets.json`), started and stopped live |
| `tests.rs` | The refusals: which first byte opens which handshake, a link code spent by guesses or use, a stream only on a held link |
| `enroll.rs` | Add a machine: one-time codes and the install lines that carry them; answers a machine's code on the gateway's enroll path with a new reporter connection and the client token, audited under a fixed name; wrong codes spend nothing and are only counted |
| `pairing.rs` | Paired computers (`gateway_device`), the one-time pairing code behind the reveal code, unpairing, and the gateway's audit rows |
| `links.rs` | Links: the `link` table (a machine's Noise key and its reporter connection, apart from paired apps), the one-time link code behind the reveal code, unlinking, the stream opener SSH logins use, and their audit rows |
| `hub.rs` | Dials the gateway with the daemon token and backs off when it fails; per app, the `XX` handshake for a paired key or `XXpsk3` for the pairing code, refusing and kicking any other; relays reporters' readings through the reporter port's key check; a linked machine's key only against links, and only the daemon opens streams on a link |
| `admit.rs` | Who the hub lets in: the mode a channel's first message names, and each mode's key checked against its own table only, so an app key never opens a link and a machine key never reaches the API |
| `serve.rs` | Serves each tunnelled stream with the API router over an in-memory pipe, putting the daemon's own token on each request, since only a paired app can open one |
