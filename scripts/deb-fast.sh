#!/usr/bin/env bash
# A Linux .deb of the desktop app, fast: for fix builds and dev packages. Tagged releases use
# scripts/bundle.sh (the release profile as the root Cargo.toml sets it: thin LTO, one codegen
# unit), which calls this script with --release for its .deb, so both lay the package out alike.
#
#   scripts/deb-fast.sh              build, package, check, print the package and its size
#   scripts/deb-fast.sh --release    the same with the full release profile (slow, smaller)
#   scripts/deb-fast.sh --no-build   package what the target directory already holds
#
# What makes it quick: the release profile without LTO, with 16 codegen units and incremental
# builds, set through CARGO_PROFILE_RELEASE_* for this run only; the target directory is the
# workspace's own (CARGO_TARGET_DIR), so a small change rebuilds the changed crates and the link;
# and the package is put together with dpkg-deb directly, with no bundler step.
#
# The package links against THIS computer's WebKitGTK and glibc. It installs on the same
# distribution family and release as it was built on (or newer); a package for Debian or Ubuntu is
# built on Debian or Ubuntu. On a computer without dpkg it can be made and inspected, not installed.
#
# In the package: the layout of scripts/linux-files.sh (atlas-app, atlas-helper, the `atlas` command
# line, the udev rule, the storage gadget's boot files, the menu entry, the icons, install-kind "deb"),
# the same as scripts/rpm-fast.sh's, and a postinst that reloads udev's rules. Not in it, and
# checked: the UI bridge and the simulated devices (feature `sim`).
#
# The version is the workspace rule's (scripts/version-rule.sh): ATLAS_VERSION when set (a tagged
# release), else <release>-dev.<commit count>+<commit>, which needs a committed tree. The package
# carries it as dpkg orders it: the first `-` becomes `~`, so a dev build sorts below its release.
#
# Output: DEB_OUT (default <target>/deb). Needs: cargo, bun, dpkg-deb.
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root"

profile=fast build=1
for a in "$@"; do
  case $a in
    --release) profile=release ;;
    --no-build) build=0 ;;
    -h|--help) sed -n '2,28p' "$0"; exit 0 ;;
    *) echo "deb-fast: unknown argument $a" >&2; exit 2 ;;
  esac
done
command -v dpkg-deb >/dev/null || { echo "deb-fast: needs dpkg-deb (the dpkg package)" >&2; exit 1; }

# shellcheck source=scripts/version-rule.sh
source scripts/version-rule.sh
version=${ATLAS_VERSION:-$(atlas_version "$root")} || exit 1
deb_version=${version/-/\~}
case $(uname -m) in
  x86_64) arch=amd64 ;;
  aarch64) arch=arm64 ;;
  *) echo "deb-fast: no Debian architecture name for $(uname -m)" >&2; exit 1 ;;
esac

target=${CARGO_TARGET_DIR:-$root/target}
case $target in /*) ;; *) target=$root/$target ;; esac
out=${DEB_OUT:-$target/deb}
app=apps/desktop
start=$SECONDS

# shellcheck source=scripts/linux-files.sh
source scripts/linux-files.sh
[ "$build" -eq 0 ] || linux_build "$profile" "$version" deb-fast
linux_built "$target" deb-fast
stage=$(mktemp -d "$target/deb-stage.XXXXXX")
trap 'rm -rf "$stage"' EXIT
pkg=$stage/atlas-hardware-manager
linux_files_stage "$pkg" "$target" deb
installed_kb=$(du -sk "$pkg/usr" | cut -f1)
mkdir -p "$pkg/DEBIAN"
install -m 0755 $app/src-tauri/bundle/linux/postinst "$pkg/DEBIAN/postinst"
cat > "$pkg/DEBIAN/control" <<CONTROL
Package: atlas-hardware-manager
Version: $deb_version
Architecture: $arch
Maintainer: Prometheus Dynamics <https://github.com/Prometheus-Dynamics/Atlas-Hardware-Manager>
Installed-Size: $installed_kb
Depends: libwebkit2gtk-4.1-0, libgtk-3-0, pkexec | policykit-1
Section: utils
Priority: optional
Homepage: https://github.com/Prometheus-Dynamics/Atlas-Hardware-Manager
Description: Find, flash, update and watch your boards
 Atlas Hardware Manager finds every board on your computer and your robot,
 flashes it, updates it and manages its slots, and gets you in when it is broken.
CONTROL

mkdir -p "$out"
deb=$out/atlas-hardware-manager_${deb_version}_${arch}.deb
dpkg-deb --root-owner-group -Zxz --build "$pkg" "$deb" >/dev/null

# The package as built, read back: what a person installing it gets.
listing=$(dpkg-deb --contents "$deb")
for want in "${linux_files_wanted[@]}"; do
  grep -q " \.$want\$" <<<"$listing" || { echo "deb-fast: $want is missing from $deb" >&2; exit 1; }
done
if grep -q 'ui-bridge' <<<"$listing"; then
  echo "deb-fast: the UI bridge is in $deb" >&2; exit 1
fi
# No path of this computer in any program the package carries (SHIPPED-PATHS): a package that holds one is removed.
scripts/scan-host-paths.sh "$deb" || { rm -f -- "$deb"; echo "deb-fast: $deb held a host path: not made" >&2; exit 1; }
size() { stat -c %s "$1" | awk '{ printf "%.1f MB", $1 / 1e6 }'; }
echo "deb-fast: $deb"
echo "deb-fast: version $deb_version, $(size "$deb") packed, $(awk -v k="$installed_kb" 'BEGIN { printf "%.1f MB", k / 1024 }') installed (atlas-app $(size "$target/release/atlas-app"), atlas-helper $(size "$target/release/atlas-helper"), atlas $(size "$target/release/atlas"), usbboot $(du -sk "$pkg/usr/lib/atlas-hardware-manager/usbboot" | awk '{ printf "%.1f MB", $1 / 1024 }')), $((SECONDS - start)) s"
echo "deb-fast: install with: sudo apt install $deb"
