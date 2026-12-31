# hestia-provider-host

One Linux machine behind Hestia's `Provider` trait: the one the daemon runs on (`local`), or one reached over SSH (`ssh://runner.lan`). CPU, memory, swap, load, temperature, network, each file system, each NVIDIA GPU and each running Docker container, so a CI machine shows its runners busy and what they cost.

## Standards

Code here follows:

| Standard | What it governs |
|---|---|
| [Code organisation](../../../.standards/docs/standards/core/code-organisation.md) | Pure parsing in `parse.rs` and mapping in `map.rs`, I/O in `lib.rs` |
| [Security](../../../.standards/docs/standards/core/security.md) | The SSH host key pinned like a device certificate; the script only reads |

## Local rules

| Rule | Departs from | Why |
|---|---|---|
| Talks to its machine through `hestia_ssh::run`, or a local `sh`, not `hestia_net::Client` | Every other adapter uses `hestia_net` | A machine has no HTTPS API to read; SSH is how its owner already reaches it, and its host key is pinned the same way |
| The host key is kept as hex, not OpenSSH's `SHA256:` base64 | OpenSSH's own spelling | Both are the same 32 bytes; hex goes through the test, trust and pin steps every connection uses (`keyprint.rs`) |
| A container's CPU is a share of the whole machine | `docker stats`, which counts one thread as 100% | A busy runner then reads like the machine it is using, and alerts stay meaningful |
| A runner container counts as a job only above 5% of one thread | - | An idle runner waits for work at almost no CPU; Docker cannot say whether it holds a job, so being busy is the sign |
| The machine's logo follows its distribution (Ubuntu, Arch, Alpine, Raspberry Pi, else Tux); containers show Docker's, runner containers GitHub's | - | A machine and its work read at a glance |
| No actions | - | Read only, for now |

## Contents

| Path | Purpose |
|---|---|
| `lib.rs` | The provider: runs the script locally or over SSH, keeps the last two readings, records the host key shown |
| `probe.rs` | The script: one shell run that prints each source under a `@@name` line |
| `parse.rs` | The script's output into a `Reading`. Pure, tested against a recorded run |
| `recorded.txt` | That recorded run: a k3s machine with one GPU and two runner containers, one busy |
| `attach.rs` | Opening a running sandbox's tmux session as a terminal: `docker exec -it` over SSH on a remote machine, or `attach/local.rs` on this one |
| `attach/local.rs` | This machine's attach through the Docker socket's exec API, upgraded to a raw stream; Linux and macOS only (Docker on Windows uses a named pipe) |
| `docker.rs` | Sandboxes on the machine: Docker containers Hestia starts for one piece of work (a Claude agent) and removes after. Each command is a script on `sh -s` standard input, so secrets never reach a command line. A sandbox that asks for it gets more shared memory and the machine's graphics cards, and starts without the cards on a machine that has none |
| `kube.rs` | The Kubernetes the machine runs (k3s on it or in a WSL distribution), read with its own `kubectl` and mapped by the Kubernetes adapter, under the machine with `k8s/` ids |
| `map.rs` | A reading, and the one before it, into resources and metrics. Pure |
| `keyprint.rs` | Host key fingerprints between OpenSSH's `SHA256:` base64 and Hestia's hex |
| `windows.rs` | What only a Windows machine has: its WSL distributions, read from `wsl.exe --list --verbose`, as the machine's children. The Windows script itself is in `probe.rs`, printing the Linux shapes so `parse.rs` reads both |
| `windows.txt` | A recorded Windows run, names changed: 32 threads, three drives, one GPU, Docker Desktop containers, two WSL distributions |
| `inbox.rs` | Readings a reporter sent, by connection id, for that connection's provider: the latest only, with when it came; silent after a minute |
| `here.rs` | Reading the machine this code runs on (PowerShell on Windows, `sh` elsewhere), for the daemon's own machine and for `hestia-reporter`; `no_window`, which keeps every console program they run from opening a window on Windows |
