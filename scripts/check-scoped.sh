#!/usr/bin/env bash
# The inner loop: only the checks a change can affect, each one a gate command (scripts/gate.sh) narrowed to the
# changed crates. The full gate (scripts/gate.sh) is the whole check.
#
# Usage:
#   scripts/check-scoped.sh            the changes against origin/next (committed, staged, unstaged and untracked)
#   scripts/check-scoped.sh BASE       the changes against BASE instead
#   scripts/check-scoped.sh --dry-run  print what would run, run nothing
#
# What a change selects (everything else is left to the full gate):
#   a crate's files          the gate's clippy and doctests (workspace-wide: cargo rebuilds only what changed and its
#                            dependents, with the gate's own features), and the tests of that crate and of every
#                            workspace crate that depends on it, directly or not (a nextest package filter; where nextest
#                            is absent, cargo test runs them all).
#   Cargo.toml, Cargo.lock,  every crate (a workspace-wide input).
#   rust-toolchain.toml
#   any .rs file             cargo fmt --all --check (the gate's step; it takes about a second).
#   helios (the recipes' pin) every crate: the catalog and the files built in from the recipes move with it.
#   scripts/                 nothing scoped: the script says to run the full gate (a check itself changed).
# Left to the full gate: the portable classification, the grep guards and the UI gate.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

dry=0 base=origin/next
for a in "$@"; do
  case $a in
    --dry-run) dry=1 ;;
    -h|--help) sed -n '2,20p' "$0"; exit 0 ;;
    *) base=$a ;;
  esac
done

# The default scratch root is beside the work tree, not in it: a test that needs a directory outside any repository
# (atlas-next bench_key) takes TMPDIR as that directory.
scratch_root=${ATLAS_SCRATCH_ROOT:-$(git rev-parse --show-toplevel).scratch}
mkdir -p "$scratch_root"
export TMPDIR
TMPDIR=$(mktemp -d "$scratch_root/scoped-XXXXXX")
trap 'rm -rf "$TMPDIR"' EXIT

mb=$(git merge-base "$base" HEAD)
changed=$( { git diff --name-only "$mb"; git diff --name-only --cached; git ls-files --others --exclude-standard; } | sort -u)
if [[ -z $changed ]]; then
  echo "check-scoped: no changes against $base"
  exit 0
fi

if grep -q '^scripts/' <<<"$changed"; then
  echo "check-scoped: scripts/ changed (a check itself): run the full gate, scripts/gate.sh" >&2
  exit 2
fi

# The crates: each changed file belongs to the workspace crate whose directory holds it; the selection is those crates
# and every workspace crate that depends on one of them (reverse dependencies, transitively), from cargo metadata.
crates=$(cargo metadata --format-version 1 --locked --offline --no-deps | python3 -I scripts/scoped-crates.py "$changed")

# Two lanes: cargo, and the names at the pin. They run side by side, each logged apart, printed in this order.
cargo_lane=() names_lane=()
if grep -q '\.rs$' <<<"$changed"; then cargo_lane+=("cargo fmt --all --check"); fi
if [[ -n $crates ]]; then
  # The build stays workspace-wide, as the gate's: selecting crates with -p changes feature unification and rebuilds
  # dependencies the gate already built (measured: 55 crates compiled for a one-line change). cargo rebuilds only the
  # changed crates and their dependents either way; what is narrowed is which tests run.
  cargo_lane+=("cargo clippy --locked --workspace --all-targets -- -D warnings")
  if cargo nextest --version >/dev/null 2>&1; then
    filter=$(sed 's/.*/package(&)/' <<<"$crates" | paste -sd'|' -)
    cargo_lane+=("cargo nextest run --locked --workspace --no-fail-fast --no-tests=pass -E $filter")
  else
    cargo_lane+=("cargo test --locked --workspace")
  fi
  cargo_lane+=("cargo test --locked --workspace --doc")
fi
# The board names at the pin (docs/pin-move-checklist.md): a whole-tree read, cheap, run for any change.
names_lane+=("scripts/check-board-names.sh")

echo "check-scoped: $(wc -l <<<"$changed") changed file(s) against $base; the full gate still runs before landing"
[[ -n $crates ]] && echo "  tests of: $(paste -sd' ' - <<<"$crates")"
for c in "${cargo_lane[@]+"${cargo_lane[@]}"}" "${names_lane[@]}"; do
  echo "  $c"
done
[[ $dry -eq 1 ]] && exit 0

run_lane() {  # <command>...: each in order, stopping at the first failure
  local c start
  for c in "$@"; do
    echo "==> $c"
    start=$SECONDS
    # shellcheck disable=SC2086  # each command line is its own words, built above
    $c || return $?
    echo "    $((SECONDS - start)) s"
  done
}
pids=() logs=()
for lane in cargo names; do
  declare -n cmds=${lane}_lane
  [[ ${#cmds[@]} -gt 0 ]] || continue
  logs+=("$TMPDIR/$lane.log")
  ( run_lane "${cmds[@]}" ) >"$TMPDIR/$lane.log" 2>&1 &
  pids+=("$!")
done
rc=0 rcs=()
for i in "${!pids[@]}"; do r=0; wait "${pids[$i]}" || r=$?; rcs+=("$r"); done
for i in "${!pids[@]}"; do
  cat "${logs[$i]}"
  [[ ${rcs[$i]} -eq 0 ]] || { echo "check-scoped: FAILED in $(basename "${logs[$i]}" .log) (exit ${rcs[$i]})" >&2; rc=1; }
done
[[ $rc -eq 0 ]] && echo "check-scoped: passed (scoped; run scripts/gate.sh before landing)"
exit $rc
