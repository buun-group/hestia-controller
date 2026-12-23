# Gateway source

The Worker and the `Hub` Durable Object. The protocol they speak is in [the gateway README](../README.md#protocol).

## Standards

| Standard | What it governs |
|---|---|
| [Durable Objects](../../../.standards/docs/standards/packs/cloudflare/durable-objects.md) | SQLite storage, the hibernation API, the Worker as the entry point |
| [Secrets](../../../.standards/docs/standards/packs/cloudflare/secrets.md) | `DAEMON_TOKEN` and `CLIENT_TOKEN` live only as Worker secrets |
| [Constants](../../../.standards/docs/standards/core/constants.md) | Paths, codes, limits and SQL are named at the top of their module |
| [Imports](../../../.standards/docs/standards/core/imports.md) | Type-only imports, no work on import |

## Local rules

| Standard and rule | What this folder does instead | Why |
|---|---|---|
| Imports: an `index.ts` only re-exports | `index.ts` is the Worker's entry and holds its `fetch` | Wrangler's `main` points at it and the runtime needs its default export; it is not a barrel |
| Durable Objects: init in `blockConcurrencyWhile()` in the constructor | The `latest` table is made lazily, just before it is written or read | The constructor runs on every wake from hibernation; the table is needed only while the daemon is away, so most wakes skip the SQL |
| Durable Objects: one instance per entity, never one global instance | One `Hub` per gateway, named `hub` | A gateway serves one daemon; every socket must meet in the same place |

## Contents

| Path | Purpose |
|---|---|
| `index.ts` | The Worker: `/healthz`, the 503 until both secrets are set, path and upgrade checks, the token check (or ten tries a minute from one address on the enroll path, which has none), then hands the socket to the `Hub` |
| `hub.ts` | The `Hub` Durable Object: accepts sockets with hibernation, relays frames by channel, passes and keeps reporter readings; at most 20 machines enrolling at once |
| `protocol.ts` | Roles, paths, attachments, size limits, close codes and the text messages, with their parsers |
| `sockets.ts` | Reads a socket's attachment, measures text in UTF-8 and sends without throwing |
| `auth.ts` | Reads the bearer token and compares it in constant time |
| `env.ts` | The `Env` type: the `HUB` binding, the enroll limit and the two secrets |
| `install.ts` | Serves `/install.sh` and `/install.ps1`: the repository's install scripts, bundled at deploy, with the gateway's own address and the release from `?v=` written in front; no secret in them |
| `text.d.ts` | Lets the scripts import as text, which the `Text` rule in `wrangler.toml` bundles |
