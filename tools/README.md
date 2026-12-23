# Tools

The Node scripts behind the root `pnpm` commands: launching, checking, and drawing the brand kit. The product is the Rust workspace.

## Standards

Code here follows:

| Standard | What it governs |
|---|---|
| [Local dev setup](../.standards/docs/standards/core/local-dev-setup.md) | One `pnpm dev` frees the ports and restarts what crashes; first-run errors name the fix |

## Contents

| Path | Purpose |
|---|---|
| `with-rustup.mjs` | Runs a command with rustup's proxies first on PATH, so `rust-toolchain.toml` picks the compiler; points the dev window at the dev daemon |
| `watch.mjs` | `pnpm dev:watch`: rebuilds a binary when a file under `crates/` changes and restarts it; a failed build leaves the last one running. Rust has no hot reload, so this is the next best |
| `preflight.mjs` | Checks Node, rustup and (on Linux) GPUI's system libraries before `pnpm dev` builds |
| `kill-ports.mjs` | Frees the dev ports a crashed run left held |
| `hestia-agent.test.mjs` | The sandbox script (`deploy/agent/hestia-agent.sh`) against a local repository: which tokens a repository's own code can see; runs in `pnpm test` |
| `next-version.mjs`, `next-version.test.mjs` | The next beta's version for `beta.yml`, from the newest stable tag and the conventional commits since it; its tests run in `pnpm test` |
| `dev-ports.mjs` | The dev ports and the dev window's `HESTIA_URL`, in one place (controllerd's `api.bind` in `config.dev.toml` and `config.demo.toml`), one above an installed daemon's |
| `brand/geometry.mjs` | The Split mark on its 32 unit grid, the colours, the app tile, the lockup (the mark as the H) and the window's wordmark |
| `brand/motion.mjs` | Loading, Refreshing and Updating as animated SVG; the window's `views/mark.rs` plays the same keyframes |
| `brand/social.mjs` | The Open Graph image and GitHub's social preview |
| `brand/build.mjs` | `pnpm brand`: writes `assets/brand` and the window's two mark halves; PNGs with Inkscape, `favicon.ico` with ImageMagick |
| `brand/outline.py`, `brand/outlines.json` | "estia" outlined from Sora SemiBold and the tagline from Geist, so no file needs the fonts. Run the script (fontTools) only when the words change |
| `brand/fonts/` | Sora (SIL OFL, licence beside it), read only by `outline.py` |
