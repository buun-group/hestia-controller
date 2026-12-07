# Dashboard views

The Dashboards page's widgets, split from [`dashboard.rs`](../dashboard.rs), which draws the page and its grid. The UI rules in [CLAUDE.md](../../../../../CLAUDE.md) and the parent [README](../README.md) apply: colours from `theme.rs`, words from `copy.rs`.

## Contents

| Path | Purpose |
|---|---|
| `widgets.rs` | One widget as a card: a stat, gauge, charts (the history chart, one per resource), table, health dots, alerts or words |
| `inspector.rs` | The panel beside the canvas while editing: the page's name and widgets to add, or the chosen widget's type, title, width, what it picks, its reading and options, as chips |
| `choices.rs` | The inspector's choices for the options some types have (table columns, how a number combines, chart range, which alerts), and the chips they are drawn with |
