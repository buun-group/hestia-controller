# Security

How Hestia keeps credentials, who may call the daemon, and what is recorded.

| Rule | How |
|---|---|
| Device secrets live only on the daemon | Added in the app, a key goes to the daemon once and is kept in `storage.dir/secrets.json`, sealed and owner-only. From `config.toml`, a table names an environment variable. Never in the config file, `hestia.db`, the repository or the client. The one answer that carries a secret is a reveal, below |
| `secrets.json` is sealed | ChaCha20-Poly1305 under a 256-bit secrets key, with a fresh nonce on every write. The key lives outside the storage folder, so a copy of that folder alone opens nothing. The storage folder is owner-only (0700) |
| A secret is shown only for the reveal code | The owner sets a code in Settings; the daemon keeps only its salted HMAC. Five wrong codes lock reveals for 15 minutes. Every reveal and every refusal is audited. MCP has no way to it. The same code approves what an agent asks for, and sends a saved credential to a new address |
| Manifests never hold a key | A connection in a manifest names the environment variable holding its key; a `secret` field is refused, and so is a Kubernetes Secret |
| A cloud API is checked against the public roots | GitHub's certificate rotates, so it is not pinned: the daemon checks it against the Mozilla roots and the host name, as a browser does |
| The update check sends nothing about the lab | Twice a day the daemon asks GitHub for Hestia's latest release, with a generic user agent and no token. `[updates] check = false` turns it off |
| Every device certificate is pinned | Its SHA-256 is trusted when the device is added, after the owner compares it; the TLS handshake then refuses any other certificate. Plain HTTP is refused except to this machine |
| Every API call but health carries a token | `Authorization: Bearer <token>`, compared in constant time |
| The window sends the token only to your daemon | Before each call it sends `/v1/health` a fresh challenge, and only a program that holds the token can sign it (HMAC-SHA256). Another program on the port is sent nothing. A daemon too old to answer is refused too: update it |
| The window never runs what a daemon names | It fetches this computer's installer from the release itself, checks it against `SHA256SUMS`, and takes only a version newer than its own. A page the daemon links to opens only when it is on GitHub |
| The API listens on loopback only, until TLS lands | `controllerd` refuses an `api.bind` other machines can reach |
| Every action is audited | One row per action in `hestia.db`: who, what, when, and the result. So is every change of access: agents, connections, logins, credentials, the settings of compute agents, and each approval denied |
| Destructive actions need a confirmation | The client asks; the daemon refuses with 428 unless the request says `confirmed: true` |
| An AI agent never runs a destructive action alone | It becomes an approval the owner answers in the app with the reveal code; see [agents.md](agents.md) and [its limits](#an-agent-on-the-same-account) |
| Each agent has its own token | Only its SHA-256 is stored; it works on `/mcp` alone and is revoked in the app |
| Each integration uses its own least-privilege account | Listed per adapter below as adapters land |
| SSH logins live only on the daemon | A key file's text or a password goes to the daemon on test and save, then leaves the form; a key the daemon makes never leaves it, only its public line. Kept in `secrets.json` as `shell:<id>` |
| Saved credentials live only on the daemon | A credential's key goes to the daemon once, when saved, and is kept in `secrets.json` as `credential:<id>`. A test or add that picks one sends only its id; the daemon fills in the key, so it never comes back to the window. The first use at an address, or through another login, takes the reveal code, and that address is then remembered. A connection added with one keeps its own copy, so forgetting the credential leaves the connection working |
| Every SSH host key is pinned | Its SHA-256 is trusted when the login is saved, after the owner compares it; the daemon refuses any other key, with both fingerprints |
| Every terminal session is audited | One row when it opens and one when it closes, with how long it ran and why it ended. Keystrokes are never recorded |

## The API token

`controllerd` reads the token from the environment variable named by `api.token_env` (default `HESTIA_API_TOKEN`). When that variable is unset, it generates 32 random bytes into `storage.dir/api-token`, readable by its owner only, and reuses that file from then on. A client on the same machine finds the file by itself; anywhere else, give the client the same value in `HESTIA_API_TOKEN`.

To change the token, set a new value in the environment, or delete the file and restart the daemon. Clients that were refused look for the token again on their next poll.

The token is never logged. The startup log says only where it came from.

## Reaching the daemon from another machine

Until TLS is wired in, the daemon listens on loopback only. To use the desktop client on a laptop while the daemon runs on the NAS or a server, tunnel the port over SSH:

```sh
ssh -N -L 7420:127.0.0.1:7420 you@controller-host
HESTIA_URL=http://127.0.0.1:7420 HESTIA_API_TOKEN=<token> pnpm dev:client
```

TLS between the client and the daemon is planned; when it lands, `api.bind` may name a Mgmt VLAN address with a certificate configured. To reach it from anywhere with no port open, use the Hestia Gateway, below.

## The Hestia Gateway

Settings, Remote access (or `[gateway]` in `config.toml`) makes the daemon dial out to a relay the owner deploys on their own Cloudflare account ([docs/gateway.md](gateway.md), [infra/gateway](../infra/gateway/README.md)). The daemon still listens on loopback only.

- **Two tokens, each narrow.** `DAEMON_TOKEN` (pasted in Settings and sealed in `secrets.json` as `gateway:token`, or in the daemon's environment, named by `token_env`) only registers the daemon. The daemon checks it against the gateway before keeping it, never answers it back, and audits setting the gateway up and turning it off. `CLIENT_TOKEN` only opens a socket for an app or a reporter. The Worker compares both in constant time before the Durable Object is touched. Neither reaches the API.
- **End to end between app and daemon.** Every app session is Noise `XX` (X25519, ChaCha20-Poly1305, SHA-256). The daemon's key pair is sealed in `secrets.json` as `gateway:identity`. The app pins the daemon's public key at pairing; the daemon accepts only keys in its `gateway_device` table, checked on every session. Cloudflare and the gateway relay sealed bytes they cannot read.
- **Pairing.** A one-time code needs the reveal code (`POST /v1/gateway/pair`), works once, for ten minutes, and is spent after five failed handshakes. The pairing handshake is `XXpsk3` with a key derived from the code, so a wrong code fails without saying more. Making a code, pairing and unpairing each write an audit row; unpairing closes that computer's sessions at once.
- **No API token on the other computer.** Streams from a paired computer are served by the same router as the loopback API, and the daemon puts its own token on them. The paired computer keeps only its own key pair, the daemon's public key, the gateway's address and `CLIENT_TOKEN`, in an owner-only `gateway.json` beside its preferences. A paired computer is the owner: it can do anything the window on the daemon's machine can, including actions behind the confirmation dialog and terminals behind the lock.
- **Add a machine.** `/v1/enroll` takes no token: a machine offers a one-time code (30 minutes, once, 60 random bits), which only the daemon checks. A wrong code spends none that is waiting, one address gets ten tries a minute, and nothing the caller sends is written to the audit log: refused tries are counted there, at most one row a minute. The answer carries the new reporter connection's id and key and `CLIENT_TOKEN`, inside TLS but not end to end, like reporter readings. The gateway serves `/install.sh` and `/install.ps1`, which hold no secret: the repository's scripts with the gateway's address in front, and they check every download against the release's `SHA256SUMS`. Making a code and each enrolment are audited.
- **Reporters are not end to end.** A reporter's readings and key cross the gateway inside TLS, and Cloudflare's edge and the gateway's code can read them. While the daemon is away, the gateway keeps each reporter's latest reading, with its key, in the Durable Object's storage. The daemon checks the key exactly as the reporter port does. A reporter key reaches readings only, never an action or a secret.

## The reporter port

`[reporters] bind` opens a second listener, the only one allowed beyond loopback, for `hestia-reporter` on other machines. It is HTTPS only: the daemon makes a self-signed certificate once and keeps it and its key sealed in `secrets.json`, so the fingerprint never changes and every reporter pins it. It answers one route, `POST /v1/report/{id}`, which takes readings for a reporter connection when they carry that connection's key; an unknown id and a wrong key get the same 401, and keys are compared by digest. A report changes nothing but that connection's readings: the port reaches no owner route, no action and no secret. A reporter key is at least 32 characters; `hestia-reporter key` makes 256 random bits. Each handshake runs on its own task with a ten second limit, and a report is at most 1 MiB.

## Device keys and certificates

Adding a device in the app (Connections, then the device's kind):

1. You type its address, account and key. The app sends them to the daemon to **test**: the daemon opens a TLS (or SSH) handshake, reads the certificate's (or host key's) SHA-256 and hangs up. The key is not sent to the device, and nothing is kept.
2. You compare the fingerprint with the one the device shows (Proxmox: the node, System, Certificates) and press **Trust and add**. The daemon connects again, accepting only that certificate, and only then keeps the connection: its key in `secrets.json`, the rest in `hestia.db`.
3. The app empties the key field. No answer ever carries the key back.

When a device's certificate is renewed, its polls fail with "the device's certificate changed", naming both fingerprints. **Trust new certificate** on its row re-pins it after the daemon checks the device answers with the new one. A connection from `config.toml` is re-pinned by editing its `fingerprint`.

`secrets.json` is written to a temporary file readable by its owner only, then moved into place, so a crash never leaves half of it.

## The secrets key

`secrets.json` is sealed with ChaCha20-Poly1305. The 32-byte key comes from:

1. The environment variable named by `storage.secrets_key_env` (default `HESTIA_SECRETS_KEY`), as 64 hex characters. Make one with `openssl rand -hex 32`.
2. Otherwise the file at `storage.secrets_key_file`, by default `~/.config/hestia/secrets.key` (`%APPDATA%\hestia\secrets.key` on Windows). The daemon makes it on first start, readable by its owner only.

The daemon refuses a key file inside `storage.dir`: the key and what it seals must not travel together. A plain `secrets.json` from an older release is sealed on the first start, and the log says so.

**Back up the key, apart from `storage.dir`.** Without it, `secrets.json` cannot be opened: the daemon refuses to start and says so, and the only way on is to delete `secrets.json` and add every device and login again. Keep the key in a password manager, and back up `hestia.db` and `secrets.json` together.

The seal protects a copied or backed-up storage folder. It does not protect against someone who can run code as the daemon's user, who can read the key as the daemon does.

## An agent on the same account

An agent such as Claude Code usually runs as you, on the machine the daemon runs on. Its own token reaches `/mcp` only, but any program you run can read your files, the owner's API token included. What holds and what does not:

- **Approving takes the reveal code**, which is in no file. An agent that reads the API token still cannot answer its own request, or send a saved credential somewhere new. Set the code before you connect an agent: until one is set, nothing can be approved, and whoever holds the API token could set the first one.
- **With the lock on** (Settings, Security), a confirmed action or manifest sent straight to the API takes the code too. With it off, a program holding the API token can run a destructive action by calling the API as the window does. Turn it on when agents work on this machine.
- **Not closed:** a program running as you can read the secrets key and `secrets.json`, change the daemon's files, or restart it. With the API token alone it can also change settings that ask for no code, such as the list of repositories or a device's trusted certificate; each is audited. No setting stops that. To keep an agent from it, run the daemon as another user or on another machine, and pair this computer through the gateway.

## The reveal code

The eye on a connection or SSH login row shows its kept secret, once the owner types the reveal code:

- The code is set in Settings, at least 6 characters. Changing it needs the current one.
- The daemon keeps a random salt and an HMAC-SHA256 of salt and code, keyed with the secrets key, inside the sealed `secrets.json`. The code itself is never stored or logged.
- Five wrong codes in a row lock reveals and code changes for 15 minutes. The lock is held in memory, so it ends when the daemon restarts; reaching the daemon at all needs the API token.
- Each try is counted before it is compared, so many at once still get five.
- Every reveal, every refusal and every code change is a row in the audit log, with the actor.
- The routes (`/v1/reveal`, `/v1/reveal/secret`) take the owner's token only. MCP has no reveal tool, and an agent's token is refused on `/v1`.
- The window shows the secret for 30 seconds, then drops it. **Copy** puts it on the clipboard.
- A connection from `config.toml` has nothing to reveal: its key stays in its environment variable.

A forgotten code: stop the daemon, run `controllerd --config <file> --forget-reveal-code`, start it again and set a new code in Settings. That needs the secrets key and a shell as the daemon's user, which is the point.

## SSH logins and terminals

Saving a login (Connections, SSH logins, or Set up SSH on a machine's page):

1. Choose how it logs in. **New key** asks the daemon for an Ed25519 pair: the app shows the public line to add to `~/.ssh/authorized_keys` on the machine; the private half stays on the daemon. **Key file** reads an unencrypted OpenSSH key from this computer once and sends it. **Password** sends the user's password.
2. **Test login**: the daemon connects, answers the machine's host key fingerprint and hangs up without logging in. Your password is not sent, and nothing is kept.
3. Compare it with the machine's own (`ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub`) and press **Trust and save**. The daemon logs in again, accepting only that key, then keeps the secret in `secrets.json` and the rest in `hestia.db`.

**Open terminal** asks the daemon to log in and open a shell; the window and the daemon then trade keys and screen output over one HTTP connection upgraded to the `hestia-terminal` protocol. The window draws the screen itself (alacritty's terminal grid) and never holds the secret. Today that stream needs the daemon on plain HTTP: this machine, or the SSH tunnel above.

Forget removes the login and its secret. A login that fails with "the machine's host key changed" means the machine was rebuilt or something sits in between: check before saving the login again.

## The audit log

Every action, whether from the client, an agent or an approval, writes one row. The row is written before the action starts, saying it started, and brought up to date with the outcome: a daemon that stops halfway leaves a row that says so, and an action whose row cannot be written does not run. A row holds the time, the actor the client names in `x-hestia-actor`, the resource, the action, the outcome and its message. `GET /v1/audit` reads the newest rows; the desktop client shows them as Recent activity.

## Least-privilege accounts

| Integration | Account it needs |
|---|---|
| UniFi | A local API key with read access for phase 2; device control is added with actions |
| Synology DSM | A dedicated user in the administrators group only where DSM requires it; read-only otherwise |
| Kubernetes, k3s | A service account token. Its ClusterRole lists nodes, pods and workloads, patches workloads and nodes, deletes pods, and applies the kinds you deploy. `view` plus nodes for watching only |
| GitHub runners | A fine-grained token: Self-hosted runners read and write on the organisation, or Administration read and write on one repository |
| UniFi | An API key made by a dedicated admin limited to the Network app; the key acts with that admin's rights |
| Proxmox VE | An API token on a dedicated user (`hestia@pve!controller`) with privilege separation: `PVEAuditor` on `/` to read, `PVEVMUser` on the VMs Hestia may power on and off |
| vSphere | A vCenter role limited to the inventory folder Hestia manages |

Exact permissions are written up with each adapter as it lands.

## See also

| Document | What it covers |
|---|---|
| [README](../README.md) | Quick start and the build phases |
| [config.example.toml](../config.example.toml) | Where each setting and secret is named |
