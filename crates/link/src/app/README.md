# App

The app's end of the gateway, behind `app.rs` (pairing, the proxy and its state). The parent [README](../README.md) applies.

## Contents

| Path | Purpose |
|---|---|
| `handshake.rs` | The Noise handshake as the app, with its mode byte (paired or pairing); a close from the daemon reads as a wrong code or a refusal |
| `session.rs` | The running proxy: the gateway socket with backoff, a session again each time the daemon comes back, every local connection as a stream, pings, and stopping for good once refused |
