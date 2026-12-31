# fleet

Compute agents: Claude agents the owner's Claude starts over MCP on the machines the owner lent, each in a sandbox
that clones a repository, works on its own branch, pushes it and reports. See
[docs/compute-agents.md](../../../../docs/compute-agents.md).

Governed by the [core standards](../../../../.standards/docs/standards/core/index.md) and the Rust rules in
[CLAUDE.md](../../../../CLAUDE.md).

## Contents

| File | Purpose |
|---|---|
| `runs.rs` | The `agent_run` and `fleet_settings` tables |
| `spawn.rs` | Checking an ask, placing it on the idlest machine that fits, recording it and its audit line, building the image and starting the sandbox in the background; over the cap or for a repository not listed, an agent's ask becomes an approval; stopping a run |
| `watch.rs` | Following live runs to their end, reading the report and the `HESTIA_RESULT` line, removing the sandbox; what a running agent said last, with the tokens it was given taken out |
| `tools.rs` | The MCP tools: `list_compute`, `spawn_agent`, `wait_agent`, `agent_status`, `list_agents`, `cancel_agent` |
| `place.rs` | Which lent machines may take a run, idlest first, and why none can |
| `attach.rs` | Sessions: starting an interactive one for the owner, and the terminal stream that attaches the window to it, audited on open and leave |
| `environments.rs` | Each repository's environment: a setup command and variables, values sealed in `secrets.json` as `fleet:env:<repo>`, handed to its sandboxes; whether they get the graphics tools; which repositories need no asking |
| `github.rs` | Sign in with GitHub (device flow): asks GitHub for a code, waits for the owner to enter it, keeps the token as the git token and the account (login, organisations) in `github_account`; signing out forgets both |
| `oauth.rs` | GitHub's side of the device flow: ask for a code, poll for the token, read the login and organisations |
| `account.rs` | The `github_account` table: who the git token belongs to, when it came from signing in |
| `routes.rs` | The owner's API: the limits and the listed repositories, the Claude and git tokens (in, never out), stopping a run |

## Rules here

- The Claude and git tokens live in `secrets.json` as `fleet:claude` and `fleet:git`. They reach a sandbox only
  through an env file written from standard input on the machine (`provider-host/src/docker.rs`), never a command line,
  and no API answer carries them.
- Sign in with GitHub needs only the OAuth app's client id (`[github] client_id`, public). No client secret is kept,
  so the daemon cannot revoke the token; signing out forgets it, and the owner revokes it on GitHub.
- An agent never goes over the owner's cap by itself: over it, its ask becomes an approval.
- A sandbox with graphics tools (`fleet.rs`, `deploy/agent/graphics.dockerfile`) is its own image, with more shared
  memory and the machine's graphics card. It keeps every limit the plain one has: no capability or privilege is added
  for a browser, which is why Chromium starts with `--no-sandbox` inside it.
- Every start and stop writes an audit line.
