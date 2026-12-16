#!/usr/bin/env bash
# A Linux .rpm of the desktop app, fast: the .rpm twin of scripts/deb-fast.sh, with the same build and the same
# package layout (scripts/linux-files.sh). scripts/bundle.sh calls it with --release for its .rpm.
#
#   scripts/rpm-fast.sh              build, package, check, print the package, its size and its sha256
#   scripts/rpm-fast.sh --release    the same with the full release profile (slow, smaller)
#   scripts/rpm-fast.sh --no-build   package what the target directory already holds
#
# The package is put together with rpmbuild from the staged root: no bundler step, no debuginfo package, and no
# rpm post-processing of the programs (they are packaged as cargo built them). Its %post is
# apps/desktop/src-tauri/bundle/linux/postinst (udev reloads the rule and applies it to what is plugged in).
# Installing the package is the one step that needs root; `atlas flash` itself then needs none.
#
# The package links against THIS computer's WebKitGTK and glibc: it installs on the same distribution family and
# release as it was built on (or newer). The version is the workspace rule's (scripts/version-rule.sh); a dev
# version <release>-dev.<count>+<commit> is packaged as Version <release>, Release 0.dev.<count>+<commit>, below
# its release (checked with rpm's own ordering before the build).
#
# Output: RPM_OUT (default <target>/rpm). Needs: cargo, bun, rpmbuild.
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root"

profile=fast build=1
for a in "$@"; do
  case $a in
    --release) profile=release ;;
    --no-build) build=0 ;;
    -h|--help) sed -n '2,18p' "$0"; exit 0 ;;
    *) echo "rpm-fast: unknown argument $a" >&2; exit 2 ;;
  esac
done
command -v rpmbuild >/dev/null || { echo "rpm-fast: needs rpmbuild (the rpm-build package)" >&2; exit 1; }

# shellcheck source=scripts/version-rule.sh
source scripts/version-rule.sh
version=${ATLAS_VERSION:-$(atlas_version "$root")} || exit 1
# rpm orders Version, then Release. A release is <release>-1; a dev build keeps the release as its Version and puts
# its dev part in Release as 0.<dev part>, so it sorts below that release and above older dev builds, and in the
# same place as the dev rpms Tauri's bundler made before (2026.1.0-0.dev.576+fdcb87da is one).
case $version in
  *-*) rpm_version=${version%%-*} rpm_release=0.${version#*-} ;;
  *) rpm_version=$version rpm_release=1 ;;
esac
evr=$rpm_version-$rpm_release
order() { rpm --eval "%{lua: print(rpm.vercmp(\"$1\", \"$2\"))}"; }
# Checked before anything is built: a prerelease/dev package sorts below its release and above its floor.
if [ "$rpm_release" != 1 ]; then
  [ "$(order "$evr" "$rpm_version-1")" = -1 ] || { echo "rpm-fast: $evr does not sort below the release $rpm_version-1" >&2; exit 1; }
  case $rpm_release in
    0.dev.*)
      [ "$(order "$evr" "$rpm_version-0.dev.0")" = 1 ] || { echo "rpm-fast: $evr does not sort above $rpm_version-0.dev.0" >&2; exit 1; }
      ;;
    *)
      [ "$(order "$evr" "$rpm_version-0")" = 1 ] || { echo "rpm-fast: $evr does not sort above $rpm_version-0" >&2; exit 1; }
      ;;
  esac
fi
arch=$(uname -m)

target=${CARGO_TARGET_DIR:-$root/target}
case $target in /*) ;; *) target=$root/$target ;; esac
out=${RPM_OUT:-$target/rpm}
start=$SECONDS

# shellcheck source=scripts/linux-files.sh
source scripts/linux-files.sh
[ "$build" -eq 0 ] || linux_build "$profile" "$version" rpm-fast
linux_built "$target" rpm-fast

stage=$(mktemp -d "$target/rpm-stage.XXXXXX")
trap 'rm -rf "${stage:?}"' EXIT
pkg=$stage/root
linux_files_stage "$pkg" "$target" rpm
installed_kb=$(du -sk "$pkg/usr" | cut -f1)
# No path of this computer in any program the package carries (SHIPPED-PATHS). The staged root is what the package
# holds: rpmbuild is told not to touch the programs.
scripts/scan-host-paths.sh "$pkg" || { echo "rpm-fast: the staged package held a host path: not made" >&2; exit 1; }

# Every staged file, listed for %files; the directories Atlas owns are listed as directories.
files=$( (cd "$pkg" && find . -type f -printf '/%P\n' | sort) )
owned='%dir /usr/lib/atlas-hardware-manager'
cat > "$stage/atlas-hardware-manager.spec" <<SPEC
%global debug_package %{nil}
%global __os_install_post %{nil}
%global __strip /bin/true
Name: atlas-hardware-manager
Version: $rpm_version
Release: $rpm_release
Summary: Find, flash, update and watch your boards
License: MIT
URL: https://github.com/Prometheus-Dynamics/Atlas-Hardware-Manager
Requires: webkit2gtk4.1, gtk3, polkit

%description
Atlas Hardware Manager finds every board on your computer and your robot,
flashes it, updates it and manages its slots, and gets you in when it is broken.

%install
cp -a "$pkg/." "%{buildroot}/"

%post
$(cat apps/desktop/src-tauri/bundle/linux/postinst)

%files
$owned
$files
SPEC

mkdir -p "$out"
env -u 'BASH_FUNC_module%%' -u 'BASH_FUNC_ml%%' -u 'BASH_FUNC__module_raw%%' \
  rpmbuild --quiet -bb "$stage/atlas-hardware-manager.spec" \
    --define "_topdir $stage/rpmbuild" --define "_rpmdir $stage/out" --define "_build_id_links none" >/dev/null
made=$(find "$stage/out" -name '*.rpm' -type f)
[ "$(wc -l <<<"$made")" -eq 1 ] && [ -n "$made" ] || { echo "rpm-fast: rpmbuild made no single package: $made" >&2; exit 1; }
rpm=$out/$(basename "$made")
mv -f -- "$made" "$rpm"

# The package as built, read back: what a person installing it gets.
listing=$(rpm -qlp "$rpm")
for want in "${linux_files_wanted[@]}"; do
  grep -qx -- "$want" <<<"$listing" || { echo "rpm-fast: $want is missing from $rpm" >&2; exit 1; }
done
if grep -q 'ui-bridge' <<<"$listing"; then
  echo "rpm-fast: the UI bridge is in $rpm" >&2; exit 1
fi
rpm -qp --scripts "$rpm" | grep -q 'udevadm control --reload-rules' || { echo "rpm-fast: $rpm has no %post reloading udev" >&2; exit 1; }
size() { stat -c %s "$1" | awk '{ printf "%.1f MB", $1 / 1e6 }'; }
echo "rpm-fast: $rpm"
echo "rpm-fast: sha256 $(sha256sum "$rpm" | cut -d' ' -f1)"
echo "rpm-fast: version $evr, $(size "$rpm") packed, $(awk -v k="$installed_kb" 'BEGIN { printf "%.1f MB", k / 1024 }') installed (atlas-app $(size "$target/release/atlas-app"), atlas-helper $(size "$target/release/atlas-helper"), atlas $(size "$target/release/atlas")), $((SECONDS - start)) s"
echo "rpm-fast: install with: sudo dnf install $rpm"
