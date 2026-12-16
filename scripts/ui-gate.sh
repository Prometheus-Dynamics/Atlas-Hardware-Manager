#!/usr/bin/env bash
# The app's own checks (F2). The gate runs this (scripts/gate.sh, "ui gate").
#
#   scripts/ui-gate.sh                 every check below
#   scripts/ui-gate.sh --screens DIR   the same, and a picture of every screen and of its mockup
#                                      into DIR, light and dark, for comparing side by side
#   scripts/ui-gate.sh -- ARGS         ARGS go to playwright (for one test: -- -g "name"), as given: the
#                                      tests judged by drawn frames are not set apart
#   scripts/ui-gate.sh --frames        only the click tests judged by drawn-frame timing (tag @frames),
#                                      on the bridge and UI the last full run built: one worker, nothing
#                                      else of this script beside them (the gate runs this after its lanes)
#
# What it checks:
#   1. Every Tauri command is async: a plain `#[tauri::command] fn` runs on the thread that draws
#      the window, so one slow call would freeze the app.
#   2. The app's stylesheet is the design language's: apps/desktop/src/styles/atlas.css is
#      docs/mockups/atlas.css, byte for byte. What the app adds is in app.css, and names no colour.
#   3. The UI's models are in their packed form (scripts/slim-glb.py --check), and the UI
#      builds (its size is printed) and type-checks.
#   4. The app's Rust side passes clippy and its tests with the simulated devices (feature `sim`,
#      which the workspace steps leave off).
#   5. The click tests: the built UI in headless Chromium against the UI bridge, which is the real
#      core with the simulated devices. Real pointer clicks; no function is called from a test
#      except to change the simulated world (unplug a board). The tests judged by drawn-frame timing
#      (tag @frames) run apart, last, one at a time: frame smoothness is not judged beside other browsers
#      (coordinator, 2026-12-09: single runs passed 5 of 5, four at once failed 3 of 8).
#
# Needs: bun, and Playwright's headless Chromium (fetched once into PLAYWRIGHT_BROWSERS_PATH,
# default <target>/ms-playwright; `--no-fetch` fails instead of fetching).
set -euo pipefail
# Each stage says when it starts, in seconds since the gate did, so a slow stage is seen in the log.
stage() { echo "==> ui gate: $* (+$SECONDS s)"; }
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root"
# Its browsers start under no bus that would take the desktop's mounts with it when it ends.
scripts/session-check.sh
# The result cache and the data key (scripts/gate-lib.sh): the click run and the Rust side's tests are skipped when
# what they run is what passed (scripts/bin-key.py).
# shellcheck source=scripts/gate-lib.sh
. scripts/gate-lib.sh

screens="" fetch=1 pw_args=() frames_only=""
while [ $# -gt 0 ]; do
  case $1 in
    --screens) screens=$(mkdir -p "$2" && cd "$2" && pwd); shift 2 ;;
    --no-fetch) fetch=0; shift ;;
    --frames) frames_only=1; shift ;;
    --) shift; pw_args=("$@"); break ;;
    -h|--help) sed -n '2,30p' "$0"; exit 0 ;;
    *) echo "ui-gate: unknown argument $1" >&2; exit 2 ;;
  esac
done

app=apps/desktop
tauri_src=$app/src-tauri/src
target=${CARGO_TARGET_DIR:-$root/target}
case $target in /*) ;; *) target=$root/$target ;; esac

# The click tests' verdicts depend on wall-clock time (drawn frames, a live feed), so on the shared host they run in its
# timed slice: `RUN_TIMED=1 run.sh` (coordinator, 2026-12-09) gives them their own CPU weight above the builds', one
# such run at a time across the repos. A compile never runs there, so the clicks start once the bridge is built rather
# than beside its build. ATLAS_E2E_TIMED is the command they run under: by default the host's run.sh in its atlas tree
# when this is that tree, else nothing (CI, another machine: they start at once, as before). Empty turns it off.
timed_runner=/mnt/nvme-wd/coordinator/bin/run.sh
timed_default=""
if [ -x "$timed_runner" ] && [ "$root" = /mnt/nvme-wd/agy/wt/atlas ]; then
  timed_default="env RUN_TIMED=1 $timed_runner atlas"
fi
e2e_timed=${ATLAS_E2E_TIMED-$timed_default}
# Timed on the bench host, the pages draw on its GPU through the render node (ATLAS_E2E_GPU=1, offscreen, no display or
# bus; coordinator, 2026-12-09): software drawing took 4-5 cores of a loaded PC. A run may set it to 0, and then the
# software path runs with fewer workers, so the slice is not shared by more software-drawn 3D views than it can hold.
if [ -z "${ATLAS_E2E_GPU+set}" ] && [ -n "$timed_default" ] && [ "$e2e_timed" = "$timed_default" ] \
  && compgen -G '/dev/dri/renderD*' >/dev/null; then
  export ATLAS_E2E_GPU=1
fi
if [ -n "$e2e_timed" ] && [ "${ATLAS_E2E_GPU:-0}" != 1 ] && [ -z "${ATLAS_E2E_WORKERS:-}" ]; then
  export ATLAS_E2E_WORKERS=2
fi
# The click tests reach nothing of the desktop: no display, no compositor socket, no session bus. Taken away after the
# timed runner (it asks systemd for the slice over the bus) and before Playwright; e2e/conditions.ts checks each process.
no_desktop=(env -u DISPLAY -u WAYLAND_DISPLAY DBUS_SESSION_BUS_ADDRESS=disabled:)
export PLAYWRIGHT_BROWSERS_PATH=${PLAYWRIGHT_BROWSERS_PATH:-$target/ms-playwright}
export ATLAS_UI_BRIDGE=$target/ui-bridge/atlas-ui-bridge
export ATLAS_UI_BRIDGE_READY=$target/ui-bridge/ready

# The click tests judged by drawn-frame timing (@frames): alone, one worker, timed. Keyed as the main click run is (its
# key, kept beside the bridge by the run that built it), so a pass with the same bridge, UI and specs is not run again.
frames_key_file=$target/ui-frames.key
run_frames() {
  local key
  key=$(cat "$frames_key_file" 2>/dev/null || true)
  if [ -n "$key" ] && gate_known frames "$key"; then
    echo "    the frame tests' bridge, UI and specs are those of a passing run ($key): not run"
    return 0
  fi
  if [ ! -x "$ATLAS_UI_BRIDGE" ] || [ ! -f "$ATLAS_UI_BRIDGE_READY" ]; then
    echo "ui-gate --frames: no bridge built by a full run at $ATLAS_UI_BRIDGE: run scripts/ui-gate.sh first" >&2
    return 1
  fi
  stage "the click tests judged by drawn frames: alone, one worker${e2e_timed:+, timed}"
  # shellcheck disable=SC2086 # the runner is a command line
  if ! (cd "$app" && ATLAS_E2E_OUT=$target/ui-gate-frames $e2e_timed "${no_desktop[@]}" \
    node node_modules/@playwright/test/cli.js test -c e2e/playwright.config.ts --grep @frames --workers 1); then
    echo "ui-gate: the click tests judged by drawn frames failed (above)" >&2
    return 1
  fi
  [ -z "$key" ] || gate_mark frames "$key"
}
if [ -n "$frames_only" ]; then
  run_frames
  exit
fi

stage "every Tauri command is async"
# The line after each #[tauri::command] must not be a plain `fn`. grep exits 1 for no match (the
# pass), 0 for a match (a failure) and 2 for an error (also a failure: the check did not run).
commands=$(grep -rn -A1 --include='*.rs' '#\[tauri::command' "$tauri_src") || { echo "ui-gate: no Tauri command found under $tauri_src: the check has nothing to read" >&2; exit 1; }
if bad=$(grep -E -- '-[0-9]+-\s*(pub(\([a-z]+\))? )?fn ' <<<"$commands"); then
  echo "ui-gate: Tauri commands on the main thread (make them async):" >&2
  echo "$bad" >&2
  exit 1
fi

stage "the app's stylesheet is the design language's"
cmp docs/mockups/atlas.css $app/src/styles/atlas.css
if grep -nE '#[0-9a-fA-F]{3,8}\b|rgba?\(' $app/src/styles/app.css; then
  echo "ui-gate: app.css names a colour; colours are tokens in atlas.css" >&2
  exit 1
fi

stage "the UI's models are packed"
# The web build is also stored in a board's flash: a model ships meshopt-compressed, without loss (scripts/slim-glb.py
# says how it is made; scripts/slim-glb.mjs packs it).
for model in $app/public/models/*.glb; do
  [ -e "$model" ] || continue
  python3 scripts/slim-glb.py --check "$model"
done

stage "the UI builds and type-checks"
# The build goes to a scratch directory first and only files whose bytes changed are copied into
# dist/, so an unchanged UI leaves dist/ untouched: the app crate embeds dist/, and a rewritten
# dist/ with new mtimes recompiled it in each of the three cargo steps below.
(cd $app && bun install --frozen-lockfile >/dev/null)
# The build and the type-check read only the UI's own sources, so each is skipped when those are
# what its last pass had: a change to the Rust side alone rebuilt the UI on every run, on the
# clicks' path (2026-11-27: the build stage 36 s at load 152-186, 1.2 s at load 60).
ui_key() {  # <path...> under apps/desktop: the key of those files, of bun and of the VITE_ variables
  (cd $app && { bun --version; env | grep '^VITE_' | sort || true; git ls-files -co --exclude-standard -z -- "$@" | sort -z | xargs -0 -r sha256sum; } | sha256sum | cut -c1-32)
}
# Everything vite reads: the lockfile (bun install is frozen to it), the page, the package, the
# sources, the configs, and the files vite would pick up if they were there (public/, .env*,
# a PostCSS config). The UI reads only VITE_ variables from the environment (VITE_ATLAS_MODE, and the
# build switches in vite.config.ts); they are in the key, so a build made with a switch set is not kept
# for one without.
ui_sources=(bun.lock index.html package.json src svelte.config.js tsconfig.json vite.config.ts public '.env*'
  'postcss.config.*')
build_key=$(ui_key "${ui_sources[@]}")
check_key=$(ui_key "${ui_sources[@]}" e2e)
built=$target/ui-dist
if [ -f "$built/index.html" ] && [ "$(cat "$target/ui-dist.key" 2>/dev/null)" = "$build_key" ]; then
  echo "    the UI's sources are those of its last build: kept ($build_key)"
else
  rm -f "${target:?}/ui-dist.key"
  # Only the build's size line is shown (vite.config.ts), so a jump in what the UI weighs is in the log.
  (cd $app && bun run build --outDir "$built" --emptyOutDir) | sed -n 's/^.* size: /    built UI size: /p'
  [ -f "$built/index.html" ] || { echo "ui-gate: the UI build wrote no index.html into $built" >&2; exit 1; }
  echo "$build_key" >"$target/ui-dist.key"
fi
mkdir -p $app/dist
rsync -r --checksum --delete "$built/" "$app/dist/"
# Two things run beside the steps after them, each in its own process group: the type-check
# (UI sources only), and the app's Rust side with the simulated devices (clippy, then its tests).
# The click tests need only the built UI and the bridge binary, so they do not wait for the
# type-check. A failing step ends the gate; the groups still running go with it (by their recorded PIDs).
bg_pids=()
trap 'for p in "${bg_pids[@]}"; do kill -TERM -- "-$p" 2>/dev/null || true; done' EXIT
check_log=$target/ui-check.log
check_pid=
if [ "$(cat "$target/ui-check.pass" 2>/dev/null)" = "$check_key" ]; then
  echo "    the type-check's sources are those of its last pass: kept ($check_key)"
else
  rm -f "${target:?}/ui-check.pass"
  setsid bash -c 'cd "$1" && exec bun run check' ui-check "$app" >"$check_log" 2>&1 &
  check_pid=$!
  bg_pids+=("$check_pid")
fi

# The click tests start before the bridge is built: Playwright's start, its workers and Chromium
# (7-8 s at load ~110) overlap the bridge's build and link, and each test's bridge waits for the
# file $ATLAS_UI_BRIDGE_READY, which is written only once this run's bridge is in place. The file
# is removed first, so no test ever runs a bridge from an earlier run.
stage "click tests (they start now and wait for the bridge)"
# The headless shell of the revision this Playwright runs, not any revision: a directory left by an
# older Playwright (CI restores one in target/) passed a name-only check, nothing was fetched, and
# every click test failed to launch it (2026-11-27). Playwright names the directory it wants and
# writes INSTALLATION_COMPLETE in it last.
plan=$(cd $app && node node_modules/@playwright/test/cli.js install --dry-run --only-shell chromium)
shell_dir=$(sed -n 's/^ *Install location: *\(.*\/chromium_headless_shell-[0-9][0-9]*\)$/\1/p' <<<"$plan" | head -n 1)
[ -n "$shell_dir" ] || { echo "ui-gate: Playwright named no headless Chromium directory (install --dry-run)" >&2; exit 1; }
# Where the browser came from is kept beside it when it is fetched (the source URL, the revision and the
# SHA-256 of the executable), and said on every run.
source_record=$shell_dir.atlas-source
if [ ! -f "$shell_dir/INSTALLATION_COMPLETE" ]; then
  [ "$fetch" -eq 1 ] || { echo "ui-gate: no headless Chromium at $shell_dir" >&2; exit 1; }
  (cd $app && node node_modules/@playwright/test/cli.js install --only-shell chromium)
  url=$(awk -v dir="$shell_dir" '$1 == "Install" && $3 == dir { want = 1; next } want && $1 == "Download" { print $3; exit }' <<<"$plan")
  {
    echo "revision ${shell_dir##*-}"
    echo "url ${url:-unknown}"
    echo "sha256 $(sha256sum "$shell_dir/chrome-headless-shell-linux64/chrome-headless-shell" | cut -d' ' -f1)"
    echo "fetched $(date -u +%FT%TZ)"
  } >"$source_record"
fi
if [ -f "$source_record" ]; then
  echo "    headless Chromium: $(tr '\n' ' ' <"$source_record")"
else
  echo "    headless Chromium: $shell_dir (fetched before its source was recorded)"
fi
mkdir -p "$target/ui-bridge"
rm -f "${ATLAS_UI_BRIDGE_READY:?}" "${frames_key_file:?}"
export ATLAS_E2E_OUT=$target/ui-gate
[ -z "$screens" ] || export ATLAS_SCREENS_DIR=$screens
# A full run sets the tests judged by drawn frames apart (run_frames, last); a run with arguments runs what they say.
main_args=("${pw_args[@]+"${pw_args[@]}"}")
[ ${#pw_args[@]} -gt 0 ] || main_args=(--grep-invert @frames)
pw_pid=""
# The GPU memory the click run's browsers hold, at its peak (coordinator, 2026-12-09: the cost of drawing on the GPU):
# the run's processes' DRM clients (/proc/<pid>/fdinfo, drm-memory-vram), summed once per client, every 2 s until the
# run ends; the peak is said when the click tests end.
vram_log=$target/ui-vram.txt
watch_vram() {
  rm -f "${vram_log:?}"
  python3 -I - "$1" "$vram_log" <<'PY' &
import os, re, sys, time
root, out = int(sys.argv[1]), sys.argv[2]
def tree():
    kids = {}
    for d in os.listdir("/proc"):
        if d.isdigit():
            try:
                raw = open(f"/proc/{d}/stat").read()
                kids.setdefault(int(raw[raw.rindex(")") + 2:].split()[1]), []).append(int(d))
            except OSError:
                pass
    seen, todo = [], [root]
    while todo:
        p = todo.pop()
        seen.append(p)
        todo += kids.get(p, [])
    return seen
peak, peak_at, start = 0, 0.0, time.time()
while os.path.exists(f"/proc/{root}"):
    clients = {}
    for pid in tree():
        try:
            fds = os.listdir(f"/proc/{pid}/fdinfo")
        except OSError:
            continue
        for fd in fds:
            try:
                info = open(f"/proc/{pid}/fdinfo/{fd}").read()
            except OSError:
                continue
            cid = re.search(r"^drm-client-id:\s*(\d+)", info, re.M)
            vram = re.search(r"^drm-memory-vram:\s*(\d+)\s*KiB", info, re.M)
            if cid and vram:
                clients[cid[1]] = int(vram[1])
    total = sum(clients.values())
    if total > peak:
        peak, peak_at = total, time.time() - start
        with open(out, "w") as f:
            f.write(f"{peak / 1024:.0f} MiB in {len(clients)} GPU clients, {peak_at:.0f} s into the run\n")
    time.sleep(2)
PY
  bg_pids+=("$!")
}
start_clicks() {
  # shellcheck disable=SC2086 # the runner is a command line
  setsid bash -c 'cd "$1" && shift && exec "$@"' ui-clicks "$app" $e2e_timed "${no_desktop[@]}" \
    node node_modules/@playwright/test/cli.js test -c e2e/playwright.config.ts "${main_args[@]}" &
  pw_pid=$!
  bg_pids+=("$pw_pid")
  [ "${ATLAS_E2E_GPU:-0}" != 1 ] || watch_vram "$pw_pid"
}
if [ -z "$e2e_timed" ]; then
  start_clicks
else
  echo "    the click tests run timed, once the bridge is built: $e2e_timed"
fi

stage "the UI bridge with the simulated devices"
cargo build --locked -p atlas-app --features sim --bin atlas-ui-bridge -p atlas-step --bin atlas-step
# The click tests run a copy: `cargo test` below rebuilds the package's binaries in target/debug
# while they run. It is moved into place whole, then said to be ready. The robot CAD converter goes beside it,
# where the app looks for it (robot_model.rs).
cp -f "$target/debug/atlas-step" "${ATLAS_UI_BRIDGE%/*}/atlas-step.new"
mv -f "${ATLAS_UI_BRIDGE%/*}/atlas-step.new" "${ATLAS_UI_BRIDGE%/*}/atlas-step"
cp -f "$target/debug/atlas-ui-bridge" "$ATLAS_UI_BRIDGE.new"
mv -f "$ATLAS_UI_BRIDGE.new" "$ATLAS_UI_BRIDGE"
echo "$SECONDS" >"$ATLAS_UI_BRIDGE_READY"

# The click run is keyed on what it runs: the bridge's loaded sections, the built UI's bytes, the browser's revision,
# and the data key (the specs and every other file but the Rust sources). A run that already passed with this key is
# stopped (it started before the bridge was built) and not run again. A run with arguments or pictures is never kept.
clicks_key="" clicks_known=""
if [ ${#pw_args[@]} -eq 0 ] && [ -z "$screens" ]; then
  if data_key=$(gate_data_key) \
    && clicks_key=$(python3 -I scripts/bin-key.py key "clicks ${shell_dir##*/}" "$data_key" --dir "$built" -- "$ATLAS_UI_BRIDGE" "${ATLAS_UI_BRIDGE%/*}/atlas-step"); then
    if gate_known clicks "$clicks_key"; then
      if [ -n "$pw_pid" ]; then
        kill -TERM -- "-$pw_pid" 2>/dev/null || true
        wait "$pw_pid" 2>/dev/null || true
        pw_pid=""
      fi
      clicks_known=1
      echo "    the click run's bridge, UI and specs are those of a passing run ($clicks_key): not run"
    fi
  else
    clicks_key=""
  fi
  # The frame tests run on this bridge and UI: their key is this one (run_frames).
  [ -z "$clicks_key" ] || echo "$clicks_key" >"$frames_key_file"
fi

if [ -n "$e2e_timed" ] && [ -z "$clicks_known" ]; then
  stage "the click tests, timed"
  start_clicks
fi

stage "the app's Rust side with the simulated devices (beside the click tests; log $target/ui-rust.log)"
rust_log=$target/ui-rust.log
# Its tests are keyed as the tests lane keys its programs: what the test programs load, what the package's programs
# load (the bridge test runs atlas-ui-bridge), the build scripts' output and the data key. Clippy always runs.
sim_tests() {
  local built programs=() outs=() args=() data key d
  built=$(cargo test --locked -p atlas-app --features sim --no-run --message-format json) || return
  local _line
  while IFS= read -r _line; do
    [ -n "$_line" ] && programs+=("$_line")
  done < <(python3 -I -c 'import json, sys
for line in sys.stdin:
    m = json.loads(line)
    if m.get("reason") == "compiler-artifact" and m.get("executable"):
        print(m["executable"])' <<<"$built" | sort -u)
  while IFS= read -r _line; do
    [ -n "$_line" ] && outs+=("$_line")
  done < <(python3 -I -c 'import json, sys
for line in sys.stdin:
    m = json.loads(line)
    if m.get("reason") == "build-script-executed" and m.get("out_dir"):
        print(m["out_dir"])' <<<"$built" | sort -u)
  for d in "${outs[@]}"; do args+=(--dir "$d"); done
  data=$(gate_data_key) || return
  if [ ${#programs[@]} -gt 0 ] && key=$(python3 -I scripts/bin-key.py key "sim tests" "$data" "${args[@]}" -- "${programs[@]}"); then
    if gate_known sim-tests "$key"; then
      echo "    the sim tests' ${#programs[@]} programs load what they loaded when they passed ($key): not run"
      return 0
    fi
  else
    key=""
  fi
  cargo test --locked -p atlas-app --features sim || return
  [ -z "$key" ] || gate_mark sim-tests "$key"
}
export -f sim_tests
start_rust_side() {
  stage "the app's Rust side with the simulated devices (log $target/ui-rust.log)"
  setsid bash -c '. scripts/gate-lib.sh && cargo clippy --locked -p atlas-app --features sim --all-targets -- -D warnings && sim_tests' \
    ui-rust >"$rust_log" 2>&1 &
  rust_pid=$!
  bg_pids+=("$rust_pid")
}
rust_pid=""
# On small CI runners, run the Rust sim clippy/tests after the click tests so cargo does not starve
# Chromium's frame-rate and rAF timing checks. On workstations, overlap them.
if [ "${CI:-}" != "true" ]; then
  start_rust_side
fi

if [ -n "$pw_pid" ]; then
  stage "waiting for the click tests"
  rc=0
  wait "$pw_pid" || rc=$?
  if [ "${ATLAS_E2E_GPU:-0}" = 1 ]; then
    echo "    the click run drew on the GPU; its browsers' GPU memory at the peak: $(cat "$vram_log" 2>/dev/null || echo "none seen")"
  fi
  if [ "$rc" -ne 0 ]; then
    echo "ui-gate: the click tests failed (above)" >&2
    exit 1
  fi
  [ -z "$clicks_key" ] || gate_mark clicks "$clicks_key"
fi

if [ -z "$rust_pid" ]; then
  start_rust_side
fi

# The type-check ran beside the bridge's build and the clicks: they need only the built UI, not
# its types (8 s of svelte-check no longer waits in front of them).
if [ -n "$check_pid" ]; then
  stage "waiting for the type-check"
  if ! wait "$check_pid"; then
    cat "$check_log" >&2
    echo "ui-gate: the UI does not type-check (svelte-check, above)" >&2
    exit 1
  fi
  tail -n 3 "$check_log"
  echo "$check_key" >"$target/ui-check.pass"
fi

stage "waiting for the Rust side"
if ! wait "$rust_pid"; then
  cat "$rust_log" >&2
  echo "ui-gate: the app's Rust side with the simulated devices failed (clippy or its tests, above)" >&2
  exit 1
fi
grep -E '^test result:|Finished' "$rust_log" | tail -n 4
trap - EXIT

# Last, with nothing else of this script running: the tests judged by drawn frames. Under the gate they wait for its
# other lanes too (ATLAS_E2E_FRAMES_LATER: the gate runs `ui-gate.sh --frames` once every lane has ended).
if [ ${#pw_args[@]} -eq 0 ]; then
  if [ -n "${ATLAS_E2E_FRAMES_LATER:-}" ]; then
    echo "    the click tests judged by drawn frames run after the gate's other lanes (scripts/ui-gate.sh --frames)"
  else
    run_frames || exit 1
  fi
fi
echo "ui gate passed (+$SECONDS s)"
