# CLAUDE.md

Hestia: an open-source home lab controller. A headless daemon (`controllerd`, Rust, tokio, axum, SQLite) manages the hardware; a thin desktop client (Rust, GPUI) shows it. [README](README.md) has the quick start; [the brief](homelab-controller-brief.md) has the goals and phases.

This project follows the [Buun Group coding standards](./.standards/docs/index.md), installed at `.standards` through the Buun gateway.

- **Always-on rules:** [`./.standards/docs/standards/core/`](./.standards/docs/standards/core/index.md), naming, code organisation, imports, constants, docs, copy, forms.
- **Stack packs enabled in `.standards.json`:** Read the matching index when touching that stack.
- **Folder READMEs override globals.** Each folder's `README.md` is the source of truth for local conventions.

A hook dispatcher surfaces the relevant standards doc and the nearest folder README when you read or edit code. Read them before changing code. The standards have no Rust pack yet; the Rust rules below stand in until one exists.

## Layout and boundaries

- `crates/core` is pure: no I/O, no clock, no runtime. It holds the `Provider` trait and the generic model.
- Adding hardware never needs a UI change. An adapter maps its device onto `Resource`, `Metric` and `ActionSpec`; the client draws those generically.
- An adapter is its own crate, `crates/provider-<name>`, registered in `crates/daemon/src/registry.rs` and nowhere else in the daemon. It talks to its device only through `hestia_net::Client`, which pins the device's certificate.
- `crates/proto` is the API contract. Change the daemon and the client together, and never rename a field a shipped client reads.
- Credentials live only on the daemon: from environment variables `config.toml` names, or added in the app and kept in the daemon's owner-only `secrets.json`, sealed with ChaCha20-Poly1305 under a key kept outside the storage folder (`seal.rs`). The client sends a key once, on test and add, then empties the field; it never stores one. The one API answer that carries a secret is `POST /v1/reveal/secret`, for the owner's reveal code: the daemon keeps only the code's HMAC, locks after five wrong tries, and audits every reveal; agents can never reach it. Never in the repository, never in `hestia.db`.
- Every action goes through `run::run` in the daemon, which writes the audit row: from the client (`POST /v1/actions/execute`), an agent (`/mcp`) or an approval. A destructive action needs `confirmed: true`, which the client sends only after its confirmation dialog.
- Manifests (`docs/manifests.md`) set up connections, deploys and actions in bulk through `POST /v1/import` or MCP. They are planned before they apply, never hold a key (only `secret_env`), and every step goes through `run.rs` or `connections.rs`.
- AI agents connect over MCP at `/mcp` with their own `hst_` token (only its hash is stored). An agent never runs a destructive action itself: it files an approval the owner answers in the app. See [docs/agents.md](docs/agents.md).
- `crates/client-gpui/src/api.rs` (with its `api/` modules) is the only code that calls the daemon. Calls run on GPUI's background executor, never the window's thread.
- SSH logins work like device keys: the daemon keeps the secret (`shell:<id>` in `secrets.json`), pins the host key, and audits each terminal's open and close. The window only draws the terminal (alacritty's grid) over the `hestia-terminal` stream; it never holds the key.
- Provisioning code (Packer, Terraform) goes under `infra/`; deployment of the daemon under `deploy/`.

## Rust rules

- Workspace lints in the root `Cargo.toml`: clippy `all` denied, `pedantic` warned, `unwrap_used`, `panic`, `todo`, `dbg_macro` and `print_stdout` denied, `unsafe_code` forbidden. Warnings fail `pnpm check`.
- Errors are `thiserror` enums whose messages say what to fix. No `Box<dyn Error>` in a library.
- Newtypes for ids (`ResourceId`, `ActionId`), constants named at the top of the module, never a bare literal in logic.
- Every public item has a doc comment. Tests sit beside the code (`mod tests`) and return `Result` or assert; never `unwrap`.
- Module files are one word (`poller.rs`), so Rust's names and the kebab-case file rule agree.

## Dependencies

- Exact versions only, in Rust (`=x.y.z` in `[workspace.dependencies]`) and npm (`saveExact`).
- Nothing younger than seven days: pnpm enforces `minimumReleaseAge`; for crates, check the publish date by hand.
- Fewer is better. Ask before adding one.

## UI rules

- The look is Buun Group's: tokens from `@buun-group/ui` (as buun-mail's `tokens.css`) in `crates/client-gpui/src/theme.rs`, same names. Only that file writes a colour. Geist and Geist Mono.
- Every word the client writes comes from `crates/client-gpui/src/copy.rs`.
- Every glyph is Phosphor Light, named through `assets::Icon`. Product logos are Simple Icons, named through `art::Logo`, coloured only by `Theme::logo`.
- Buun orange is an accent, never the primary action. The primary button is the dark plate.

## Commands

`pnpm dev` runs the daemon and the window with only the devices you connect; `pnpm demo` runs them against the simulated lab. Never add mock providers to `config.dev.toml`. `pnpm check` before you finish.

## Writing, commits

- No em dash anywhere. Plain words, short sentences.
- Conventional Commits. Commit only when the owner asks. No AI tool is credited: no `Co-Authored-By` line naming one, no `Claude-Session` line, no "Generated with" line.
- Never deploy, publish or set a secret unless the owner asks.
