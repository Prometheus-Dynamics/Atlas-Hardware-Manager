# Sourced by scripts/deb-fast.sh and scripts/rpm-fast.sh: one build and one package layout for both, so a .deb and an
# .rpm carry the same files.
#
#   linux_build <fast|release> <version> <who>   builds atlas-app (UI inside), atlas-helper and atlas; no `sim`
#   linux_built <target dir> <who>               the three programs are built, and atlas-app has no simulated devices
#   linux_files_stage <root> <target> <kind>     stages the package root; kind is deb or rpm (the install-kind file)
#
# The package root:
#   /usr/bin/atlas-app, /usr/bin/atlas-helper (the disk writer, run through pkexec)
#   /usr/bin/atlas                                         the command line (crates/tools/cli, `atlas flash`)
#   /usr/lib/udev/rules.d/61-atlas-flash.rules             the logged-in user's access to a board in USB boot
#   /usr/lib/atlas-hardware-manager/usbboot/mass-storage-gadget64/
#                                                          the storage gadget's boot files (scripts/usbboot-files.sh)
#   /usr/lib/atlas-hardware-manager/install-kind           "deb" or "rpm", which the app's own update reads
#   the menu entry and the icons
# The post-install script (udev reloads the rule and applies it to what is plugged in) is
# apps/desktop/src-tauri/bundle/linux/postinst, for both.

linux_build() {
  local profile=$1 version=$2 who=$3
  # No path of the builder's CARGO_HOME in the programs (scripts/shipped-paths.sh).
  # shellcheck source=scripts/shipped-paths.sh
  source scripts/shipped-paths.sh
  shipped_paths_env
  if [ "$profile" = fast ]; then
    export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 CARGO_PROFILE_RELEASE_INCREMENTAL=true
  fi
  echo "==> $who: the UI"
  (cd apps/desktop && bun install --frozen-lockfile >/dev/null && bun run build >/dev/null)
  echo "==> $who: atlas-app, atlas-helper and atlas ($profile profile)"
  # custom-protocol: the UI is inside the program. No `sim`: a package has no simulated devices.
  ATLAS_VERSION=$version cargo build --locked --release -p atlas-app --bin atlas-app -p atlas-helper --bin atlas-helper \
    -p atlas-cli --bin atlas --features atlas-app/custom-protocol
}

linux_built() {
  local target=$1 who=$2 bin
  for bin in atlas-app atlas-helper atlas; do
    [ -x "$target/release/$bin" ] || { echo "$who: $target/release/$bin is not built" >&2; return 1; }
  done
  # The simulated devices' calls are named in a `sim` build and nowhere else.
  if grep -q -a 'sim\.set_online' "$target/release/atlas-app"; then
    echo "$who: $target/release/atlas-app was built with the simulated devices (feature sim): not packaged" >&2
    return 1
  fi
}

linux_files_stage() {
  local pkg=$1 target=$2 kind=$3 root linux
  root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
  linux=$root/apps/desktop/src-tauri/bundle/linux
  install -D -m 0755 "$target/release/atlas-app" "$pkg/usr/bin/atlas-app"
  install -D -m 0755 "$target/release/atlas-helper" "$pkg/usr/bin/atlas-helper"
  install -D -m 0755 "$target/release/atlas" "$pkg/usr/bin/atlas"
  install -D -m 0644 "$linux/install-kind-$kind" "$pkg/usr/lib/atlas-hardware-manager/install-kind"
  install -D -m 0644 "$linux/61-atlas-flash.rules" "$pkg/usr/lib/udev/rules.d/61-atlas-flash.rules"
  mkdir -p "$pkg/usr/lib/atlas-hardware-manager/usbboot"
  "$root/scripts/usbboot-files.sh" "$pkg/usr/lib/atlas-hardware-manager/usbboot/mass-storage-gadget64" >&2
  install -D -m 0644 "$linux/atlas-hardware-manager.desktop" "$pkg/usr/share/applications/atlas-hardware-manager.desktop"
  install -D -m 0644 "$root/apps/desktop/src-tauri/icons/32x32.png" "$pkg/usr/share/icons/hicolor/32x32/apps/atlas-app.png"
  install -D -m 0644 "$root/apps/desktop/src-tauri/icons/128x128.png" "$pkg/usr/share/icons/hicolor/128x128/apps/atlas-app.png"
  install -D -m 0644 "$root/apps/desktop/src-tauri/icons/128x128@2x.png" "$pkg/usr/share/icons/hicolor/256x256@2/apps/atlas-app.png"
}

# What every package must hold, as package paths (the caller lists its package and checks each).
linux_files_wanted=(/usr/bin/atlas-app /usr/bin/atlas-helper /usr/bin/atlas /usr/lib/udev/rules.d/61-atlas-flash.rules
  /usr/lib/atlas-hardware-manager/usbboot/mass-storage-gadget64/2712/bootcode5.bin
  /usr/lib/atlas-hardware-manager/install-kind /usr/share/applications/atlas-hardware-manager.desktop)
