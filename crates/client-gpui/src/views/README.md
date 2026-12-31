# Views

The window's drawing: functions that turn the workspace's state into GPUI elements. They read state and call workspace methods; they never call the daemon or hold state of their own.

## Standards

Code here follows:

| Standard | What it governs |
|---|---|
| [Copy](../../../../.standards/docs/standards/core/copy-style.md) | Words from `copy.rs`, sentence case, plain language |
| [Code organisation](../../../../.standards/docs/standards/core/code-organisation.md) | One pane per file; shared parts in `kit.rs` |

## Local rules

| Rule | Departs from | Why |
|---|---|---|
| A view draws any provider's resources generically, by `ResourceKind`, `Unit` and `ActionSpec` | - | A new adapter must need no view change |
| Every destructive action goes through `confirm.rs` | - | Required by the brief's security rules; the daemon refuses it unconfirmed anyway |
| An agent's destructive request is confirmed by Approve and run in `approvals.rs`, not `confirm.rs` | The rule above | The approval card already names the action, the resource, the agent and its reason; a second dialog would only repeat it |
| Status is said in words, never decorated: no live pill, no middle dots or ellipses; a dot marks only a row that needs a look | - | The owner's call: decoration on calm state reads as noise |
| Anything floating (peeking sidebar, settings and palette, confirmation, update corner) is `deferred` with a priority: 1, 2, 3, 4 | - | So each paints over the one below it |
| Every moving mark goes through `mark::moving`, which honours Reduce motion; its keyframes match `tools/brand/motion.mjs` | - | One motion language in the window, the README and the web |
| A pane that paints its own background at a window corner rounds it through `frame::Corners` | - | GPUI clips to rectangles, so a square background would poke out past the rounded window |

## Contents

| Path | Purpose |
|---|---|
| `mod.rs` | `Render` for the workspace: title bar, sidebar, main pane, confirmation; the startup loader and the offline state |
| `titlebar.rs` | Mark (Refreshing while a refresh runs), sidebar toggle, the search pill that opens the command palette, refresh, settings, help (opens the repository), a green update button while a newer release is out (opens Settings at Updates), and window controls where the app draws them; every icon button has a tooltip |
| `sidebar.rs` | The pages by category under headings with icons (`sidebar/nav.rs`: Overview; Monitoring with Alerts and Active jobs, counts or a dot; Automation with AI agents and Sessions; Setup with Connections and Credentials), open Terminals (a dot while live), then providers by family under their heading and icon, with their resources as a folding tree; collapses to a rail that peeks open on hover |
| `tree.rs` | A provider's resources in tree order, folded children left out |
| `enroll.rs` | Connections, Add a machine: one-time install lines for Linux and macOS and for Windows, each with Copy |
| `security.rs` | Settings, Security: the reveal code (set or change it) and the terminal lock it turns on and off |
| `gateway.rs` | Settings, Remote access: the daemon's gateway link, a one-time pairing code for the reveal code, the paired computers with Unpair; on a remote window, which gateway and Forget |
| `fleet.rs` | Settings, Compute agents: the Claude and git tokens, the machines lent with their caps (the ones the daemon says can start sandboxes), the repositories agents may use without asking, the limits per agent, the recent runs with Stop |
| `footer.rs` | The sidebar's foot: the Buun Group logo, the version, and the tools to fold or unfold every device and pin the sidebar |
| `devices.rs` | The sidebar's devices: each provider's header and its resources as a tree that folds |
| `settings.rs` | The settings dialog over the dimmed window, as buun-mail's: sections down the left (General: theme Light or Dark, Reduce motion; Updates: version, Check now, Install, What's new, the Stable or Beta channel; Security: the reveal code); close button, a click outside or Escape closes it |
| `update.rs` | The lower right corner: the update pop-up while a newer release is out and not dismissed (Install, What's new, dismiss), and the toast for a check or an install |
| `saved.rs` | On a connection or SSH login row: its icon (opens the picker of brand logos and glyphs) and the eye (asks the reveal code, then shows the secret with Copy and Hide) |
| `overview.rs` | Summary tiles, provider cards with headline readings, recent activity |
| `contents.rs` | A group's overview on its page: tiles for what it holds and how they are doing, shared numbers added up, a chart of each shared reading added up, a card for each child |
| `dashboard.rs` | The Dashboards page: the picker and buttons, what the daemon said about the last save, the widgets on their grid |
| `dashboard/widgets.rs` | One dashboard widget as a card: a stat, gauge, charts, table, health dots, alerts or words |
| `detail.rs` | One resource: header, readings, details (each with a copy button on hover), history charts, actions and the last outcome |
| `chart.rs` | The History card: each reading as an area chart over 1h, 24h or 7d with its low and high; hover marks the nearest sample with its value and age |
| `palette.rs` | The command palette over the dimmed window: search field, rows by group with the chosen one raised, the keys along the foot |
| `alerts.rs` | The alerts page: Now (worst first, Open, Mark seen, Mark all seen) and Lately (resolved in the last 30 days) |
| `bell.rs` | The title bar's bell: unseen count (red when critical), and its panel of open alerts; a row opens its resource; the foot opens the alerts page or notification settings |
| `confirm.rs` | The confirmation dialog for destructive actions, with the reveal code when the lock asks for it |
| `approvals.rs` | Agents' destructive requests waiting for the person, above every pane, with what each would really do: Approve and run (with the reveal code), or Deny |
| `effects.rs` | What a deploy or an agent's start would really do, line by line with the risks marked, and its exact content in a box that scrolls |
| `connections.rs` | The connections page: add a device (pick, fill in, test, trust the certificate), every connection with its health, Remove, Trust new certificate, then the SSH logins card |
| `credentials.rs` | Saved credentials: their own page, reached from the sidebar and the palette (list, Remove, the form that keeps one) and the add form's picker, which stands a line in for the key field |
| `import.rs` | The import card: choose or type a manifest, its plan step by step, Apply (pressed twice when steps change what runs), what came of it |
| `agents.rs` | The AI agents page: connect an agent, its one-time setup, connected agents with Revoke, recent decisions |
| `frame.rs` | The window's frame where the app decorates itself: rounded corners, shadow, resize grips on every edge and corner (reaching inside the edge, since some compositors crop the shadow); the paper grain over everything |
| `mark.rs` | The Hestia mark, still, in its moves (Refreshing, Updating) and the startup intro (arrives, then breathes), and the logo: the mark as the H, then "estia"; still when Reduce motion is on |
| `offline.rs` | The main pane before the daemon first answers: why, and for a refused key the likely cause, steps, Try again and Copy address |
| `notify.rs` | Settings, Notifications: the desktop switch, the channels with their last result, Send test and Remove, the add form |
| `ports.rs` | The SSH form's port field: type a port or pick a common one (SSH, RDP, VNC, WinRM, Telnet) from its list; a port that is not SSH says so |
| `shells.rs` | SSH logins: the card on the connections page (Open terminal, Forget), the form (New key, Key file, Password; test, the host key, Trust and save), and the Open terminal or Set up SSH row on a machine's page |
| `terminal.rs` | An open terminal: header (title, state, Reconnect, full screen, close) over the grid, which takes every key; drag to select, Ctrl+Shift+C and V, wheel scrolls back. Full screen hides the title bar and sidebar. The panel at the foot of the window holds a terminal while you move between pages: fold it to a bar, drag its edge, or open it as a page again. `terminal/grid.rs` reads alacritty's cells into runs and paints each at its own column; `terminal/menu.rs` draws the quick command menu and the locked terminal's code prompt |
| `through.rs` | The connection form's choice of route: straight to the address, or through one of the saved SSH logins |
| `glyphs.rs` | A resource's logo (its `brand`, from the adapters' logos or the picker's Simple Icons) or its kind's glyph; the glyph on a reading's label and on each detail row, picked from its key or label words |
| `guide.rs` | The setup guide dialog: one step at a time with dots, the command in a block with Copy, Back and Next; Esc or the backdrop closes it |
| `sessions.rs` | The Sessions page: New session (repository, branch, first message, machine), the sessions with Open and Stop, agents working alone |
| `environments.rs` | The Sessions page's environments card: each repository's setup command and variable names with Remove, and the fields to keep one, with the graphics tools switch |
| `jobs.rs` | The Active jobs page: each resource at work, its logo, where it runs, its kind, how long, its CPU and memory; a click opens it |
| `kit.rs` | Icons, pills, cards, buttons, switches, gauges, tooltips (a plate that fades in, with shortcut key chips), the fold caret, the busy arrow and busy primary button, motion durations; `kit/icons.rs` the icon-led pieces: card headings with an icon, buttons with an icon, a row's icon square, the dashed empty state; `kit/skeleton.rs` skeleton blocks, lines and rows that pulse slowly while a page waits (still under reduce motion) |
| `link.rs` | The link card on a reporter machine's page: status, a link code with the reveal code, the command to run on the machine, unlinking |
