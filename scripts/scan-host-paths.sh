#!/usr/bin/env bash
# SHIPPED-PATHS: no program in a package names a path of the computer that built it (user ruling 2026-11-28).
#
#   scripts/scan-host-paths.sh PACKAGE.deb|DIR
#
# Every ELF file in the package (or under DIR) is read for the builder's paths: its home ($HOME), the CARGO_HOME
# and RUSTUP_HOME it built with, the toolchain's sysroot, the checkout, the target directory, and any user's
# .cargo or .rustup directory (/home/<user>/, /Users/<user>/, /root/). Each hit is printed with the file and the text around it; any hit fails. The paths the
# release builds write instead (/cargo for CARGO_HOME, scripts/shipped-paths.sh; /rustc/<commit> for the
# standard library) are not the builder's. scripts/deb-fast.sh runs this on every package it makes.
set -uo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
what=${1:?a .deb or a directory}

work=""
trap '[ -z "$work" ] || rm -rf -- "$work"' EXIT
if [ -f "$what" ]; then
  work=$(mktemp -d)
  dpkg-deb -x "$what" "$work/pkg" || { echo "scan-host-paths: $what could not be unpacked" >&2; exit 1; }
  dir=$work/pkg
elif [ -d "$what" ]; then
  dir=$what
else
  echo "scan-host-paths: no package or directory at $what" >&2; exit 2
fi

abs() { case $1 in /*) printf '%s\n' "$1" ;; *) printf '%s\n' "$PWD/$1" ;; esac; }
needles=()
add() { [ -n "$1" ] && [ "${#1}" -gt 4 ] && needles+=("$(abs "$1")"); }
add "${HOME:-}"
add "${CARGO_HOME:-${HOME:-}/.cargo}"
add "${RUSTUP_HOME:-${HOME:-}/.rustup}"
add "$(rustc --print sysroot 2>/dev/null)"
add "$root"
add "${CARGO_TARGET_DIR:-$root/target}"
# Any user's cargo or rustup home, whoever built it. (A bare /home/ is not enough: the app names /home among the
# mount points it reads, and the strings run it into its neighbours, "/boot/home/sys/block...".)
pattern='(/home/[A-Za-z0-9._-]+|/Users/[A-Za-z0-9._-]+|/root)/\.(cargo|rustup)/'

fixed=()
for n in "${needles[@]}"; do fixed+=(-e "$n"); done
files=0 hits=0
while IFS= read -r -d '' file; do
  [ "$(head -c 4 "$file" | od -An -c | tr -d ' ')" = '177ELF' ] || continue
  files=$((files + 1))
  rel=${file#"$dir"/}
  text=$(strings -a -n 6 "$file")
  found=$( { printf '%s\n' "$text" | grep -F "${fixed[@]}"; printf '%s\n' "$text" | grep -E -- "$pattern"; } | sort -u)
  if [ -n "$found" ]; then
    n=$(printf '%s\n' "$found" | wc -l)
    hits=$((hits + n))
    echo "scan-host-paths: $rel holds $n host path string(s):" >&2
    printf '%s\n' "$found" | head -10 | cut -c1-200 | sed 's/^/    /' >&2
  fi
done < <(find "$dir" -type f -print0)

[ "$files" -gt 0 ] || { echo "scan-host-paths: no program in $what: nothing was scanned" >&2; exit 1; }
if [ "$hits" -gt 0 ]; then
  echo "scan-host-paths: $hits host path string(s) in $files program(s) of $what" >&2
  exit 1
fi
echo "scan-host-paths: $files program(s) in $(basename "$what"), 0 host paths"
