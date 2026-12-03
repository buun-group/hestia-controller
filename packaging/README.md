# packaging

What turns a release build into installers. The [build workflow](../.github/workflows/build.yml) runs it for
every system for each beta and stable release; this folder and [`Packager.toml`](../Packager.toml) hold its inputs.

## Contents

| Path | Purpose |
|---|---|
| `hestia.ico` | The Windows installer and program icon, from `assets/brand/icons` (16 to 256 px) |
| `hestia.rc` | Builds `hestia.ico` into `hestia.exe` as icon 1 (`crates/client-gpui/build.rs`), for Explorer, shortcuts, the taskbar and the window |
| `linux/controllerd.service` | The systemd user unit the `.deb` and `.rpm` install for every user, running `/usr/bin/controllerd` |
| `linux/hestia.desktop` | The menu entry the `.rpm` installs |
| `linux/hestia-deb.desktop` | The template cargo-packager fills for the `.deb` and AppImage menu entry |

Every menu entry names `StartupWMClass=com.buungroup.hestia`, the window's app id, so docks and taskbars match the
window to its entry and show Hestia's icon rather than a blank one.

## What each installer does

Every package carries the window (`hestia`) and the daemon (`controllerd`) side by side. On first launch, when no
daemon answers on this machine, the window runs `controllerd --install-service`: the daemon starts at once and at every
login, with the config it writes to the platform's config folder. `controllerd --uninstall-service` turns that off.

| System | Files | Tool | The daemon runs as |
|---|---|---|---|
| Linux | `.deb` | cargo-packager | The packaged systemd user unit, enabled by the window |
| Linux | `.rpm` | cargo-generate-rpm, from `[package.metadata.generate-rpm]` in `crates/client-gpui/Cargo.toml` | As above |
| Linux | `.AppImage` | cargo-packager, finished by hand (it leaves `AppRun` without execute for others) | A user unit pointing at a copy in `~/.local/share/hestia/bin`, since the AppImage's mount goes away |
| macOS | `.dmg` | cargo-packager | A LaunchAgent, `com.buungroup.hestia.controllerd` |
| Windows | setup `.exe`, `.msi` | cargo-packager (NSIS, WiX) | A `HestiaControllerd` value in the current user's Run key, running `hestia.exe --start-daemon` so no console opens |

Windows will not overwrite a running program, so the setup `.exe` stops `controllerd.exe` before it copies files
(`preinstall-section` in `Packager.toml`). The window starts the daemon again on its next launch.

## Making them by hand

```sh
cargo build --release -p hestia-daemon -p hestia-client-gpui
cargo install --locked cargo-packager --version 0.11.8
mkdir -p pkg && cp target/release/hestia target/release/controllerd pkg/
cargo packager -c Packager.toml --out-dir pkg -f deb          # or app,dmg on macOS, nsis,wix on Windows
cargo install --locked cargo-generate-rpm --version 0.21.1
cargo generate-rpm -p crates/client-gpui -o pkg/
```

Releases are automatic (see the README's Releases section): release-please keeps `Cargo.toml` and `Packager.toml` in
step for stable releases, and a beta's version is stamped in for its build only. The builds are unsigned for now: macOS asks you to
right-click and Open, Windows SmartScreen to choose More info, then Run anyway.
