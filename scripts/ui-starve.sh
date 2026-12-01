#!/usr/bin/env bash
# STARVATION DIAGNOSTIC, not a measurement: the click tests on a few CPUs beside a neighbour's compile on the same
# CPUs, as on 2026-11-30 (CI run 46513956742: three board-page waits ran out while another lane compiled beside the
# UI lane). It shows whether the tests' waits hold when the app is slow because its CPUs are taken. Its timings say
# nothing about the app's speed and are never reported as one.
#
#   scripts/ui-starve.sh [--cpus LIST] [--jobs N] [--bridge DIR] [--box SECONDS] [-- PLAYWRIGHT ARGS]
#
#   --cpus LIST     the CPUs both share (taskset form, default 30-31: at four, 28-31, the starvation came and went
#                   with the rest of the computer's load, 2026-11-30)
#   --jobs N        the neighbour's compile jobs (default 8 per CPU: as many rustc as a busy runner's lanes start)
#   --bridge DIR    the bridge's directory (default: the newer of the UI gate's two, see below)
#   --box SECONDS   the neighbour's time box (default 600); it is stopped by its recorded process group either way
#   -- ARGS         to Playwright (default: the whole suite, as the UI gate runs it)
#
# Needs the bridge and the UI the UI gate built in this tree's target (scripts/ui-gate.sh): it builds neither.
# The neighbour is a cold `cargo build` of the app into a scratch target directory of its own, at nice 10, the same
# nice as the tests; the scratch directory is removed at the end. It compiles without sccache: through the cache a
# second run's "cold" build is mostly cache hits and takes almost no CPU (2026-11-30: one red run in four that way).
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root"
cpus=30-31 box=600 jobs="" built="" pw_args=()
while [ $# -gt 0 ]; do
  case $1 in
    --cpus) cpus=$2; shift 2 ;;
    --box) box=$2; shift 2 ;;
    --jobs) jobs=$2; shift 2 ;;
    --bridge) built=$2; shift 2 ;;
    --) shift; pw_args=("$@"); break ;;
    -h|--help) sed -n '2,19p' "$0"; exit 0 ;;
    *) echo "ui-starve: unknown argument $1" >&2; exit 2 ;;
  esac
done
target=${CARGO_TARGET_DIR:?run through scripts/area.sh, which sets CARGO_TARGET_DIR}
# The UI gate's bridge: in the full gate under lane-ui, from scripts/ui-gate.sh alone at the top. The newer one is
# this tree's.
if [ -z "$built" ]; then
  built=$target/ui-bridge
  [ "$target/lane-ui/ui-bridge/atlas-ui-bridge" -nt "$built/atlas-ui-bridge" ] && built=$target/lane-ui/ui-bridge
fi
bridge=$built/atlas-ui-bridge
[ -x "$bridge" ] || { echo "ui-starve: no bridge at $bridge: run the UI gate first" >&2; exit 1; }
[ -f apps/desktop/dist/index.html ] || { echo "ui-starve: no built UI in apps/desktop/dist: run the UI gate first" >&2; exit 1; }
ncpu=$(taskset -c "$cpus" nproc)
jobs=${jobs:-$((ncpu * 8))}

echo "==> STARVATION DIAGNOSTIC (not a measurement): click tests and a neighbour compile share CPUs $cpus ($ncpu)"
scratch=$(mktemp -d "$target/starve.XXXXXX")
neighbour=""
stop_neighbour() {
  if [ -n "$neighbour" ]; then
    kill -TERM -- "-$neighbour" 2>/dev/null || true
    wait "$neighbour" 2>/dev/null || true
    neighbour=""
  fi
  # A rustc the stop reached last may still write for a moment.
  local tries
  for tries in 1 2 3 4 5 6 7 8 9 10; do rm -rf "${scratch:?}" 2>/dev/null && break; sleep 1; done
}
trap stop_neighbour EXIT
# The neighbour: its own process group (setsid), so it is stopped whole by its PID.
setsid nice -n 10 taskset -c "$cpus" timeout "$box" \
  env -u RUSTC_WRAPPER -u CARGO_BUILD_RUSTC_WRAPPER CARGO_TARGET_DIR="$scratch" cargo build --locked -j "$jobs" -p atlas-app >"$scratch.log" 2>&1 &
neighbour=$!
echo "    bridge: $bridge"
echo "    neighbour: cargo build -j $jobs -p atlas-app, pid $neighbour, nice 10, CPUs $cpus, boxed to $box s"
# Let it get going before the tests start.
sleep 20
rc=0
(
  cd apps/desktop
  export ATLAS_UI_BRIDGE=$bridge ATLAS_UI_BRIDGE_READY=$built/ready
  export PLAYWRIGHT_BROWSERS_PATH=${PLAYWRIGHT_BROWSERS_PATH:-$target/ms-playwright}
  export ATLAS_E2E_OUT=$scratch-out
  exec nice -n 10 taskset -c "$cpus" node node_modules/@playwright/test/cli.js test -c e2e/playwright.config.ts "${pw_args[@]+"${pw_args[@]}"}"
) || rc=$?
echo "    neighbour still compiling at the end: $(kill -0 "$neighbour" 2>/dev/null && echo yes || echo no)," \
  "$(grep -c '^ *Compiling' "$scratch.log" || true) crates compiled, waited on a lock: $(grep -q 'Blocking waiting' "$scratch.log" && echo yes || echo no)"
stop_neighbour
rm -f "${scratch:?}.log"
# A red run keeps its failures' output (each test's bridge request log, app log and page snapshot) in one place,
# the last red run's only.
if [ "$rc" -ne 0 ]; then
  rm -rf "${target:?}/starve-failed"
  mv "${scratch:?}-out" "$target/starve-failed"
  echo "    the failures' output: $target/starve-failed"
else
  rm -rf "${scratch:?}-out"
fi
echo "==> STARVATION DIAGNOSTIC: click tests exited $rc"
exit "$rc"
