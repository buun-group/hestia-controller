# Terminal

Parts of `terminal.rs`, the window's open terminals. The rules in [the client's README](../README.md) apply.

## Contents

| Path | Purpose |
|---|---|
| `link.rs` | Opens a terminal's stream through `api.rs`, then reads it on the background executor until it ends, handing each frame back to the window |
| `input.rs` | Keys, paste (bracketed when the shell asks), copy, scrolling (arrows in a full-screen program), selecting, and the cell under the pointer |
| `dock.rs` | Where a terminal sits: its own page, the whole screen, or the panel at the foot of the window, folded to a bar or dragged taller |
| `quick.rs` | The terminal lock's prompt (the reveal code, sent once and dropped) and quick commands: load, type one in without Enter, keep, forget; and the lock switch in Settings |
| `monitor.rs` | The Install monitoring card: ask, have the daemon install the reporter over the terminal's login (the key never comes here), ask for the reveal code when terminals are locked, show how it went |
