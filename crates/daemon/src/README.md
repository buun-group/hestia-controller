# controllerd

The headless daemon: reads `config.toml`, builds the providers, polls them, keeps the audit log and metric history in SQLite, serves the `/v1` API, and serves AI agents over MCP at `/mcp`. Credentials live here and nowhere else.

## Standards

Code here follows:

| Standard | What it governs |
|---|---|
| [Security](../../../.standards/docs/standards/core/security.md) | Token auth on every route but health, loopback only until TLS, constant-time token compare |
| [Observability](../../../.standards/docs/standards/core/observability.md) | Every action is an audit row, never only a log line; logs carry ids, never tokens |
| [Error handling](../../../.standards/docs/standards/core/error-handling.md) | `DaemonError` says what to fix; logged once, in `main` |
| [Environment and secrets](../../../.standards/docs/standards/core/env-secrets.md) | Secrets come from environment variables the config names, or from the app into `secrets.json`; never the config file, never the database, never an answer |

## Contents

| Path | Purpose |
|---|---|
| `quick.rs` | The terminal lock (the reveal code before any terminal opens, checked and audited like a reveal; also before a confirmed action or manifest while the lock is on) and quick commands, lines the terminal types in one click |
| `linked.rs` | A Linux or Windows machine connection's own SSH login, offered as a terminal (`connection:<id>`) so its page opens one without a second login; read from the connection each time |
| `gateway.rs` | The Hestia Gateway link's shared state (where it points, up or down and why, the running link, the pairing code) and `GET /v1/gateway` |
| `gateway/` | The socket to the gateway and the streams paired apps open; see its README |
| `monitor.rs` | Installs `hestia-reporter` on a login's machine over SSH and adds its reporter connection with a new key, sent on the script's standard input; a failed install takes the connection away; both audited |
| `main.rs` | Starts everything: config, token, secrets key, providers, store, poller, API, graceful shutdown; `--forget-reveal-code` clears the reveal code and exits; with no `--config` it uses `paths.rs` |
| `config.rs` | `config.toml`'s shape and its safety checks |
| `registry.rs` | The only place that knows which adapters exist: builds them from `[providers]` and from the app's connections, and holds the live list |
| `registry/specs.rs` | The words the app's add form shows for each adapter: address, account, key, where to find them |
| `registry/through.rs` | A device reached through a saved SSH login: opens the tunnel, points the adapter at it, and keeps it for as long as the provider lives |
| `reporters.rs` | The reporter port: a second listener, HTTPS only and allowed beyond loopback, with one route, `POST /v1/report/{id}`, checked against that reporter connection's key |
| `reporters/tls.rs` | Its certificate, made once with `rcgen` and kept sealed in `secrets.json`, and a listener that finishes each handshake on its own task |
| `connections.rs` | The owner's routes for connections: test (reads the certificate and sends no key, or tries the key against a trusted one), add (tested with the trusted one), re-pin, remove; restores them at startup |
| `connections/rename.rs` | `PATCH /v1/connections/{id}`: renames a connection added in the app, keeping its id and history |
| `credentials.rs` | The owner's routes for saved credentials (list, keep, forget): the row in `credential`, the key sealed as `credential:<id>`; `fill` gives a test or add that names one its user and key, so the key never travels to the window; an address the key was not used at before takes the reveal code, then is kept in `credential_address` |
| `dashboards.rs` | Dashboards: the owner's routes and the storage MCP's dashboard tools share; YAML kept as written, saves and removals audited |
| `dashboards/check.rs` | Reading a dashboard's YAML and checking it: unknown fields and types refused, spans and ranges checked, each error saying what to fix |
| `dashboards/tools.rs` | The MCP tools for dashboards: the guide, list, get, check and save (as the agent, audited) |
| `saved.rs` | The `connection` table: devices added in the app, without keys |
| `shells.rs` | The owner's routes for SSH logins: make a key pair (held in memory until kept), test (reads the host key without logging in, or logs in against a trusted one), keep (tested with the trusted one), remove |
| `hosts.rs` | The `shell` table: SSH logins without their secrets, which `secrets.json` keeps as `shell:<id>` |
| `terminal.rs` | `GET /v1/shells/{id}/terminal`: logs in, upgrades the request, carries keys, sizes and output as frames; audits open and close |
| `secrets.rs` | Keys of app connections and SSH logins in `secrets.json` beside `hestia.db`: sealed, owner-only, written atomically; a plain file from before is sealed on first start |
| `paths.rs` | Where an installed daemon keeps its files with no `--config`: a config written on first start in the platform's config folder, storage in its data folder |
| `service.rs` | `--install-service` and `--uninstall-service`: the daemon from boot where allowed (a startup task after one admin prompt on Windows, a lingering systemd user unit on Linux), else at login (Run key, macOS launch agent) |
| `seal.rs` | The secrets key (from `HESTIA_SECRETS_KEY`, or a key file outside the storage folder, made on first start) and ChaCha20-Poly1305 sealing; HMAC for the reveal code; the owner-only storage folder |
| `reveal.rs` | The reveal code: set or change it, and `POST /v1/reveal/secret`, the one route that answers a kept secret; five wrong codes lock it for 15 minutes, each counted before it is compared; `require` asks for the code on other routes; every try audited; owner token only |
| `icons.rs` | The `icon` table and `PUT /v1/icons`: the icon chosen for a connection or SSH login, filled into their lists |
| `poller.rs` | Polls every provider on the interval or after an action; a slow or failing one never holds up the rest |
| `api.rs` | The HTTP API from `hestia-proto`: the router, owner-token auth, snapshot, actions, execute, audit log |
| `run.rs` | Running an action, the one way every caller does it: offered now, confirmed if destructive, audited before it runs and again with its outcome, poller woken. Also deploying one manifest object, always confirmed and audited |
| `audit.rs` | Who a call names itself as, cleaned for the log, and one audit row for a decision or a change of access |
| `manifest.rs` | The manifest file's shape: connections (keys by environment variable only), deploy, actions; read with size and step limits |
| `import.rs` | `POST /v1/import`: plan every step, then apply in order; never applies a manifest with a failed step or unconfirmed changes, nor sends one of Hestia's own keys |
| `steps.rs` | Applying one manifest step; for an agent, a deploy or destructive action becomes an approval carrying the object and what it would really do |
| `admin.rs` | The owner's routes for agents (allow in, revoke) and approvals (list, deny, and approve and run, which takes the reveal code and the digest of what the owner read) |
| `agents.rs` | Agent tokens: made once, only their SHA-256 kept, revocable |
| `approvals.rs` | Destructive actions and deploys agents asked for, waiting for the owner, each with what it would do and a digest of it; decided once; lapse after 30 minutes |
| `guards.rs` | Tests only: the refusals that hold across modules, through the handlers a request reaches |
| `channels.rs` | Notification channels: list, add (URL sealed as `notify:<id>`), test, remove |
| `mcp.rs` | The MCP endpoint: agent-token auth, local-origin check, JSON-RPC (`initialize`, `ping`, `tools/list`, `tools/call`) |
| `notify.rs` | Sends alerts that open, turn critical or resolve to each channel that wants them (ntfy, Discord, Slack, webhook) |
| `tools.rs` | The tools agents call; a destructive `run_action` files an approval, never a run; `plan_manifest` and `apply_manifest`; `list_alerts` |
| `store.rs` | SQLite: the audit log, seven days of metric samples, and the agent, approval, connection, shell and icon tables; adds columns an older database lacks |
| `token.rs` | The API token: from the environment, or generated into the storage directory, owner-only |
| `updates.rs` | Asks GitHub twice a day for a newer stable Hestia release, for the app's update button (`[updates] check = false` turns it off), and `POST /v1/updates/check` on the window's channel, stable or beta |
| `alerts.rs` | After each poll: opens an alert for a provider not answering, a resource down or degraded, or a reading near its limit (90% warns, 95% is critical; 80 and 90 °C); resolves it when it ends; `GET /v1/alerts`, `POST /v1/alerts/ack`; the snapshot carries the open ones |
| `alerts/rules.rs` | What counts as a problem: provider not answering, resource down or degraded, reading near its limit |
| `history.rs` | `POST /v1/history`: a resource's readings over the last hour, day or week, from the kept samples, for the window's charts |
| `download.rs` | `POST /v1/updates/download`: this machine's installer for a release (`hestia_net::installer`), saved to `updates/` in the data folder; for windows older than the one that fetches its own |
| `error.rs` | `DaemonError` |
| `fleet.rs` | Compute agents: Claude agents started over MCP on lent machines, in sandboxes; the image tag and helpers. Its parts are in `fleet/` |
