# Hestia Gateway

A small relay you deploy on a free Cloudflare account. The daemon dials out to it, so `controllerd` keeps listening on
loopback only and your network has no open ports. The desktop app on any other PC, and reporters on any VM, reach the
daemon through it. It is one Worker and one Durable Object, and it only relays.

```
 desktop app (any PC) ──┐
                        ├──▶  hestia-gateway.<you>.workers.dev  ◀── controllerd dials out
 reporters (any VM) ────┘                                          (loopback only, no open ports)
```

## Standards

| Standard | What it governs |
|---|---|
| [Durable Objects](../../.standards/docs/standards/packs/cloudflare/durable-objects.md) | SQLite storage and the hibernation API |
| [Wrangler config](../../.standards/docs/standards/packs/cloudflare/wrangler-config.md) | `wrangler.toml` |
| [Secrets](../../.standards/docs/standards/packs/cloudflare/secrets.md) | The two tokens are Worker secrets, never in the repository |
| [Dependencies](../../.standards/docs/standards/core/dependencies.md) | Exact versions, nothing younger than seven days |

## Set it up

You need Node 22 and pnpm 10, and a free Cloudflare account. Nothing here needs a paid plan.

1. From the repository root, run:

   ```sh
   pnpm gateway:setup
   ```

   It installs this folder's tools, signs you in to Cloudflare (a browser window opens the first time), deploys the
   Worker, makes the two tokens and sets them as Worker secrets over standard input, so they never sit in a command
   line or your shell history, and checks `/healthz`. It ends by printing three values:

   ```
     Gateway address  wss://hestia-gateway.<you>.workers.dev
     Daemon token     4f1c...
     Client token     9a7e...
   ```

   Keep both tokens in your password manager; they are not shown again. Run it again to deploy a new version: it keeps
   the tokens. `pnpm gateway:setup --rotate` makes new ones.

   To pick the Cloudflare account without a browser sign in, keep it in a `.envrc` at the repository root (git ignores
   it) and let [direnv](https://direnv.net) load it. The token needs Workers Scripts: Edit on that account:

   ```sh
   export CLOUDFLARE_ACCOUNT_ID=<your account id>
   export CLOUDFLARE_API_TOKEN=<an API token>
   ```

2. In the Hestia app on the daemon's machine, open Settings, Remote access, paste the three values and press Connect.
   The daemon dials the gateway once with the daemon token before it keeps anything, seals both tokens in its
   `secrets.json`, and stays connected from then on, across restarts. Turn off forgets them.

3. Optional: drive Hestia from another PC. In the same section, Drive Hestia from another computer makes a one-time code with your reveal code. On the other PC, the
   app's Connect through a gateway form (under "controllerd is not answering") takes the gateway address, the client
   token and that code.

4. Reporters. With the client token set, the Install monitoring button on a machine's terminal sends the machine
   through the gateway. By hand, with the reporter's key in `HESTIA_REPORTER_KEY` and the client token in
   `HESTIA_GATEWAY_CLIENT_TOKEN`:

   ```sh
   hestia-reporter install --daemon wss://hestia-gateway.<you>.workers.dev --id <id>
   ```

### By hand, or from config.toml

The script runs these steps; you can run them yourself in this folder. It has its own `pnpm-workspace.yaml`, so pnpm
treats it as its own project, with the same seven day and exact version rules:

```sh
pnpm install
pnpm exec wrangler login
pnpm exec wrangler deploy
openssl rand -hex 32 | tee daemon-token.txt | pnpm exec wrangler secret put DAEMON_TOKEN
openssl rand -hex 32 | tee client-token.txt | pnpm exec wrangler secret put CLIENT_TOKEN
```

Move both files into your password manager, then delete them. Until both secrets are set, every path except `/healthz`
answers 503; the Worker's log (`pnpm exec wrangler tail`) names the secret still missing.

For a daemon you run from files, such as a server set up by Terraform, put the gateway in its `config.toml` and the
tokens in the environment variables it names. A `[gateway]` table wins over Settings, which then shows it read only:

```toml
[gateway]
url = "wss://hestia-gateway.<you>.workers.dev"
token_env = "HESTIA_GATEWAY_TOKEN"                # holds DAEMON_TOKEN
client_token_env = "HESTIA_GATEWAY_CLIENT_TOKEN"  # holds CLIENT_TOKEN, given to apps and reporters
```

[docs/gateway.md](../../docs/gateway.md) covers using it: pairing, unpairing, reporters, and what to check when it does
not connect.

To build the bundle without deploying, `pnpm run build` runs `wrangler deploy --dry-run --outdir dist`. To try it on
your machine, put `DAEMON_TOKEN=...` and `CLIENT_TOKEN=...` in `.dev.vars` (ignored by git) and run
`pnpm exec wrangler dev`.

## The secrets

| Secret | Who sends it | What it allows |
|---|---|---|
| `DAEMON_TOKEN` | `controllerd`, on `/v1/daemon` | Registering as the daemon. A new daemon replaces the old one |
| `CLIENT_TOKEN` | Apps on `/v1/app`, reporters on `/v1/reporter` | Opening a socket. Nothing more: the daemon still checks each app's key and each reporter's key |

Both go in `Authorization: Bearer <token>` on the WebSocket upgrade. The Worker checks them in constant time before the
Durable Object is touched. A wrong or missing token gets 401, with the same body either way.

## Security

The gateway only relays. Traffic between an app and the daemon is end to end encrypted with Noise XX, and the app pins
the daemon's key at pairing. Neither Cloudflare nor whoever owns the gateway can read the API calls, the terminals or
the codes that pass through.

`DAEMON_TOKEN` only lets a daemon register. `CLIENT_TOKEN` only lets apps and reporters connect. The daemon still checks
every app's key and every reporter's key; the gateway never does.

Reporter readings and reporter keys are different: they cross the gateway inside TLS, but they are not end to end
encrypted. Cloudflare's edge, and the gateway's code, see them in the clear. While the daemon is offline, the gateway
keeps each reporter's latest reading, with its key, in the Durable Object's storage until the daemon comes back.

## Protocol

Paths, on the Worker:

| Request | Answer |
|---|---|
| `GET /healthz` | 200 `ok`. Never touches the Durable Object |
| `GET /v1/daemon`, WebSocket upgrade, `DAEMON_TOKEN` | The daemon's socket |
| `GET /v1/app`, WebSocket upgrade, `CLIENT_TOKEN` | An app's socket |
| `GET /v1/reporter`, WebSocket upgrade, `CLIENT_TOKEN` | A reporter's socket |
| `GET /v1/enroll`, WebSocket upgrade, no token | A machine enrolling with a one-time code from Add a machine: one message, one answer, closed. Ten tries a minute from one address, and 20 machines at once |
| `GET /install.sh`, `GET /install.ps1`, optional `?v=<version>` | The repository's install scripts, bundled at deploy, with this gateway's address (and the release) in front. No secret |
| Any path but `/healthz`, a secret not set | 503; the Worker's log names the secret to set |
| Wrong or missing token | 401 |
| One of the three paths, not an upgrade | 426 |
| Anything else | 404 |

Every socket meets in one Durable Object, `Hub`, named `hub`. Each app gets a channel: a random nonzero 32-bit number.

| From | Message | What the gateway does |
|---|---|---|
| App | Binary `P`, opaque | Sends the daemon binary `ch` (4 bytes, big-endian) then `P`. No daemon: sends the app `{"t":"offline"}` and drops `P` |
| Daemon | Binary `ch` then `P` | Sends `P` to the app on `ch`. No such app: sends the daemon `{"t":"close","ch":n}`. Under 4 bytes: ignored |
| Daemon | `{"t":"kick","ch":n}` | Closes that app with 1008, "refused by the daemon" |
| Reporter | `{"id","key","output","every"?}` | Sends the daemon `{"t":"report",...}`. No daemon: keeps it as that reporter's latest |
| Enrolling machine | `{"code","name","os"}`, each at most 64 characters | Sends the daemon `{"t":"enroll","ch":n,...}` on a channel of its own. No daemon or not valid: sends `{"t":"offline"}` and closes. Only the first message counts |
| Daemon | `{"t":"enrolled","ch":n,...}` or `{"t":"refuse","ch":n,"why"}` | Sends it to that enrolling machine, then closes it |
| Gateway | `{"t":"open","ch":n}` to the daemon | When an app connects while the daemon is there, and for every app when the daemon connects |
| Gateway | `{"t":"close","ch":n}` to the daemon | When an app's socket closes or fails |
| Gateway | `{"t":"online"}` / `{"t":"offline"}` to apps | To every app when the daemon connects or leaves, and to each new app right away |

When a daemon connects it gets `open` for every app, then every kept report, and the kept reports are deleted. A second
daemon replaces the first, which is closed with 4000, "replaced". Text from apps, binary from reporters and unknown text
from the daemon are ignored. Binary from apps and the daemon over 70,000 bytes (a Noise frame of 65,535 plus 4), and any
other message over 1 MiB, is dropped. Invalid reporter JSON is dropped.

Keep a socket alive with WebSocket ping frames. Cloudflare answers them without waking the Durable Object, so they cost
nothing and need nothing here.

## Why it is cheap

It is event driven, and it does nothing between messages.

- Sockets use the hibernation API. An idle socket costs no duration, however long it stays open.
- Outgoing messages are free. Incoming messages bill at 20 to 1: twenty messages count as one request.
- Protocol pings are free. They never reach the code.
- No storage write per message. The only write is a reporter's latest reading while the daemon is offline.
- No alarms, so nothing wakes the object on a timer.
- Bad tokens and wrong paths are refused by the Worker, so they never cost a Durable Object request.

The free plan allows, each day, 100,000 Durable Object requests, 100,000 Worker requests, 100,000 rows written and
13,000 GB-s of duration.

A worked budget, for one day:

| Use | Durable Object requests |
|---|---|
| 50 reporters at about one report a minute: 72,000 messages | about 3,600 |
| An app open for 8 hours | about 700 |
| An hour of terminal use | about 1,000 |
| Connects, about 100 | about 100 |
| Total | about 5,500 of 100,000 |

## Contents

| Path | Purpose |
|---|---|
| [`src/`](src/README.md) | The Worker and the `Hub` Durable Object |
| [`scripts/`](scripts/README.md) | `setup.mjs`, the one-command deploy behind `pnpm gateway:setup` |
| `wrangler.toml` | The Worker's name, entry, compatibility date, the `HUB` binding and the SQLite migration |
| `package.json` | The three dev dependencies, pinned, and the `check`, `build` and `setup` scripts |
| `pnpm-lock.yaml` | The locked dependency tree |
| `pnpm-workspace.yaml` | Makes this folder its own pnpm project, with the seven day cooldown, exact versions and no install scripts |
| `tsconfig.json` | Strict TypeScript, with the Workers types |
| `.gitignore` | Ignores `dist/`, `.wrangler/` and `.dev.vars` |
