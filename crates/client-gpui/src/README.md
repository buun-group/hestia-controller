# Desktop client

Hestia's window, in GPUI. It shows what controllerd reports and asks controllerd to act; it never talks to hardware and holds no device credentials.

## Standards

Code here follows:

| Standard | What it governs |
|---|---|
| [API clients](../../../.standards/docs/standards/core/api-clients.md) | `api.rs` is the one module that calls the daemon; every failure becomes a `ClientError` sentence |
| [Copy](../../../.standards/docs/standards/core/copy-style.md) | Every word the client writes comes from `copy.rs` |
| [Code organisation](../../../.standards/docs/standards/core/code-organisation.md) | State in `workspace.rs`, drawing in `views/` |

## Local rules

| Rule | Departs from | Why |
|---|---|---|
| Only `theme.rs` writes a colour, using the `@buun-group/ui` token names | - | The window reads as a Buun Group product, the same as buun-mail |
| Copy lives in `copy.rs` constants, not a locale file | core i18n (locale files and `t()`) | GPUI has no i18next; `copy.rs` is the single place a translation layer will read from |
| Network calls run on GPUI's background executor, never on the window's thread | - | GPUI has its own executor, not tokio; a blocking call on the main thread freezes the window |
| Icons are Phosphor Light, named through `assets::Icon` | - | The set buungroup.com and buun-mail use |
| Product logos are Simple Icons, named through `art::Logo`, in their brand colour from `Theme::logo` | Phosphor only | A connection reads at a glance as the product it is; the colour falls back to the text colour where it would not show |

## Contents

| Path | Purpose |
|---|---|
| `main.rs` | Opens the window: fonts, assets, shortcuts (Ctrl or Cmd+B sidebar, Ctrl or Cmd+R refresh, Ctrl or Cmd+, settings, Escape; none of them inside a terminal, whose keys all go to the shell), client-drawn decorations |
| `workspace.rs` | The lab's state: polling, refresh on demand, the startup loader's timing, selection |
| `actions.rs` | Running actions: the selected resource's actions, the confirmation a destructive one waits for, the outcome |
| `github.rs` | Sign in with GitHub for compute agents: starts the device flow, opens GitHub with the code on the clipboard, watches until approved; the token never reaches the window |
| `guide.rs` | The setup guide dialog's state: which device's guide is open and at which step |
| `highlight.rs` | Colouring for the guides' commands: splits a line of shell, PowerShell or TOML into commands, flags, strings, variables, comments and operators; `theme/syntax.rs` colours them |
| `gateway.rs` | Remote access through the Hestia Gateway: pairs this computer once, keeps the pairing owner-only beside the preferences, and runs the loopback proxy every API call and terminal goes through |
| `gateway/enroll.rs` | Add a machine's state, and asking the daemon for a code and its install lines |
| `gateway/settings.rs` | Settings, Remote access on the daemon's machine: reads the link, sets the gateway up or turns it off, makes pairing codes and unpairs |
| `fleet.rs` | Compute agents: the settings section's state; lending machines, the limits, sending the Claude and git tokens once (the field is emptied after), stopping a run |
| `drawer.rs` | The sidebar as a drawer: its dragged width (kept in `prefs.json`), the pin that keeps it open or folds it, and folding every device shut or open at once |
| `chrome.rs` | The window's own state: sidebar collapsed or peeking, settings popover, theme, Reduce motion, folds; the choices kept in `prefs.json` in the platform's config folder |
| `api.rs` | The controllerd client (`HESTIA_URL`, `HESTIA_API_TOKEN` or the daemon's token file; `.hestia/api-token` in a debug build only); `api/shells.rs` the SSH login calls, `api/saved.rs` icons and the reveal code, `api/stream.rs` the terminal stream (an HTTP upgrade to `hestia-terminal`, framed both ways) |
| `shells.rs` | SSH logins: the saved ones, the form (new key, key file read once, or password), test, trust the host key, save then open a terminal, forget (two presses). `shells/submit.rs` builds the request and handles test and save |
| `terminal.rs` | Open terminals: an alacritty grid per session fed by the daemon's stream, sized to its view, reconnect, close, full screen. `terminal/link.rs` opens and reads the stream on the background executor; `terminal/input.rs` keys, paste, copy, scroll, select |
| `marks.rs` | The icons an owner may choose for a connection or SSH login (brand logos and Phosphor glyphs), by the name the daemon keeps; setting one |
| `notifications.rs` | Desktop notifications for new alerts while the window is behind others (notify-rust), and the daemon's notification channels: load, test, add, remove |
| `remote.rs` | Remote Desktop to a Windows machine: starts the system's RDP client (mstsc, Remmina or FreeRDP, Windows App) on the connection's address |
| `rename.rs` | Renaming a connection from the sidebar: double click its name, Enter saves it on the daemon, Escape keeps the old one |
| `rollup.rs` | What a group holds, rolled up from its children: healths counted, shared readings and numeric facts added up, histories summed for one chart. Pure, tested |
| `reveal.rs` | The reveal code: the eye's prompt, the secret on screen for 30 seconds then dropped, Copy, and setting or changing the code in Settings |
| `history.rs` | The open resource's readings over time: loaded when its page opens or the range (1h, 24h, 7d) changes, and every 30 seconds while open |
| `palette.rs` | The command palette (Ctrl+K, Cmd+K): every page, resource and command, and the open resource's actions; fuzzy match that favours word starts; arrow keys and Enter |
| `sessions.rs` | Sessions: starting one, watching where they stand while the page shows, opening a running one in a terminal tab, keeping environments; the sidebar's count |
| `jobs.rs` | Active jobs: every resource whose `job` is set, with its machine and its CPU and memory readings, longest running first; the sidebar's count |
| `alerts.rs` | Alerts: the open ones from each snapshot (the sidebar's count), a toast for a new one, the alerts page's list, Mark seen |
| `updater.rs` | Updates: checks the chosen channel (Stable, or Beta too) on connecting and every 12 hours or on Check now; Install downloads the installer from the release and checks it in the window, never from a path the daemon names, then on Windows runs it with only a progress bar (`/P /R`) and closes, so the setup installs and reopens the new version with nothing to click; elsewhere opens it; the pop-up's dismissal per version; toasts |
| `web.rs` | Opens a page the daemon named, only when it is on GitHub, since the system would open a program just as well |
| `launch.rs` | An installed window starts its own daemon: when none answers, it runs the `controllerd` beside it with `--install-service` (never in a debug build, with `HESTIA_URL` set or with `HESTIA_NO_AUTOSTART`); the installed daemon's token file; `hestia --start-daemon`, which the Windows Run key uses to start controllerd with no console |
| `keys.rs` | A key press as the bytes an xterm sends: control characters, Alt as Escape, cursor keys in the shell's cursor mode, function keys |
| `agents.rs` | AI agents and approvals: polled beside the snapshot; connect, copy setup, revoke (two presses), approve with the reveal code or deny; the setup snippets |
| `connections.rs` | Connections and the add form: test, trust the certificate, add, remove (two presses), trust a renewed certificate (two presses). The key field is emptied once the daemon has it |
| `credentials.rs` | Saved credentials: the page, the list, the form that keeps one (the key goes once, then the field empties), and the add form's choice of one, which fills the account and sends only the credential's id |
| `dashboards.rs` | The Dashboards page's state: the list, the open dashboard, making one, editing it in the person's editor (saved on each change), removing it, and chart history |
| `dashboards/eval.rs` | What a dashboard's widgets show, from the snapshot: the resources a selector picks, stats, gauges, table cells. Pure, tested |
| `import.rs` | Importing a manifest: choose a file (or type its path where there is no file picker), the daemon's plan, apply with a second press for changes |
| `input.rs` | A one-line text field on GPUI's input handler: typing, IME, selection, clipboard; masked fields show dots and refuse copy |
| `line.rs` | The text field's painted line (text, selection, caret) and its box |
| `links.rs` | A reporter machine's link on its page: status, a link code made with the reveal code, unlinking, and the SSH form that goes through it |
| `theme.rs` | Buun Group tokens for light and dark, and the card, plate, well and dialog shadows; `theme/terminal.rs` the terminal's sixteen ANSI colours per theme, xterm's 256 and the selection wash; `theme/syntax.rs` the guide commands' colours, from the same ANSI hues; `theme/brands.rs` the brand logos the picker offers and their colours |
| `assets.rs` | Bundled Geist fonts, Phosphor icons, the Hestia mark's halves and wordmark (from `pnpm brand`) and the Buun Group logo; `Icon`, in `assets/icon.rs` |
| `art.rs` | The Hestia mark, the Buun Group logo, the grain, and product logos (Simple Icons, CC0) by brand, tinted by `Theme::logo` |
| `format.rs` | Sizes, rates, temperatures, durations and ages as text |
| `copy.rs` | Every word the client writes; `copy/kinds.rs` holds the words for each kind of thing (providers, resources, health, steps), `copy/terminal.rs` the words for SSH logins and terminals, `copy/brands.rs` the icon picker's names, `copy/reveal.rs` the reveal code's words, `copy/settings.rs` the settings dialog's and updates' words |
| `views/` | The drawing. [Its README](views/README.md) |
