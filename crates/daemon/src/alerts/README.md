# Alerts

What the daemon works out after each poll, split from [`alerts.rs`](../alerts.rs), which opens, updates and resolves the alert rows. The Rust rules in [CLAUDE.md](../../../../CLAUDE.md) and the parent [README](../README.md) apply.

## Contents

| Path | Purpose |
|---|---|
| `rules.rs` | What is wrong now: a provider not answering, a resource down or degraded, a reading near its limit |
| `settle.rs` | What alerts remember between polls: a change must last two minutes, and a problem back within 30 minutes of resolving reopens its alert quietly |
