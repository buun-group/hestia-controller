# Terminal

Parts of `terminal.rs`, the window's open terminals. The rules in [the client's README](../README.md) apply.

## Contents

| Path | Purpose |
|---|---|
| `link.rs` | Opens a terminal's stream through `api.rs`, then reads it on the background executor until it ends, handing each frame back to the window |
| `input.rs` | Keys, paste (bracketed when the shell asks), copy, scrolling (arrows in a full-screen program), selecting, and the cell under the pointer |
