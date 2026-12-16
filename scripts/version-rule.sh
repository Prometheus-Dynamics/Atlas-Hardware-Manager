# The version of an Atlas build: THE ONE RULE'S ONE PLACE. Sourced (not run) by scripts/deb-fast.sh,
# scripts/rpm-fast.sh and scripts/bundle.sh; the app's build script follows the same rule.
#
#   version  the build's own: <release>-dev.<commit count>+<commit>: count = `git rev-list --count HEAD`, commit =
#            `git rev-parse --short=8 HEAD`, release = Cargo.toml's [workspace.metadata.atlas] release.
#            A tree with tracked changes is refused, naming the changed paths: its commit would not be what the
#            build holds (a WIP commit is the way).

atlas_version() {  # <repo dir> -> the Atlas dev version of its HEAD (prints it; non-zero with a reason on stderr)
  local root=$1 release count commit
  local changed
  changed=$(git -C "$root" status --porcelain --untracked-files=no 2>/dev/null | cut -c4- | tr '\n' ' ')
  if [[ -n $changed ]]; then
    echo "version-rule: $root has uncommitted changes in: ${changed% }. The version names a commit, and these are not in it: commit first (a WIP commit is fine)" >&2
    return 1
  fi
  release=$(sed -n '/^\[workspace.metadata.atlas\]/,/^\[/s/^release *= *"\(.*\)"/\1/p' "$root/Cargo.toml")
  if [[ -z $release ]]; then
    echo "version-rule: $root/Cargo.toml has no [workspace.metadata.atlas] release" >&2
    return 1
  fi
  if ! count=$(git -C "$root" rev-list --count HEAD) || ! commit=$(git -C "$root" rev-parse --short=8 HEAD); then
    echo "version-rule: $root is not a git checkout: no commit count or commit to version it with" >&2
    return 1
  fi
  printf '%s-dev.%s+%s\n' "$release" "$count" "$commit"
}

# Windows Installer (MSI / WiX) ProductVersion must be numeric X.Y.Z with major <= 255, minor <= 255, build <= 65535,
# and no alphabetic prerelease tags. Maps full Atlas versions (e.g. 2026.1.0-dev.2244+sha, 2027.0.0-beta.1, 2027.0.0)
# monotonically so MajorUpgrade orders dev < alpha < beta < rc < final cleanly while ATLAS_VERSION stays full SemVer.
msi_version_for() {
  local raw=${1#v}
  local core=${raw%%[-+]*}
  local rest=""
  case $raw in
    *-*) rest=${raw#*-}; rest=${rest%%+*} ;;
  esac
  local major minor patch
  IFS=. read -r major minor patch <<< "$core"
  major=${major:-0}; minor=${minor:-0}; patch=${patch:-0}
  local msi_major=$major
  if [ "$msi_major" -ge 2000 ]; then
    msi_major=$((msi_major - 2000))
  fi
  if [ "$msi_major" -lt 0 ] || [ "$msi_major" -gt 255 ] || [ "$minor" -lt 0 ] || [ "$minor" -gt 255 ]; then
    echo "version-rule: msi_version_for($raw): major/minor out of Windows MSI 0..255 range" >&2
    return 1
  fi
  local base=$((patch * 1000))
  local offset=999
  if [ -n "$rest" ]; then
    case $rest in
      rc.*)
        local n=${rest#rc.}; n=${n%%[^0-9]*}; n=${n:-0}
        offset=$((900 + n))
        [ "$offset" -gt 998 ] && offset=998
        ;;
      beta.*)
        local n=${rest#beta.}; n=${n%%[^0-9]*}; n=${n:-0}
        offset=$((700 + n))
        [ "$offset" -gt 899 ] && offset=899
        ;;
      alpha.*)
        local n=${rest#alpha.}; n=${n%%[^0-9]*}; n=${n:-0}
        offset=$((500 + n))
        [ "$offset" -gt 699 ] && offset=699
        ;;
      dev.*)
        local n=${rest#dev.}; n=${n%%[^0-9]*}; n=${n:-0}
        local step=$((n / 10))
        [ "$step" -gt 498 ] && step=498
        offset=$((1 + step))
        ;;
      *)
        offset=1
        ;;
    esac
  fi
  local msi_build=$((base + offset))
  if [ "$msi_build" -gt 65535 ]; then
    echo "version-rule: msi_version_for($raw): build $msi_build exceeds Windows MSI 65535 limit" >&2
    return 1
  fi
  printf '%d.%d.%d\n' "$msi_major" "$minor" "$msi_build"
}
