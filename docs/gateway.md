# Remote access through the Hestia Gateway

Use Hestia from another computer, and watch machines on other networks, with no port open on your own. You deploy a
small relay, the Hestia Gateway, on your own free Cloudflare account. `controllerd` dials out to it and keeps listening
on loopback only. The desktop app on another PC, and reporters on machines anywhere, reach the daemon through it.

[infra/gateway](../infra/gateway/README.md) has the deploy steps, the protocol and the cost budget. This page is about
using it.

## Set it up

1. Deploy the gateway and set its two secrets, `DAEMON_TOKEN` and `CLIENT_TOKEN`, as [its README](../infra/gateway/README.md)
   says.
2. Tell the daemon, in `config.toml`, and put the two tokens in the environment variables it names:

   ```toml
   [gateway]
   url = "wss://hestia-gateway.<you>.workers.dev"
   # token_env = "HESTIA_GATEWAY_TOKEN"                # holds DAEMON_TOKEN (the default name)
   # client_token_env = "HESTIA_GATEWAY_CLIENT_TOKEN"  # holds CLIENT_TOKEN, for reporter installs (the default name)
   ```

3. Restart the daemon. Its log says `gateway connected`, and Settings, Remote access shows Connected.

The daemon keeps its own key pair for the gateway sealed in `secrets.json` (`gateway:identity`), made on first start.

## Pair a computer

1. On the daemon's machine, open Settings, Remote access. Type your reveal code under Pair a computer and choose Make a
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

## Reporters through the gateway

With `client_token_env` set, a terminal's Install monitoring button installs the reporter to send through the gateway,
so it works for a machine on any network. By hand:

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
| Remote access says Not connected, with "the gateway refused" | `HESTIA_GATEWAY_TOKEN` must hold the gateway's `DAEMON_TOKEN`, in the daemon's environment |
| Remote access says Off | No `[gateway]` table in the `config.toml` the daemon read; restart it after adding one |
| The other computer says the gateway answers but the daemon is not connected | Start the daemon, and check its log for `gateway connected` |
| Pairing says the code was wrong or has expired | Make a new code; each works once, for 10 minutes |
| A paired computer says the daemon refused this app | It was unpaired. Forget the gateway on it and pair again |
| A reporter install says the gateway refused the reporter | `HESTIA_GATEWAY_CLIENT_TOKEN` must hold `CLIENT_TOKEN` |
