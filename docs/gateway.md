# Remote access through the Hestia Gateway

Watch machines on other networks, and optionally drive Hestia from another computer, with no port open on your own. You deploy a
small relay, the Hestia Gateway, on your own free Cloudflare account. `controllerd` dials out to it and keeps listening
on loopback only. The desktop app on another PC, and reporters on machines anywhere, reach the daemon through it.

[infra/gateway](../infra/gateway/README.md) has the deploy steps, the protocol and the cost budget. This page is about
using it.

## Set it up

1. From the repository root, run `pnpm gateway:setup`. It signs you in to Cloudflare, deploys the gateway, sets its two
   secrets, `DAEMON_TOKEN` and `CLIENT_TOKEN`, and prints the gateway address and both tokens. Keep the tokens in your
   password manager.
2. On the daemon's machine, open Settings, Remote access, paste the three values and choose Connect. The client token
   is optional; without it, monitoring installs report to the daemon's own port instead of the gateway.
3. The daemon dials the gateway once to check the daemon token, then keeps the address and seals both tokens in
   `secrets.json` (`gateway:token`, `gateway:client-token`). Remote access shows Connected at once, with no restart, and
   the daemon reconnects by itself after a restart. Turn off stops it and forgets them; paired computers stay paired.

For a daemon run from files, a `[gateway]` table in `config.toml` with the tokens in environment variables does the
same and wins over Settings, which then shows it read only. [infra/gateway](../infra/gateway/README.md) has the table
and the steps the script runs.

The daemon keeps its own key pair for the gateway sealed in `secrets.json` (`gateway:identity`), made the first time
the gateway starts.

## Monitor a machine

This is the usual reason to set the gateway up. The Hestia app is not needed on the machine, only the small reporter,
which runs as a service from boot and reports through the gateway from any network. Two ways, both from the app on the
daemon's machine:

**Add a machine (any network, one line).** Open Connections, Add a machine, and choose Make install line. Paste the
Linux and macOS line in a terminal on the machine, or the Windows line in PowerShell run as administrator. The line
fetches the install script from your gateway, which installs the reporter; the reporter offers the line's one-time code
on the gateway's enroll path, and the daemon answers with a new reporter connection's id and key and the client token.
The machine shows up in Connections a minute later. A code works once, for 30 minutes. A wrong code
spends none that is waiting, and is only counted in the audit log. Making a code and each machine added are audited.

**Install monitoring (over SSH).** Under Connections, SSH logins, choose Add SSH login and save the machine's address,
user and password or key. Open the login's terminal and choose Install monitoring (the broadcast icon in the terminal's
bar). Hestia installs the reporter over SSH and adds the machine.

The reporter runs from boot, with nobody logged in: on Windows a scheduled task at startup as the installing user
(S4U, no password kept); on Linux a system unit when installed as root, else a user unit with lingering turned on. The
daemon starts the same way: on Windows a startup task after one admin prompt, on Linux a lingering user unit.

By hand, on a machine the daemon cannot reach by SSH and without Add a machine:

```sh
export HESTIA_REPORTER_KEY=<the connection's key>
export HESTIA_GATEWAY_CLIENT_TOKEN=<CLIENT_TOKEN>
hestia-reporter install --daemon wss://hestia-gateway.<you>.workers.dev --id <the connection's id>
```

On Windows, set `$env:HESTIA_DAEMON` to the gateway's address and `$env:HESTIA_GATEWAY_CLIENT_TOKEN` in place of
`$env:HESTIA_FINGERPRINT`, then run the same install line as [docs/windows.md](windows.md).

Through the gateway the reporter keeps one WebSocket open and sends at most once a minute, telling the daemon how often
it sends, so the machine shows as silent only after three missed reports. While the daemon is away, the gateway keeps
each machine's latest report and hands it over when the daemon reconnects.

## Drive Hestia from another computer (optional)

Only to sit at a different computer and use this Hestia from there. It is not needed for monitoring. That computer
needs the Hestia app:

1. On the daemon's machine, open Settings, Remote access. Type your reveal code under Drive Hestia from another computer and choose Make a
   code. The code works once, for 10 minutes, and five wrong tries spend it.
2. On the other computer, open Hestia. Under "controllerd is not answering", choose Connect through a gateway, and
   enter the gateway address, the client token and the code. Case, spaces and dashes in the code do not matter.

The window then works as it does on the daemon's machine: every page, action and terminal. It refreshes every 10
seconds rather than every 2, since each ask is a request on your Cloudflare plan.

The pairing is kept in `gateway.json` beside the window's preferences (`~/.config/hestia` on Linux, `%APPDATA%\hestia`
on Windows), readable by you only. It holds the gateway's address and client token, this computer's private key, and
the daemon's public key. It never holds the daemon's API token: the daemon adds its own to what arrives from a paired
computer.

To stop, choose Forget this gateway in Settings, Remote access on that computer. To cut a computer off from the
daemon's side, choose Unpair beside it in the list of paired computers; its sessions close at once, and it stops
trying until it is paired again.

## Open terminals on a monitored machine (optional)

A machine with the monitoring install can let Hestia open terminals on it through the gateway, with no port open on the
machine or your router. It is off until you turn it on at the machine itself.

1. In Hestia, open the machine's page. Under Terminal through the gateway, type your reveal code and choose Make link
   code. The code works once, for 10 minutes, and five wrong tries spend it.
2. On the machine, run the command Hestia shows, as the user the reporter runs as:
   `hestia-reporter link --code <CODE>`. Add `--port <PORT>` when its SSH server is not on port 22.
3. Within a minute the page shows Linked, online. Choose Set up terminal login and save an SSH login as usual: make a
   key and add its public line to the machine's `~/.ssh/authorized_keys`, then Test and Trust.

To turn it off, run `hestia-reporter unlink` on the machine, or choose Unlink on its page. Removing the machine's
connection unlinks it too.

What the link can and cannot do:

- Only this daemon can use it. Linking pins the daemon's Noise key on the machine and the machine's key on the daemon;
  a daemon with another key is refused before anything is carried, and the gateway only relays sealed bytes.
- It reaches one place: the machine's own SSH server on `127.0.0.1`. It cannot reach any other port or machine.
- SSH runs end to end inside it, with the host key pinned, so it adds a second layer rather than replacing one. The
  login still needs the daemon's SSH key. Set the SSH server to accept keys only (`PasswordAuthentication no`), so the
  link never takes a password guess.
- Only the machine can turn it on, and only the owner can make a link code. AI agents cannot make codes or reach the
  link. Making a code, linking, unlinking and every terminal's open and close are audit rows.
- The link key lives in `reporter.toml` (owner only), apart from paired computers: a link key never reaches the API,
  and a paired computer's key never opens a link.

## What is protected, and how

- Between a paired computer and the daemon, everything is end to end encrypted with Noise (`XX`, X25519,
  ChaCha20-Poly1305, SHA-256). The computer pins the daemon's key when it pairs, and the daemon accepts only keys in its
  list of paired computers. Cloudflare and the gateway see only sealed bytes.
- Pairing uses `XXpsk3` with a key made from the one-time code, so a wrong code fails the handshake and is counted.
  Making a code needs the reveal code, and making one, pairing and unpairing are each an audit row.
- `CLIENT_TOKEN` only opens a socket on the gateway. It does not reach the daemon: an app still needs a paired key, and
  a reporter still needs its connection's key.
- Reporter readings and keys cross the gateway inside TLS but are not end to end encrypted: Cloudflare's edge and the
  gateway's code can read them. See [security.md](security.md#the-hestia-gateway).

## When it does not connect

| What you see | What to check |
|---|---|
| Connect says the gateway refused that daemon token | Paste the gateway's `DAEMON_TOKEN`, not `CLIENT_TOKEN`. Lost it? `pnpm gateway:setup --rotate` makes new tokens |
| Connect says the gateway did not answer | Check the address starts with `wss://` and `https://<address>/healthz` answers `ok` |
| Remote access says Not connected, with "the gateway refused" | The tokens changed on the gateway: Turn off, then Connect with the new ones. From `config.toml`, `HESTIA_GATEWAY_TOKEN` must hold `DAEMON_TOKEN` |
| The other computer says the gateway answers but the daemon is not connected | Start the daemon, and check its log for `gateway connected` |
| Pairing says the code was wrong or has expired | Make a new code; each works once, for 10 minutes |
| A paired computer says the daemon refused this app | It was unpaired. Forget the gateway on it and pair again |
| A reporter install says the gateway refused the reporter | `HESTIA_GATEWAY_CLIENT_TOKEN` must hold `CLIENT_TOKEN` |
