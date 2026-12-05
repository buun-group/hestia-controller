# Scripts

Scripts for the owner, run from `infra/gateway` with Node 22. The parent [README](../README.md) applies.

## Contents

| Path | Purpose |
|---|---|
| `setup.mjs` | `pnpm run setup` (or `pnpm gateway:setup` from the repository root): signs in to Cloudflare if needed, deploys the Worker, makes both tokens and sets them as secrets over standard input, checks `/healthz`, and prints the address and tokens to paste in Settings, Remote access. Run again it keeps the tokens; `--rotate` makes new ones |
