# hestia-net

The HTTPS client every adapter shares. A device's certificate is pinned by its SHA-256 and checked inside the TLS handshake, so a key never goes to a machine pretending to be the device.

## Standards

Code here follows:

| Standard | What it governs |
|---|---|
| [Security](../../../.standards/docs/standards/core/security.md) | Pinned certificates, handshake signatures verified, no plain HTTP off this machine |
| [Error handling](../../../.standards/docs/standards/core/error-handling.md) | `NetError` tells a changed certificate from an unreachable device |

## Local rules

| Rule | Departs from | Why |
|---|---|---|
| Never accept a certificate without a pin, except `Pin::Learn` while testing a connection that is not saved | - | Home lab devices sign their own certificates, so pinning is the only check there is |
| Never log a header | - | Headers carry the device's key |

## Contents

| Path | Purpose |
|---|---|
| `lib.rs` | `Client` (GET, POST as a form or JSON, PATCH and DELETE, fixed headers, timeouts, size limit) and `NetError` |
| `pin.rs` | `Pin` (a fingerprint, learn while testing, or `Public` for a cloud API the Mozilla roots vouch for), `Trust` (what is pinned, what the device showed), the fingerprint format, and the rustls verifier |
| `tls.rs` | The TLS step in ureq's connector chain, built with the pinned verifier |
