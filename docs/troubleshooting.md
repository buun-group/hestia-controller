# Troubleshooting

Platform setup and first-run errors. The README's Troubleshooting section has the short version of each.

| Symptom | Section |
|---|---|
| The build fails with `unable to find library -lxkbcommon-x11` | [Linux system libraries](#linux-system-libraries) |
| `cannot open a window` | [No display](#no-display) |
| `cannot listen on 127.0.0.1:7420` | [Port in use](#port-in-use) |
| The window shows "controllerd refused the API token" | [Token mismatch](#token-mismatch) |

## Linux system libraries

GPUI links against xkbcommon (with its X11 part), Wayland, XCB, fontconfig and freetype, and draws through Vulkan. Most desktops have the runtime libraries; the build also needs their development files. On Ubuntu or Debian:

```sh
sudo apt install pkg-config libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libxcb1-dev libfontconfig-dev libfreetype-dev libvulkan1
```

On Fedora: `sudo dnf install libxkbcommon-devel libxkbcommon-x11-devel wayland-devel libxcb-devel fontconfig-devel freetype-devel vulkan-loader`.

`node tools/preflight.mjs` checks for these without building anything.

## No display

The window needs a Wayland or X11 session. Over SSH, run only `pnpm dev:daemon` there and the client on your desktop. On WSL, use Windows 11 with WSLg; `echo $WAYLAND_DISPLAY $DISPLAY` should print values. If Vulkan is unavailable, Mesa's software driver (`mesa-vulkan-drivers`) lets the window open, more slowly.

## Port in use

Another `controllerd` holds the port: 7420 for an installed daemon, 7421 for `pnpm dev`. `pnpm dev` frees 7421 first; if you started the daemon another way, stop it, or change `api.bind` in your config (and `tools/dev-ports.mjs` for `pnpm dev`).

## Token mismatch

The client sent a token the daemon does not expect, usually because the daemon was started with `HESTIA_API_TOKEN` set and the client was not, or the other way round. Give both the same value, or unset it on both so the client reads the daemon's `.hestia/api-token`.

## See also

| Document | What it covers |
|---|---|
| [README](../README.md) | Quick start and commands |
| [security.md](security.md) | How tokens and secrets work |
