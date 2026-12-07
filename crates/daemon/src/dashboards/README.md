# Dashboards

The daemon's dashboards: YAML checked and kept in the `dashboard` table, served to the app and to agents. The Rust rules in [CLAUDE.md](../../../../CLAUDE.md) and the parent [README](../README.md) apply; the schema is in [`crates/proto/src/dashboards.rs`](../../../proto/src/dashboards.rs) and the reference in [docs/dashboards.md](../../../../docs/dashboards.md).

## Contents

| Path | Purpose |
|---|---|
| `check.rs` | Reading a dashboard's YAML and checking it: unknown fields and types refused, spans and ranges checked, each error saying what to fix. Pure, tested |
| `tools.rs` | The MCP tools: the guide, list, get, check and save (as the agent, audited). Its tests check every example in the guide and the app's starter dashboard |
| `yaml.rs` | Writing a dashboard the app's editor built out as YAML: block style, the reference's key order, defaults left out, strings quoted only where needed. Pure, tested by reading each back |
