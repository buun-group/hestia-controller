# Connections

Routes for connections added in the app, split from [`connections.rs`](../connections.rs). The Rust rules in [CLAUDE.md](../../../../CLAUDE.md) and the parent [README](../README.md) apply.

## Contents

| Path | Purpose |
|---|---|
| `rename.rs` | `PATCH /v1/connections/{id}`: renames a connection, keeping its id, history, alerts and icon, and rebuilds its provider under the new name |
