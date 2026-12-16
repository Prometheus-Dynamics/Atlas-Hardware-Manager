#!/usr/bin/env bash
# Fetch and SHA-256 verify the pinned upstream `wdi-simple.exe` (libwdi, LGPLv3)
# redistributed by Raspberry Pi's `usbboot` repository at commit 49e9068f
# (the same commit pinned in crates/flash/gadget-linux/src/usbboot.rs).
#
# Output: apps/desktop/src-tauri/bundle/windows/staged/wdi-simple.exe (gitignored).
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
dest="${1:-$root/apps/desktop/src-tauri/bundle/windows/staged/wdi-simple.exe}"

COMMIT="49e9068f7150490825a7d9f72de348ae3c4dbe6d"
URL="https://raw.githubusercontent.com/raspberrypi/usbboot/${COMMIT}/win32/redist/wdi-simple.exe"
SHA256="9a986bdf3dbaf1580d1e0e07e46b17d0b08e6cbd1edc1da33d5f6ac5b72780e5"

file_sha256() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | awk '{print $1}'
  else
    echo "fetch-wdi-simple: neither sha256sum nor shasum found" >&2
    return 1
  fi
}

mkdir -p "$(dirname "$dest")"

if [ -f "$dest" ]; then
  got=$(file_sha256 "$dest")
  if [ "$got" = "$SHA256" ]; then
    echo "fetch-wdi-simple: verified cached $dest ($SHA256)"
    exit 0
  fi
  echo "fetch-wdi-simple: cached $dest has sha256 $got != $SHA256; re-fetching" >&2
  rm -f "$dest"
fi

tmp="${dest}.part.$$"
trap 'rm -f "$tmp"' EXIT
echo "fetch-wdi-simple: downloading $URL"
curl -fsSL --retry 3 --retry-delay 2 "$URL" -o "$tmp"
got=$(file_sha256 "$tmp")
if [ "$got" != "$SHA256" ]; then
  echo "fetch-wdi-simple: SHA-256 mismatch for $URL (got $got, expected $SHA256)" >&2
  exit 1
fi
mv -f "$tmp" "$dest"
trap - EXIT
echo "fetch-wdi-simple: staged $dest ($(wc -c < "$dest") bytes, sha256 $SHA256)"
