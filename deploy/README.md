# deploy

Running `controllerd` for real, outside `pnpm dev`, from a release archive. The installers (`.deb`, `.rpm`, `.dmg`,
setup `.exe` and the rest) do this for you: the window runs `controllerd --install-service` on first launch. This
folder is for the `.tar.gz` and `.zip`, or a daemon on a machine without the window.

## Contents

| Path | Purpose |
|---|---|
| `controllerd.service` | A systemd user unit: the daemon starts at login and keeps polling while the window is closed |
| `agent/` | The sandbox a Claude agent runs in on a connected machine: `Dockerfile` and `hestia-agent.sh` (clone, branch, setup, run Claude Code headless or in tmux for a session, push, report; the clone and push run as one user with the git token, everything of the repository's as another without it). controllerd builds it on the machine the first time; see [docs/compute-agents.md](../docs/compute-agents.md). `graphics.dockerfile` holds Chromium and Blender, joined into `Dockerfile` above its entrypoint as a second image, for repositories that ask for graphics tools |

## Linux, as a user service

Unpack the release archive, then:

```sh
mkdir -p ~/.local/share/hestia ~/.config/hestia ~/.config/systemd/user
cp controllerd hestia ~/.local/share/hestia/
cp config.example.toml ~/.config/hestia/config.toml     # set [storage] dir, such as ~/.local/share/hestia/data
cp deploy/controllerd.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now controllerd
journalctl --user -u controllerd -f                      # the log, including where the token and secrets key are
```

Then start the window with `~/.local/share/hestia/hestia`. It finds the daemon on `127.0.0.1:7420`; give it the token with
`HESTIA_TOKEN_FILE=<storage dir>/api-token` or `HESTIA_API_TOKEN`.

The daemon makes its secrets key at `~/.config/hestia/secrets.key` on first start. Back that file up apart from the
storage folder: without it the kept device keys cannot be opened. See [docs/security.md](../docs/security.md).

`controllerd` listens on loopback only until TLS lands, so run it on the machine you use the window from, or reach it
over an SSH tunnel.
