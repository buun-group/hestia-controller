# API

Parts of `api.rs`, the one module that calls controllerd. Every call blocks, so it runs on GPUI's background executor; every failure is a `ClientError` sentence. The rules in [the client's README](../README.md) apply.

## Contents

| Path | Purpose |
|---|---|
| `shells.rs` | SSH logins: list, make a key, test, save, forget. A secret is sent on test and save only |
| `saved.rs` | Set a connection's or login's icon; the reveal code's state, setting it, and revealing a kept secret for it |
| `stream.rs` | A terminal's stream: a raw HTTP/1.1 upgrade to `hestia-terminal` (ureq cannot upgrade), then frames each way: data, resize, closed |
