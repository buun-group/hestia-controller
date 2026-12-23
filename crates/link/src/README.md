# Link

The gateway link: the WebSocket to the self-deployed Hestia Gateway (`infra/gateway`), Noise between an app and the daemon, the streams inside a session, and the app's local proxy. The Rust rules in [CLAUDE.md](../../../CLAUDE.md) apply; the gateway's wire is in [`crates/proto/src/gateway.rs`](../../proto/src/gateway.rs).

## Contents

| Path | Purpose |
|---|---|
| `lib.rs` | The crate's errors, in words that say what to do; the welcome the daemon seals first; hex helpers |
| `socket.rs` | Dials the gateway: TLS checked against the Mozilla roots on ring, the role's bearer token; plain `ws://` only to this machine |
| `noise.rs` | Key pairs, the `XX` handshake for a paired app and `XXpsk3` for pairing, and the sealed session after it |
| `proof.rs` | How a window tells its own daemon from another program on the port: a fresh challenge, signed with the API token |
| `code.rs` | One-time pairing codes: made, read forgivingly, and turned into the pairing handshake's key |
| `machine.rs` | The reporter's end of a link: linking with a one-time code, then joining each stream the daemon opens to this machine's SSH server on loopback, and nothing else |
| `mux.rs` | The frames of the streams inside one session: open, data, close |
| `pump.rs` | Moves one stream's bytes between a local connection and the session's frames |
| `app.rs` | The app's end: pairing, and the loopback proxy (with its state) that carries every HTTP connection through one session; dropping it stops it |
| [`app/`](app/README.md) | The app's handshake and the running session |
