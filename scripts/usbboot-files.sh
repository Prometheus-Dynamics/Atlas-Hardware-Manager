#!/usr/bin/env bash
# The storage gadget's boot files that `atlas flash` serves a Pi boot ROM (docs/flash-cli.md), fetched once at the
# pinned commit of Raspberry Pi's usbboot and checked by SHA-256, then laid out the way atlas-rpiboot reads them:
# bootfiles.bin unpacked (2712/bootcode5.bin and the rest), boot.img and config.txt at the top.
#
#   scripts/usbboot-files.sh <out dir>     write the layout into <out dir> (made new; an existing one is refused)
#
# The pin is the set that booted a CM5's eMMC into the gadget on this bench on 2026-11-29 (the same three files, by
# SHA-256, as that run's). Downloads are cached under ${XDG_CACHE_HOME:-~/.cache}/atlas/usbboot/<commit>.
set -euo pipefail
commit=49e9068f7150490825a7d9f72de348ae3c4dbe6d
base=https://raw.githubusercontent.com/raspberrypi/usbboot/$commit
# path in the repository, file name, SHA-256
files=(
  "mass-storage-gadget64/boot.img boot.img ba98c962eb41270379681f78c97907890a791f281ff84bd0b98ea0fcf7fc441e"
  "mass-storage-gadget64/config.txt config.txt f74a9db07cd32f418e25754134840b138486e39cda2a4e536042b86c5c67b687"
  "firmware/bootfiles.bin bootfiles.bin 344c6a2c6a9109e0d041f58bd1a65f839c4f30d8bbe6a73eabd8e894772805ad"
)
out=${1:?usage: scripts/usbboot-files.sh <out dir>}
[ -e "$out" ] && { echo "usbboot-files: $out exists; give a new directory" >&2; exit 1; }
cache=${XDG_CACHE_HOME:-$HOME/.cache}/atlas/usbboot/$commit
mkdir -p "$cache"
for entry in "${files[@]}"; do
  read -r path name sum <<<"$entry"
  if ! echo "$sum  $cache/$name" | sha256sum --check --status 2>/dev/null; then
    curl -fsSL --retry 3 -o "$cache/$name.part" "$base/$path"
    mv "$cache/$name.part" "$cache/$name"
  fi
  echo "$sum  $cache/$name" | sha256sum --check --status || { echo "usbboot-files: $path does not have its pinned SHA-256" >&2; rm -f "$cache/$name"; exit 1; }
done
mkdir -p "$out"
install -m 0644 "$cache/boot.img" "$cache/config.txt" "$out/"
# Only regular files and folders, nowhere outside the layout.
tar -tf "$cache/bootfiles.bin" | grep -Ev '^[0-9]{4}/([A-Za-z0-9._-]+)?$' && { echo "usbboot-files: bootfiles.bin holds an unexpected path" >&2; exit 1; }
tar -xf "$cache/bootfiles.bin" -C "$out" --no-same-owner --no-same-permissions
chmod -R u=rwX,go=rX "$out"
[ -f "$out/2712/bootcode5.bin" ] || { echo "usbboot-files: no 2712/bootcode5.bin in the layout" >&2; exit 1; }
echo "usbboot-files: $out ($(du -sk "$out" | cut -f1) KiB, usbboot ${commit:0:7})"
