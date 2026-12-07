# install

One-line installers for `hestia-reporter`, the program a machine runs to send its readings to Hestia when Hestia
cannot log in to it. They download the reporter for the machine from this repository's GitHub releases, check it against
the release's `SHA256SUMS`, put it on the user's PATH and, given the connection's settings or a one-time code, run it as a
service from boot. Hestia shows each connection's own line, with its port, fingerprint and id filled in.

## Use

Easiest, with a Hestia Gateway: in Hestia, open Connections, Add a machine, and choose Make install line. Paste the
line on the machine. Your gateway serves these same scripts (bundled when it deploys) with its address filled in, and
the one-time code in the line sets up everything else. The reporter then runs as a service from boot:

```sh
curl -fsSL 'https://hestia-gateway.<you>.workers.dev/install.sh?v=<version>' | sh -s -- <code>
```

```powershell
$env:HESTIA_ENROLL='<code>'; irm 'https://hestia-gateway.<you>.workers.dev/install.ps1?v=<version>' | iex
```

On Linux, run as root for a system service; as a user, the reporter's user service starts at boot once lingering is
on, which it turns on where the system allows. On Windows, run PowerShell as administrator.

By hand, Linux and macOS:

```sh
curl -fsSL https://raw.githubusercontent.com/buun-group/hestia-controller/main/install/reporter.sh | sh
curl -fsSL https://raw.githubusercontent.com/buun-group/hestia-controller/main/install/reporter.sh | sh -s -- --daemon https://hestia.lan:7421 --fingerprint AB:CD:... --id my-pc --key <key>
```

Windows, in an admin PowerShell (the reporter itself runs as you, so it sees your WSL and Docker Desktop):

```powershell
irm https://raw.githubusercontent.com/buun-group/hestia-controller/main/install/reporter.ps1 | iex
$env:HESTIA_DAEMON='https://hestia.lan:7421'; $env:HESTIA_FINGERPRINT='AB:CD:...'; $env:HESTIA_ID='my-pc'; $env:HESTIA_REPORTER_KEY='<key>'; irm https://raw.githubusercontent.com/buun-group/hestia-controller/main/install/reporter.ps1 | iex
```

Run either again to update the reporter in place.

| Setting | What it does |
|---|---|
| `HESTIA_VERSION` | A release tag, such as `v0.3.0-beta.19`. Unset: the newest release with a reporter, a stable one before a beta |
| `HESTIA_BIN_DIR` | Where `reporter.sh` puts the program; `~/.local/bin` by default. Windows uses `%LOCALAPPDATA%\Programs\hestia-reporter` |

## Contents

| Path | Purpose |
|---|---|
| `reporter.sh` | Linux and macOS: the static (musl) build on Linux, so any distribution runs it, or the glibc one for older releases; with `HESTIA_GATEWAY` set by a gateway, its one argument is an Add a machine code |
| `reporter.ps1` | Windows PowerShell 5.1 and up, x64 and arm64; stops a running reporter before it replaces it; with `$HestiaGateway` set by a gateway, `HESTIA_ENROLL` holds an Add a machine code |
