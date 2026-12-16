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
#   /usr/lib/atlas-hardware-manager/install-kind           "deb" or "rpm", which the app's own update reads
#   /usr/lib/atlas-hardware-manager/flashers               what a board in USB boot is started with to have its disk
#                                                          written (flashers/SHA256SUMS)
#   the menu entry and the icons
# Not carried: the storage gadget's boot files (Raspberry Pi's, 30 MiB). `atlas flash` fetches them on first use,
# pinned by commit and SHA-256 (crates/flash/gadget-linux/src/usbboot.rs); so does the app's Flash page.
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
  flashers_stage "${CARGO_TARGET_DIR:-target}/release"
  if [ "${ATLAS_INCLUDE_SIM_BUNDLE:-0}" = 1 ]; then
    sim_stage "${CARGO_TARGET_DIR:-target}/release"
  fi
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

# The flashers, each file as pinned, into <folder>/flashers.
flashers_stage() {
  local into=$1/flashers root file
  root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
  (cd "$root/flashers" && grep -v '^#' SHA256SUMS | sha256sum --check --quiet --strict -) ||
    { echo "linux-files: flashers/ is not what flashers/SHA256SUMS pins" >&2; return 1; }
  grep -v '^#' "$root/flashers/SHA256SUMS" | while read -r _ file; do
    install -D -m 0644 "$root/flashers/$file" "$into/$file"
  done
}

# Staged built-in helios-sim bundle(s) from apps/desktop/src-tauri/bundle/sim into <folder>/sim.
sim_stage() {
  local into=$1/sim root src file
  root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
  src=$root/apps/desktop/src-tauri/bundle/sim
  [ -d "$src" ] || return 0
  while IFS= read -r -d '' file; do
    local rel=${file#"$src"/}
    install -D -m 0644 "$file" "$into/$rel"
  done < <(find "$src" -type f -print0 | sort -z)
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
  flashers_stage "$pkg/usr/lib/atlas-hardware-manager"
  if [ "${ATLAS_INCLUDE_SIM_BUNDLE:-0}" = 1 ]; then
    sim_stage "$pkg/usr/lib/atlas-hardware-manager"
  fi
  install -D -m 0644 "$linux/atlas-hardware-manager.desktop" "$pkg/usr/share/applications/atlas-hardware-manager.desktop"
  install -D -m 0644 "$root/apps/desktop/src-tauri/icons/32x32.png" "$pkg/usr/share/icons/hicolor/32x32/apps/atlas-app.png"
  install -D -m 0644 "$root/apps/desktop/src-tauri/icons/128x128.png" "$pkg/usr/share/icons/hicolor/128x128/apps/atlas-app.png"
  install -D -m 0644 "$root/apps/desktop/src-tauri/icons/128x128@2x.png" "$pkg/usr/share/icons/hicolor/256x256@2/apps/atlas-app.png"
}

# What every package must hold, as package paths (the caller lists its package and checks each).
linux_files_wanted=(/usr/bin/atlas-app /usr/bin/atlas-helper /usr/bin/atlas /usr/lib/udev/rules.d/61-atlas-flash.rules
  /usr/lib/atlas-hardware-manager/install-kind $(sed -n 's|^[0-9a-f]\{64\}  |/usr/lib/atlas-hardware-manager/flashers/|p' "$(dirname "${BASH_SOURCE[0]}")/../flashers/SHA256SUMS")
  /usr/share/applications/atlas-hardware-manager.desktop)
