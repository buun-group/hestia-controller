# Terminal view

Parts of `terminal.rs`, which draws an open terminal. The rules in [the views README](../README.md) apply.

## Contents

| Path | Purpose |
|---|---|
| `grid.rs` | Reads alacritty's cells into runs and paints each at its own column |
| `install.rs` | The Install monitoring card: what it will do, the reveal code when terminals are locked, the wait, and how it went |
| `menu.rs` | The quick command menu (pick one to type it in; save a new one with its icon) and the locked terminal's code prompt |
| `panel.rs` | The panel at the foot of the window: a grab strip with the row-resize pointer and a grip that lights up (drag to resize, double click for the default height), the folded bar, and the glide between them |
