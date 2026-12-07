#!/bin/sh
# Installs hestia-reporter on Linux or macOS, from this repository's GitHub releases, in one line:
#
#   curl -fsSL https://raw.githubusercontent.com/buun-group/hestia-controller/main/install/reporter.sh | sh
#
# With the connection's settings from Hestia, it also starts the reporter with this user's session:
#
#   curl -fsSL .../install/reporter.sh | sh -s -- --daemon https://hestia.lan:7421 --fingerprint AB:CD:... --id my-pc --key <key>
#
# Easiest: Hestia's Add a machine gives a line that fetches this script from your Hestia Gateway, with the gateway's
# address in HESTIA_GATEWAY, and a one-time code that sets everything else up:
#
#   curl -fsSL 'https://hestia-gateway.you.workers.dev/install.sh?v=0.3.0' | sh -s -- K7QF-3MZD-9WXR
#
# It picks the newest release that carries a reporter for this machine (a stable one before a beta), or the tag in
# HESTIA_VERSION, such as v0.3.0-beta.19. The download must match the release's SHA256SUMS. The program goes in
# HESTIA_BIN_DIR, ~/.local/bin by default. Running it again updates the reporter in place.
set -eu

REPO="buun-group/hestia-controller"
VERSION="${HESTIA_VERSION:-}"
DEST="${HESTIA_BIN_DIR:-$HOME/.local/bin}"
NAME="hestia-reporter"

fail() {
  printf 'hestia-reporter install: %s\n' "$1" >&2
  exit 1
}

fetch() {
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL "$1"
  elif command -v wget >/dev/null 2>&1; then
    wget -qO- "$1"
  else
    fail "needs curl or wget"
  fi
}

# On Linux the static (musl) build runs anywhere; the glibc one is the fallback for releases before it.
case "$(uname -s)" in
  Linux) systems="unknown-linux-musl unknown-linux-gnu" ;;
  Darwin) systems="apple-darwin" ;;
  *) fail "$(uname -s) is not supported here; on Windows use install/reporter.ps1" ;;
esac
case "$(uname -m)" in
  x86_64 | amd64) arch="x86_64" ;;
  aarch64 | arm64) arch="aarch64" ;;
  *) fail "no reporter is built for $(uname -m)" ;;
esac
if [ -n "$VERSION" ]; then
  api="https://api.github.com/repos/$REPO/releases/tags/$VERSION"
else
  api="https://api.github.com/repos/$REPO/releases?per_page=30"
fi
releases=$(fetch "$api")
url=""
for system in $systems; do
  target="$arch-$system"
  urls=$(printf '%s' "$releases" | grep -o "https://github.com/$REPO/releases/download/[^\"]*/$NAME-[^\"]*-$target\"" | tr -d '"') || true
  url=$(printf '%s\n' "$urls" | grep -v -- '-beta\.' | head -n 1) || true
  [ -n "$url" ] || url=$(printf '%s\n' "$urls" | head -n 1)
  [ -n "$url" ] && break
done
[ -n "$url" ] || fail "no release carries a reporter for $arch $(uname -s)${VERSION:+ in $VERSION}"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
file="${url##*/}"
printf 'Downloading %s\n' "$file"
fetch "$url" >"$work/$file"
fetch "${url%/*}/SHA256SUMS" >"$work/SHA256SUMS"

want=$(grep " \*\{0,1\}$file\$" "$work/SHA256SUMS" | cut -d ' ' -f 1) || true
[ -n "$want" ] || fail "$file is not in the release's SHA256SUMS"
if command -v sha256sum >/dev/null 2>&1; then
  got=$(sha256sum "$work/$file" | cut -d ' ' -f 1)
else
  got=$(shasum -a 256 "$work/$file" | cut -d ' ' -f 1)
fi
[ "$got" = "$want" ] || fail "$file does not match its checksum; nothing was installed"

mkdir -p "$DEST"
chmod 755 "$work/$file"
mv -f "$work/$file" "$DEST/$NAME"
printf 'Installed %s\n' "$DEST/$NAME"
case ":$PATH:" in
  *":$DEST:"*) ;;
  *) printf 'Add %s to PATH to run %s by name.\n' "$DEST" "$NAME" ;;
esac

# Served by a Hestia Gateway (its /install.sh sets HESTIA_GATEWAY): the one argument is the code from Add a machine.
if [ -n "${HESTIA_GATEWAY:-}" ] && [ "$#" -eq 1 ] && [ "${1#--}" = "$1" ]; then
  exec "$DEST/$NAME" install --daemon "$HESTIA_GATEWAY" --enroll "$1"
fi
if [ "$#" -gt 0 ]; then
  exec "$DEST/$NAME" install "$@"
fi
printf '\nNext: make a key, add a hestia-reporter connection in Hestia with it, then run the install line Hestia gives:\n'
printf '  %s key\n' "$DEST/$NAME"
