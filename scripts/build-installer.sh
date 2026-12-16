#!/usr/bin/env bash
# Local installer & CLI release archive builder for Atlas Hardware Manager.
#
#   scripts/build-installer.sh                    build all available installers for this OS + CLI archive
#   scripts/build-installer.sh --fast             fast release profile (no LTO) for quick local packaging
#   scripts/build-installer.sh --no-build         package already-built release binaries in CARGO_TARGET_DIR
#   scripts/build-installer.sh deb rpm cli        build only specific targets (deb, rpm, appimage, dmg, msi, nsis, cli)
#
# Output: INSTALLER_OUT (default <CARGO_TARGET_DIR>/installers), including SHA256SUMS.txt.
# Runs with zero sudo and checks shipped Linux binaries for host paths (scripts/scan-host-paths.sh).
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root"

profile=release
build=1
targets=()

for arg in "$@"; do
  case $arg in
    --fast) profile=fast ;;
    --release) profile=release ;;
    --no-build) build=0 ;;
    -h|--help) sed -n '2,10p' "$0"; exit 0 ;;
    deb|rpm|appimage|dmg|msi|nsis|cli|all) targets+=("$arg") ;;
    *) echo "build-installer: unknown argument: $arg" >&2; exit 2 ;;
  esac
done

# shellcheck source=scripts/version-rule.sh
source scripts/version-rule.sh
ATLAS_VERSION=${ATLAS_VERSION:-$(atlas_version "$root")} || exit 1
export ATLAS_VERSION

triple=$(rustc -vV | sed -n 's/^host: //p')
target=${CARGO_TARGET_DIR:-$root/target}
case $target in /*) ;; *) target=$root/$target ;; esac
out=${INSTALLER_OUT:-$target/installers}
mkdir -p "$out"

# Default target set based on host OS and locally installed packaging tools.
if [ ${#targets[@]} -eq 0 ] || [[ " ${targets[*]} " == *" all "* ]]; then
  targets=()
  case $triple in
    *linux*)
      command -v dpkg-deb >/dev/null 2>&1 && targets+=(deb)
      command -v rpmbuild >/dev/null 2>&1 && targets+=(rpm)
      if command -v linuxdeploy >/dev/null 2>&1 || [ -x "$HOME/.cache/tauri/linuxdeploy-x86_64.AppImage" ]; then
        targets+=(appimage)
      fi
      targets+=(cli)
      ;;
    *apple*)
      targets=(dmg cli)
      ;;
    *windows*)
      targets=(msi nsis cli)
      ;;
    *)
      echo "build-installer: unsupported host target: $triple" >&2
      exit 1
      ;;
  esac
fi

echo "==> build-installer: version=$ATLAS_VERSION host=$triple profile=$profile targets=(${targets[*]})"

made=()
built_linux=0
exe=""
case $triple in *windows*) exe=".exe" ;; esac

flag="--release"
[ "$profile" = fast ] && flag=""

for kind in "${targets[@]}"; do
  case $kind in
    deb)
      args=()
      [ -n "$flag" ] && args+=("$flag")
      if [ "$build" -eq 0 ] || [ "$built_linux" -eq 1 ]; then
        args=(--no-build)
      fi
      DEB_OUT="$out" scripts/deb-fast.sh "${args[@]}"
      built_linux=1
      deb_file=$(ls -t "$out"/*.deb | head -n 1)
      made+=("$deb_file")
      ;;
    rpm)
      args=()
      [ -n "$flag" ] && args+=("$flag")
      if [ "$build" -eq 0 ] || [ "$built_linux" -eq 1 ]; then
        args=(--no-build)
      fi
      RPM_OUT="$out" scripts/rpm-fast.sh "${args[@]}"
      built_linux=1
      rpm_file=$(ls -t "$out"/*.rpm | head -n 1)
      made+=("$rpm_file")
      ;;
    appimage|dmg)
      scripts/bundle.sh "$kind"
      ext_pat="*.AppImage"
      [ "$kind" = dmg ] && ext_pat="*.dmg"
      while IFS= read -r f; do
        [ -n "$f" ] || continue
        dest="$out/$(basename "$f")"
        cp -f "$f" "$dest"
        made+=("$dest")
      done < <(find "$target/release/bundle" -type f -name "$ext_pat" | sort)
      ;;
    msi|nsis)
      scripts/bundle.sh "$kind"
      if [ "$kind" = msi ]; then
        f=$(find "$target/release/bundle/msi" -type f -name '*.msi' | sort | tail -n 1)
        [ -n "$f" ] || { echo "build-installer: no .msi produced under $target/release/bundle/msi" >&2; exit 1; }
        dest="$out/atlas-hardware-manager-${ATLAS_VERSION}-x86_64.msi"
        cp -f "$f" "$dest"
        made+=("$dest")
      else
        f=$(find "$target/release/bundle/nsis" -type f -name '*-setup.exe' | sort | tail -n 1)
        [ -n "$f" ] || { echo "build-installer: no -setup.exe produced under $target/release/bundle/nsis" >&2; exit 1; }
        dest="$out/atlas-hardware-manager-${ATLAS_VERSION}-x86_64-setup.exe"
        cp -f "$f" "$dest"
        made+=("$dest")
      fi
      ;;
    cli)
      # shellcheck source=scripts/shipped-paths.sh
      source scripts/shipped-paths.sh
      shipped_paths_env
      if [ "$build" -eq 1 ] && [ "$built_linux" -eq 0 ]; then
        if [ "$profile" = fast ]; then
          export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 CARGO_PROFILE_RELEASE_INCREMENTAL=true
        fi
        echo "==> build-installer: atlas CLI ($profile profile)"
        ATLAS_VERSION=$ATLAS_VERSION cargo build --locked --release -p atlas-cli --bin atlas
      fi
      bin="$target/release/atlas$exe"
      [ -x "$bin" ] || { echo "build-installer: $bin not built" >&2; exit 1; }
      stage=$(mktemp -d "$target/cli-stage.XXXXXX")
      trap 'rm -rf "${stage:?}"' EXIT
      pkgdir="atlas-${ATLAS_VERSION}-${triple}"
      mkdir -p "$stage/$pkgdir"
      cp "$bin" "$stage/$pkgdir/atlas$exe"
      if [[ $triple == *linux* ]]; then
        scripts/scan-host-paths.sh "$stage/$pkgdir" || { echo "build-installer: $bin held a host path" >&2; exit 1; }
      fi
      [ -f LICENSE-MIT ] && cp LICENSE-MIT "$stage/$pkgdir/"
      [ -f README.md ] && cp README.md "$stage/$pkgdir/"
      if [[ $triple == *linux* ]] && [ -f apps/desktop/src-tauri/bundle/linux/61-atlas-flash.rules ]; then
        cp apps/desktop/src-tauri/bundle/linux/61-atlas-flash.rules "$stage/$pkgdir/"
      fi
      if [ -f "$root/flashers/SHA256SUMS" ]; then
        mkdir -p "$stage/$pkgdir/flashers"
        cp "$root/flashers/SHA256SUMS" "$stage/$pkgdir/flashers/SHA256SUMS"
        while IFS= read -r rel; do
          [ -n "$rel" ] || continue
          mkdir -p "$stage/$pkgdir/flashers/$(dirname "$rel")"
          cp "$root/flashers/$rel" "$stage/$pkgdir/flashers/$rel"
        done < <(awk '!/^#/ && NF >= 2 { print $2 }' "$root/flashers/SHA256SUMS")
      fi
      if [[ $triple == *windows* ]]; then
        archive="$out/${pkgdir}.zip"
        rm -f "$archive"
        if command -v zip >/dev/null 2>&1; then
          (cd "$stage" && zip -qr "$archive" "$pkgdir")
        elif command -v 7z >/dev/null 2>&1; then
          win_archive="$archive"
          command -v cygpath >/dev/null 2>&1 && win_archive=$(cygpath -w "$archive")
          (cd "$stage" && 7z a -tzip -bso0 -bsp0 "$win_archive" "$pkgdir")
        else
          win_archive="$archive"
          command -v cygpath >/dev/null 2>&1 && win_archive=$(cygpath -w "$archive")
          (cd "$stage" && powershell.exe -NoProfile -Command "Compress-Archive -Path '$pkgdir' -DestinationPath '$win_archive' -Force")
        fi
      else
        archive="$out/${pkgdir}.tar.gz"
        tar -C "$stage" -czf "$archive" "$pkgdir"
      fi
      rm -rf "$stage"
      trap - EXIT
      made+=("$archive")
      ;;
  esac
done

[ ${#made[@]} -gt 0 ] || { echo "build-installer: no artifacts produced" >&2; exit 1; }

# Optionally ship any staged Gaia `.simbundle` verbatim as a standalone release asset when enabled.
if [ "${ATLAS_INCLUDE_SIM_BUNDLE:-0}" = 1 ]; then
  sim_sources=()
  if [ -n "${ATLAS_SIM_BUNDLE_FILE:-}" ] && [ -f "${ATLAS_SIM_BUNDLE_FILE}" ]; then
    sim_sources+=("${ATLAS_SIM_BUNDLE_FILE}")
  fi
  if [ -d "$root/apps/desktop/src-tauri/bundle/sim" ]; then
    while IFS= read -r f; do
      [ -n "$f" ] && sim_sources+=("$f")
    done < <(find "$root/apps/desktop/src-tauri/bundle/sim" -maxdepth 1 -type f -name '*.simbundle' | sort)
  fi
  seen_sim=""
  for sf in "${sim_sources[@]}"; do
    base=$(basename "$sf")
    case "|$seen_sim|" in *"|$base|"*) continue ;; esac
    seen_sim="${seen_sim}|${base}"
    dest="$out/$base"
    cp -f "$sf" "$dest"
    made+=("$dest")
  done
fi

# Write SHA256SUMS.txt for all produced artifacts in $out.
(
  cd "$out"
  if command -v sha256sum >/dev/null 2>&1; then
    for f in "${made[@]}"; do sha256sum "$(basename "$f")"; done > SHA256SUMS.txt
  elif command -v shasum >/dev/null 2>&1; then
    for f in "${made[@]}"; do shasum -a 256 "$(basename "$f")"; done > SHA256SUMS.txt
  fi
)

size_mb() { wc -c < "$1" | awk '{ printf "%.2f MB (%d B)", $1 / 1e6, $1 }'; }
echo ""
echo "==> build-installer: complete (version $ATLAS_VERSION)"
for f in "${made[@]}"; do
  echo "  $(size_mb "$f")  $f"
done
echo "  checksums: $out/SHA256SUMS.txt"
