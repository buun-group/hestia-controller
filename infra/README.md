# infra

Code that provisions or runs things outside the daemon and the app: Cloudflare, and later Packer and Terraform. Each
folder is its own small project with its own README; none of it is part of the root `pnpm check`.

## Standards

| Standard | What it governs |
|---|---|
| [Folder README](../.standards/docs/standards/core/folder-readme.md) | Every folder here carries a README with a contents table |
| [Dependencies](../.standards/docs/standards/core/dependencies.md) | Exact versions, nothing younger than seven days |
| [Cloudflare pack](../.standards/docs/standards/packs/cloudflare/index.md) | Workers, Durable Objects, wrangler config and secrets |

## Contents

| Path | Purpose |
|---|---|
| [`gateway/`](gateway/README.md) | The Hestia Gateway: a Cloudflare Worker and one Durable Object, on a free account, that let remote apps and reporters reach a daemon that never listens publicly |
