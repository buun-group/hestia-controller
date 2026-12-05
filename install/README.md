# install

One-line installers for `hestia-reporter`, the program a machine runs to send its readings to Hestia when Hestia
cannot log in to it. They download the reporter for the machine from this repository's GitHub releases, check it against
the release's `SHA256SUMS`, put it on the user's PATH and, given the connection's settings, start it with the user's
session. Hestia shows each connection's own line, with its port, fingerprint and id filled in.

## Use

Linux and macOS:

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
| `reporter.sh` | Linux and macOS: the static (musl) build on Linux, so any distribution runs it, or the glibc one for older releases |
| `reporter.ps1` | Windows PowerShell 5.1 and up, x64 and arm64; stops a running reporter before it replaces it |
