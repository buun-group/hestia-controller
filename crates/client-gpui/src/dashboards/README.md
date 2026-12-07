# Dashboards

What the Dashboards page works out, split from [`dashboards.rs`](../dashboards.rs), which holds its state. The Rust and UI rules in [CLAUDE.md](../../../../CLAUDE.md) and the parent [README](../README.md) apply.

## Contents

| Path | Purpose |
|---|---|
| `eval.rs` | What each widget shows, from the snapshot: the resources a selector picks, a stat's number, a gauge's share, a table's cells. Pure, tested |
| `shape.rs` | What the editor does to widgets: a new one of each type, changing type and keeping what carries over, moving one, stepping its width. Pure, tested |
| `options.rs` | What the inspector offers, read from the lab: kinds a provider has, readings the picked resources carry, facts for table columns. Pure, tested |
| `edit.rs` | Changing a dashboard on the canvas: the draft, the chosen widget, the inspector's text fields, and each change saved a moment after the last |
