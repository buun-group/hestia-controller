<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/lockup-dark.svg">
  <img alt="Hestia" src="assets/brand/lockup.svg" height="64">
</picture>

<p><b>One control plane for your home lab.</b><br>Network, storage, hypervisors, Kubernetes, CI runners and SSH, from one native desktop app.</p>

<p>
  <a href="https://github.com/buun-group/hestia-controller/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/buun-group/hestia-controller?style=flat-square&color=f18707&label=release"></a>
  <a href="https://github.com/buun-group/hestia-controller/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/buun-group/hestia-controller/ci.yml?branch=main&style=flat-square&label=ci"></a>
  <a href="LICENSE"><img alt="Apache 2.0 licence" src="https://img.shields.io/badge/licence-Apache%202.0-16141c?style=flat-square"></a>
  <img alt="Linux, macOS and Windows" src="https://img.shields.io/badge/platforms-Linux%20%7C%20macOS%20%7C%20Windows-16141c?style=flat-square">
  <img alt="Rust 1.99" src="https://img.shields.io/badge/Rust-1.99-b45309?style=flat-square&logo=rust&logoColor=white">
  <img alt="GPUI" src="https://img.shields.io/badge/UI-GPUI-16141c?style=flat-square">
</p>

<p>
  <a href="#install"><b>Install</b></a>
  &nbsp;&nbsp;&nbsp;
  <a href="#features"><b>Features</b></a>
  &nbsp;&nbsp;&nbsp;
  <a href="#how-it-works"><b>How it works</b></a>
  &nbsp;&nbsp;&nbsp;
  <a href="#ai-agents"><b>AI agents</b></a>
  &nbsp;&nbsp;&nbsp;
  <a href="#build-from-source"><b>Build from source</b></a>
</p>

</div>

Hestia runs the gear in your lab from one window: UniFi networks, Proxmox hosts and their VMs, k3s clusters, GitHub
runners, and a terminal on any machine in one click. A small daemon, `controllerd`, sits on a machine you own and does
the talking: it polls every device over a pinned connection, keeps the keys, and writes every action to an audit log.
The desktop window, written in Rust with GPUI, draws what the daemon knows and asks it to act.

Claude, or any MCP client, can work the lab through the same daemon. It reads everything and runs the safe actions;
anything destructive waits for you to approve it in the app.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/assets/readme/app-dark.png">
  <img alt="Hestia's overview: a UniFi gateway, a Synology NAS and a Proxmox host, each healthy, with CPU and memory readings, and the lab's resources in the sidebar" src=".github/assets/readme/app-light.png" width="100%">
</picture>

## Install

Download the installer for your system from the [latest release](https://github.com/buun-group/hestia-controller/releases/latest).

| System | File | Notes |
|---|---|---|
| Debian, Ubuntu, Mint, Pop!_OS | `hestia_<version>_amd64.deb` (or `_arm64`) | `sudo apt install ./hestia_*.deb` |
| Fedora, RHEL, openSUSE | `hestia-<version>-1.x86_64.rpm` (or `.aarch64`) | `sudo dnf install ./hestia-*.rpm` |
| Any other Linux | `hestia_<version>_x86_64.AppImage` (or `_aarch64`) | `chmod +x`, then run it |
| macOS, Apple silicon | `Hestia_<version>_aarch64.dmg` | Unsigned for now: right-click Hestia, then Open |
| macOS, Intel | `Hestia_<version>_x86_64.dmg` | As above |
| Windows, x64 | `hestia_<version>_x64-setup.exe` or `hestia_<version>_x64_en-US.msi` | Unsigned for now: SmartScreen asks, choose More info, then Run anyway |
| Windows, ARM | `hestia_<version>_arm64-setup.exe` | As above |
| Anything, by hand | `hestia-<version>-<target>.tar.gz` or `.zip` | Both binaries, `config.example.toml` and [`deploy/`](deploy/README.md) |

Open Hestia. On first launch it starts the daemon it was installed with, `controllerd`, and sets it to run at every
login (a systemd user unit on Linux, a launch agent on macOS, a Run key on Windows), so polling carries on while the
window is closed. The daemon writes its config to `~/.config/hestia/config.toml` (`%APPDATA%\hestia` on Windows,
`~/Library/Application Support/hestia` on macOS). Then open **Connections** and add your first device.
`controllerd --uninstall-service` stops it running at login.

Every file is listed in `SHA256SUMS` and carries signed build provenance:

```sh
gh attestation verify hestia_<version>_amd64.deb --repo buun-group/hestia-controller
```

[packaging/README.md](packaging/README.md) has how each installer is made. The window's update button lights up when
a newer release is out.

> **Back up the secrets key.** The daemon seals its kept device keys with a key it makes at
> `~/.config/hestia/secrets.key` (or takes from `HESTIA_SECRETS_KEY`). Without it they cannot be opened.
> [docs/security.md](docs/security.md#the-secrets-key) has the details.

## Features

### Your lab

| Feature | What it does |
|---|---|
| UniFi | Gateway, networks, switches, access points, ports, clients and WAN traffic; restart a device, power-cycle a PoE port |
| Proxmox VE | Nodes, VMs, containers, templates and storage; start, shut down, reboot, force stop |
| Kubernetes and k3s | Nodes, namespaces, workloads, troubled pods, running jobs and runner pods with their CPU and memory; restart, stop, start, cordon; server-side apply |
| GitHub runners | Self-hosted runners for an organisation or repository: online, offline, busy; remove a dead one |
| Linux machines | The daemon's own machine, or one over SSH: CPU, memory, disks, temperature, NVIDIA GPUs and Docker containers, so a CI box shows its runners working |
| Windows machines | Over Windows' own OpenSSH server, nothing installed: CPU, memory, drives, NVIDIA GPUs, Docker Desktop containers and WSL distributions; Remote Desktop in one click; lend it to compute agents through WSL |
| Reporter | `hestia-reporter` on a Linux or Windows machine sends its readings to the daemon over pinned HTTPS; nothing listens on the machine and no login is kept |
| Through SSH | Reach a device only one machine can see, such as k3s inside WSL, through that machine's saved SSH login; its certificate is still pinned |
| One model | Every device maps onto resources, metrics and actions, so a new adapter never needs a UI change |
| Readings | Live CPU, memory, traffic and health, with seven days of history kept by the daemon |

### Terminals

| Feature | What it does |
|---|---|
| One click | Open a terminal on any saved machine; the daemon logs in, the window draws it |
| Real terminal | alacritty's grid: colours, mouse selection, scrollback, full screen, resize |
| Keys stay put | The daemon holds the key or password; the window never does |
| Pinned host keys | The SHA-256 is trusted once, after you compare it; any other key is refused |
| New keys | The daemon can make an Ed25519 key pair and show only the public line for `authorized_keys` |
| Audited | One row when a terminal opens and one when it closes; keystrokes are never recorded |

### Making it yours

| Feature | What it does |
|---|---|
| Icons | Give a connection or SSH login a brand logo (Proxmox, Terraform, Docker, Ubuntu and 37 more) or a glyph |
| Manifests | Set up connections, deployments and actions in bulk from YAML, planned before anything changes |
| Themes | Light, dark or the system's, in Buun Group's design; Reduce motion holds the mark still |

### Security

| Feature | What it does |
|---|---|
| Sealed secrets | Device keys and SSH secrets in `secrets.json`, sealed with ChaCha20-Poly1305 under a key kept outside the storage folder |
| Reveal code | The eye on a row shows a kept secret only after your code; five wrong tries lock it for 15 minutes; every reveal audited |
| Pinned TLS | Each device's certificate is trusted by SHA-256 when you add it; the handshake refuses any other |
| Confirmations | Destructive actions ask first, and the daemon refuses them without `confirmed: true` |
| Approvals | What an agent asks for shows what it would really do, and approving takes your reveal code |
| Audit log | Who did what, when, and the result, for every action from every caller |
| Loopback only | The API listens on this machine only until TLS lands, behind a bearer token |

## How it works

<div align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/assets/readme/how-it-works-dark.svg">
  <img alt="controllerd polls Proxmox, UniFi, k3s and GitHub runners over pinned TLS and opens SSH terminals with pinned host keys. It keeps metrics and the audit log in hestia.db and keys in the sealed secrets.json. The Hestia window calls it on /v1; AI agents call it on /mcp, where destructive requests become approvals" src=".github/assets/readme/how-it-works-light.svg" width="640">
</picture>
</div>

The daemon and the window are separate on purpose. Polling keeps running when the laptop is closed, credentials sit in
one place, and other clients (a command line, a web or phone app) can use the same API later.

| Part | Where it runs | What it does |
|---|---|---|
| `controllerd` | A machine in your lab, as a service | Polls every adapter, runs actions through one audited path, keeps SQLite and the sealed secrets, serves `/v1` and `/mcp` |
| `hestia` | Your desktop | Draws the inventory, readings, terminals and approvals; holds no secrets |
| Adapters | Inside the daemon, one crate each | Map a device onto resources, metrics and actions; talk to it only through the pinned HTTPS client |

Adding a device: you type its address and key, the daemon tests it and shows the certificate's fingerprint, you compare
it and press **Trust and add**. The key goes to the daemon once and the form empties.

## AI agents

Connect Claude Code, Claude Desktop or any MCP client from the **AI agents** page. Each agent gets its own token (only
its hash is kept), reads the whole lab, and runs safe actions. A destructive one never runs on an agent's word:

<div align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/assets/readme/approvals-dark.svg">
  <img alt="An AI agent asks controllerd to stop vm-104. The daemon files an approval instead and tells the agent it waits up to 30 minutes. The approval appears in the Hestia window. If you approve, the daemon stops the VM on Proxmox and writes the audit row; if you deny or it lapses, it writes a denied row" src=".github/assets/readme/approvals-light.svg" width="760">
</picture>
</div>

Agents cannot reach the reveal code or any secret. [docs/agents.md](docs/agents.md) has the setup lines, the tools and
the approval rules.

### Compute agents

Lend your other machines to Claude: your Claude calls `spawn_agent` and Hestia starts a Claude sub-agent in a Docker
container on the idlest machine with room. It clones the repository, works on its own branch, pushes it and reports,
so builds and tests run on that hardware instead of this computer. Set it up in Settings, Compute agents; see
[docs/compute-agents.md](docs/compute-agents.md).

## Built with

| Technology | Where | What it does here |
|---|---|---|
| **Rust** 1.99, edition 2024 | Every crate | The daemon, the adapters and the window; `unsafe` forbidden, Clippy pedantic |
| **GPUI** | `crates/client-gpui` | The native window, GPU drawn, from the Zed editor |
| **tokio** and **axum** | `crates/daemon` | The async runtime and the HTTP API |
| **SQLite** | `crates/daemon` | The audit log, metric history and saved connections, built in |
| **ring** | `crates/daemon`, `crates/net` | Sealing secrets, the reveal code's HMAC, TLS pinning |
| **russh** | `crates/ssh` | SSH logins with pinned host keys |
| **alacritty_terminal** | `crates/client-gpui` | The terminal grid the window draws |

## Build from source

You need Node 22 or later with pnpm, and rustup (the pinned 1.99 comes from `rust-toolchain.toml`). On Linux, GPUI also
needs its system libraries; the preflight check names any that are missing.

```sh
sudo apt install pkg-config libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libxcb1-dev libfontconfig-dev libfreetype-dev libvulkan1
pnpm install
pnpm demo       # the daemon and the window against a simulated lab
```

| Command | What it does |
|---|---|
| `pnpm dev` | The daemon and the window together, with only the devices you connect |
| `pnpm dev:watch` | The same, rebuilt and restarted each time you save a file under `crates/` (a build that fails keeps the last one running) |
| `pnpm demo` | The same against a simulated UniFi gateway, Synology NAS and Proxmox host (`config.demo.toml`) |
| `pnpm dev:daemon` | Only `controllerd` |
| `pnpm dev:client` | Only the window (point it elsewhere with `HESTIA_URL` and `HESTIA_API_TOKEN`) |
| `pnpm check` | Format check, Clippy with warnings as errors, and every test; CI runs the same |
| `pnpm build` | Release builds of both |
| `pnpm brand` | Draws the brand kit again (PNGs need Inkscape) |
| `pnpm gateway:setup` | Deploys your Hestia Gateway to your Cloudflare account and prints the address and tokens to paste in Settings, Remote access ([docs/gateway.md](docs/gateway.md)) |

`pnpm dev` frees port 7421 (one above an installed daemon's 7420, so the two never meet), checks your machine, then runs `controllerd` with `config.dev.toml` and the window side by
side. The first build takes a few minutes; later ones take seconds.

### Layout

| Path | What it is |
|---|---|
| [`crates/core`](crates/core) | The `Provider` trait and the generic resource, metric and action model. Pure: no I/O, no clock |
| [`crates/proto`](crates/proto) | The `/v1` JSON API shared by the daemon and every client |
| [`crates/daemon`](crates/daemon) | `controllerd`: polling, actions, audit, secrets, the API and MCP |
| [`crates/client-gpui`](crates/client-gpui) | `hestia`: the GPUI window |
| [`crates/net`](crates/net) | The HTTPS client adapters share, with the certificate pinned inside the handshake |
| [`crates/ssh`](crates/ssh) | The daemon's SSH client, host key pinned |
| `crates/provider-*` | One crate per adapter: UniFi, Proxmox, Kubernetes, GitHub, Linux and Windows machines, and the mock lab |
| `crates/reporter` | `hestia-reporter`: runs on a machine that sends its own readings to the daemon's reporter port |
| [`install/`](install/README.md) | One-line installers for `hestia-reporter` on Linux, macOS and Windows, from the GitHub releases |
| [`deploy`](deploy/README.md) | Running `controllerd` as a service by hand |
| [`infra`](infra/README.md) | Provisioning outside the daemon: the Hestia Gateway, a Cloudflare Worker that lets remote apps and reporters reach a daemon with no open ports |
| [`packaging`](packaging/README.md) | The installers: `Packager.toml` inputs, the systemd unit, the RPM's desktop entry |
| [`docs`](docs) | Security, agents, manifests, troubleshooting |
| [`assets/brand`](assets/brand/README.md) | The mark, lockups, app icons and motion |
| `.github/assets/readme` | The pictures on this page; the `.diagram` files are their [Plotwork](https://plotwork.dev) sources |

## Releases

| Branch | What happens there |
|---|---|
| `feat/...`, `fix/...` | Your work. Open a pull request into `dev`; CI must pass before it merges. |
| `dev` | Every merge that carries a `feat`, `fix` or `perf` publishes a **beta** pre-release, such as `v0.3.0-beta.2`, with installers for every system. |
| `main` | `dev` merges here (with a merge commit). That updates the release pull request; merging it publishes the **stable** release. |

Commit messages follow [Conventional Commits](https://www.conventionalcommits.org): a `feat` raises the minor version
while Hestia is below 1.0, a `fix` the patch. On `main`, [release-please](https://github.com/googleapis/release-please)
keeps one release pull request with the next version and `CHANGELOG.md`; merging it tags a draft release, the
[build workflow](.github/workflows/build.yml) builds Linux (`.deb`, `.rpm`, `.AppImage`), macOS (Apple silicon and
Intel `.dmg`) and Windows (setup `.exe`, `.msi`), each on x64 and ARM, attests every file, and the release is published
once every build has passed.

Betas are built the same way from `dev` but never committed: the version is stamped in for the build, so `main` only
ever holds stable versions. They skip `.rpm` and `.msi`, which do not accept a pre-release version, are never marked as
the latest release, and are never offered by the window's update check. Someone running a beta is told once the stable
version ships. To build an existing release again, run Actions, release, Run workflow with its tag.

A watchdog workflow re-runs a failed ci, beta or release run on `main` or `dev` once, opens an issue labelled
`ci-failure` when it fails again, and closes that issue when the workflow passes.

## Roadmap

| Phase | Scope | State |
|---|---|---|
| 1 | Core, daemon, config, SQLite, API, audit log | Done |
| 2 | UniFi: devices, clients, networks, ports; restart and PoE power-cycle | Done |
| 3 | Synology, read only: volumes, health, SMART, containers | Planned |
| 4 | The window: inventory tree, detail pane, live readings | Done |
| 5 | Hypervisors: Proxmox and vSphere behind one interface | Proxmox done; vSphere next |
| 6 | Provisioning: Packer golden images, a Terraform deploy wizard, UniFi DNS records | Planned |
| 7 | Actions on real hardware, with confirmation | Done |
| 8 | Alerts and notifications from the daemon | Planned |
| 9 | Business services: Kubernetes, GitHub runners, manifests, SSH terminals | Done; more next |

## Brand

The mark is one module cut in two, a slot in its top and bottom so it reads as an H, and in the logo it is the H. The two
halves are the daemon and the window, two parts of one controller. Every file is drawn from one set of numbers by
`pnpm brand`; see [assets/brand](assets/brand/README.md).

| Loading | Refreshing | Updating |
|:---:|:---:|:---:|
| <img src="assets/brand/motion/loading.svg" width="72" alt="The Hestia mark, loading"> | <img src="assets/brand/motion/refreshing.svg" width="72" alt="The Hestia mark, refreshing"> | <img src="assets/brand/motion/updating.svg" width="72" alt="The Hestia mark, updating"> |
| Startup, until controllerd answers | A refresh you ask for (Ctrl or Cmd+R) | An action running, and app updates |

Product logos come from [Simple Icons](https://simpleicons.org) under CC0. Each is its owner's trademark; Hestia shows
them only to name the product. See [the notice](crates/client-gpui/assets/logos/NOTICE.md).

## Troubleshooting

| Problem | Fix |
|---|---|
| "GPUI needs development files that are not installed" | Install the Linux libraries above; on WSL use WSLg so the window has a display |
| rustup is missing | Install it from [rustup.rs](https://rustup.rs); the first build fetches the pinned toolchain |
| Node is too old | Node 22 or later; with nvm, `nvm install` reads `.nvmrc` |
| The window says controllerd is not answering | Start the daemon (`pnpm dev:daemon`, or the service), or set `HESTIA_URL` to its address |
| "no API token" | Point `HESTIA_TOKEN_FILE` at the daemon's `api-token`, or set `HESTIA_API_TOKEN` |
| "sealed with a different secrets key" | Put the secrets key back (the key file or `HESTIA_SECRETS_KEY`) |

More in [docs/troubleshooting.md](docs/troubleshooting.md).

## See also

| Document | What it covers |
|---|---|
| [config.example.toml](config.example.toml) | Every setting, documented |
| [docs/security.md](docs/security.md) | Tokens, sealed secrets, the reveal code, TLS, the audit log |
| [docs/agents.md](docs/agents.md) | Connecting Claude over MCP, the tools, approvals, agent tokens |
| [docs/compute-agents.md](docs/compute-agents.md) | Claude sub-agents on your other machines: setup, tools, limits |
| [docs/manifests.md](docs/manifests.md) | Setting things up in bulk from YAML |
| [docs/gateway.md](docs/gateway.md) | Remote access from anywhere through your own Hestia Gateway on Cloudflare: pairing computers, reporters, what is protected |
| [docs/windows.md](docs/windows.md) | Watching a Windows machine, and a k3s inside its WSL, over SSH |
| [homelab-controller-brief.md](homelab-controller-brief.md) | The project brief: goals, reference environment, phases |
| [CLAUDE.md](CLAUDE.md) | Rules for working in this repository |

<div align="center">
<br>
<a href="https://buungroup.com"><picture><source media="(prefers-color-scheme: dark)" srcset="assets/brand/mark-white.svg"><img alt="Hestia" src="assets/brand/mark.svg" width="40"></picture></a>
<br>
<sub>Made by <a href="https://buungroup.com">Buun Group</a>. The code follows the <a href="https://github.com/buun-group/standards">Buun Group coding standards</a>.</sub>
</div>

## Licence

Hestia is free software under the [Apache License 2.0](LICENSE).
