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
