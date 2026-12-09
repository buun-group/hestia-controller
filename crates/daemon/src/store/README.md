# store

Parts of `store.rs`, the daemon's SQLite database. Every API call waits on the one connection it holds, so each part keeps
its hold short.

## Contents

| File | Purpose |
| --- | --- |
| `history.rs` | The metric history: one sample per reading per minute at most, a week kept, old rows dropped through the `at` index every 15 minutes, and samples read back for a chart |
