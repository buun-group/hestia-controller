# Copy

Parts of `copy.rs`, split out to keep each file short. Every word the client writes lives here; `copy.rs` re-exports them, so callers write `copy::NAME`. The rules in [the client's README](../README.md) apply.

## Contents

| Path | Purpose |
|---|---|
| `gateway.rs` | Remote access through the Hestia Gateway: the settings section, pairing a computer, the connect form on another one |
| `fleet.rs` | The Compute agents section: keys, machines, limits, runs |
| `credentials.rs` | Saved credentials: their card and the add form's picker |
| `dashboards.rs` | The Dashboards page, and the starter dashboard New dashboard makes |
| `editor.rs` | The dashboard editor: the inspector beside the canvas, the tools on each widget, the choices |
| `group.rs` | A group's overview: what it holds, how those are doing, their readings added up |
| `guides.rs` | The setup guides, per adapter: steps with plain words and the commands to copy (Windows, Linux, Kubernetes, Proxmox, UniFi, reporter) |
| `brands.rs` | The icon picker: brand names as their owners write them, the glyphs' names |
| `kinds.rs` | The words for each kind of thing: providers, resources, health, steps, agents, approvals, themes |
| `links.rs` | A reporter machine's link through the gateway, and the SSH login that goes through it |
| `jobs.rs` | The Active jobs page: its heading, the empty state, a job's kind |
| `sessions.rs` | The Sessions page and its environments: fields, states, a session's name |
| `notifications.rs` | Desktop notifications and channels: the settings section, the form, how to get each URL |
| `reveal.rs` | The reveal code: its settings section, the eye's prompt, the secret it shows |
| `settings.rs` | The settings dialog's sections, and updates: the status, the channel, the pop-up and its toasts |
| `sidebar.rs` | The sidebar: renaming a connection, and choosing which rows it shows |
| `commands.rs` | The built-in quick commands, by tab: Docker, Kubernetes, GitHub runners, WSL, Linux and Windows (PowerShell) |
| `terminal.rs` | The words for SSH logins, their form and open terminals |
