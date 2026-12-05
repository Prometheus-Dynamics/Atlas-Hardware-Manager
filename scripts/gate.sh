#!/usr/bin/env bash
# The check every PR into next must pass. CI runs exactly this.
#
# Shape (the one-minute rule, 2026-11-24): the cheap static checks first, all at once, failing fast; then the lanes,
# all at once, each in its own target directory so none waits on another's cargo lock. A lane whose inputs did not
# change since it passed is not run again (scripts/gate-lib.sh, the result cache), and a gate whose code tree did not
# change at all since it passed is done at once. The first failing lane stops the others.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
# shellcheck source=scripts/gate-lib.sh
. scripts/gate-lib.sh
gate_build_env
gate_started=$SECONDS

# Every temp file of the gate and of the scripts it runs lands under one scratch root, never /tmp (PR G12). mktemp
# and ${TMPDIR:-/tmp} both follow TMPDIR, which is set here for every step; the directory is removed on exit.
# The default scratch root is beside the work tree, not in it: a test that needs a directory outside any repository
# (atlas-next bench_key) takes TMPDIR as that directory.
scratch_root=${ATLAS_SCRATCH_ROOT:-$(git rev-parse --show-toplevel).scratch}
mkdir -p "$scratch_root"
gate_tmp=$(mktemp -d "$scratch_root/gate-XXXXXX")
export TMPDIR=$gate_tmp

# A Unix socket path must fit sun_path: 108 bytes with the NUL on Linux, so 107 bytes of path. A test node's socket
# lives under $XDG_RUNTIME_DIR, not under TMPDIR (atlas-types::socket::node_dir): the runtime dir is short by design,
# while TMPDIR is whatever the caller gave (on CI, a long build path). The base is XDG_RUNTIME_DIR when it is set and
# leaves room, else TMPDIR (the fallback, with its own room check). The fixed worst-case suffix past the base is
# NODE_SOCKET_SUFFIX_MAX = 52 bytes ("/atlas-t-" + 16-digit hash + "-" + 10-digit pid + "-" + 4-digit counter + "/orion.sock").
# A unit test (the_suffix_constant_is_the_gate_figure) keeps the Rust constant and this figure equal.
SUN_PATH_BYTES=108
SOCKET_SUFFIX_BYTES=52
socket_room_ok() {  # <dir>: 0 when a socket path under it fits sun_path, else prints why and returns 1
  local n
  n=$(printf '%s' "$1" | wc -c)
  if (( n + SOCKET_SUFFIX_BYTES >= SUN_PATH_BYTES )); then
    echo "gate: base $1 is $n bytes; a test socket path under it needs $((n + SOCKET_SUFFIX_BYTES)) bytes, the limit is $((SUN_PATH_BYTES - 1)). Set XDG_RUNTIME_DIR or ATLAS_SCRATCH_ROOT to a shorter directory." >&2
    return 1
  fi
}
# The runtime dir is the base when it is set and leaves room; the temp dir is checked only when it is not.
if [ -n "${XDG_RUNTIME_DIR:-}" ] && socket_room_ok "$XDG_RUNTIME_DIR" >/dev/null 2>&1; then
  :
else
  socket_room_ok "$gate_tmp" || exit 1
fi

# One target directory, one worktree. A target another worktree built in is refused: cargo decides "fresh" by file
# times, so a crate built there from NEWER files is taken as up to date for this tree's OLDER (different) sources, and
# the gate then passes or fails on code that is not in this tree (2026-11-23: pr/move13 failed to compile
# atlas-board-slots against pr/p1's atlas-bundle, with CARGO_TARGET_DIR shared between the two worktrees).
target=${CARGO_TARGET_DIR:-target}
case $target in /*) ;; *) target=$PWD/$target ;; esac
export CARGO_TARGET_DIR=$target
if [ -f "$target/.atlas-worktree" ] && [ "$(cat "$target/.atlas-worktree")" != "$(pwd)" ]; then
  echo "gate: $target was built in by $(cat "$target/.atlas-worktree"), not by $(pwd): give this worktree its own target directory" >&2
  exit 1
fi
# A fresh worktree's empty target starts from a seed (scripts/cargo-seed.sh; only with ATLAS_CARGO_SEED_DIR set).
scripts/cargo-seed.sh restore
# The target records its worktree, so scripts/prune-targets.sh can tell whose cache it is.
mkdir -p "$target" && pwd > "$target/.atlas-worktree"

# The whole gate's key: nothing tested changed since a passing gate, so the gate is done (no ceremony runs).
gate_key=$(gate_tree_key gate "${GATE_CODE[@]}")
if gate_known gate "$gate_key"; then
  echo "gate: nothing tested changed since the gate passed ($(gate_known_since gate "$gate_key")): code tree $gate_key"
  echo "gate passed"
  exit 0
fi

# The gate's own CARGO_HOME (scripts/cargo-home.sh; area.sh sets ATLAS_CARGO_HOME): filled online from every committed
# lock file before any lane, then every cargo the gate runs is offline in it and never waits on another program's lock
# on ~/.cargo's package cache. Unset (CI, a developer's shell), cargo uses the caller's CARGO_HOME.
# Each cargo lane runs in its own copy of that home (GATE_LANE_HOMES/<lane>, lane_cmd): lanes sharing one home wait on
# each other's resolves for cargo's package-cache lock, even offline. The static checks before the lanes use the home.
# The shipped-paths static check builds a probe beside the portable classification's cargo metadata: its own home too.
GATE_CARGO_LANES=(devices clippy alone tests ui shipped-paths)
if [ -n "${ATLAS_CARGO_HOME:-}" ]; then
  scripts/cargo-home.sh fetch "${GATE_CARGO_LANES[@]}" || exit 1
  export CARGO_HOME=$ATLAS_CARGO_HOME GATE_LANE_HOMES=$ATLAS_CARGO_HOME.lanes
fi

# Every lane runs in the background in its own process group, with its log kept apart, and is waited for below. A lane
# that fails stops the gate: the other lanes' process groups are stopped by the PIDs recorded here (never by name)
# and the failing lane's log is printed.
declare -A lane_name=() lane_log=() lane_t0=()
lane_pids=()
stop_lanes() {
  local p
  for p in "${lane_pids[@]+"${lane_pids[@]}"}"; do kill -TERM -- "-$p" 2>/dev/null || true; done
  for p in "${lane_pids[@]+"${lane_pids[@]}"}"; do wait "$p" 2>/dev/null || true; done
}
trap 'stop_lanes; rm -rf "$gate_tmp"' EXIT
lane() {  # <name> <lane_cmd argument>: starts a lane
  local log="$gate_tmp/lane-$1.log" pid
  # The lane's last line is its CPU seconds (its own and its children's, user + system), so a cut is judged by the
  # CPU it removes (bash `times`, written to a file from the lane's own shell: in a pipe it would be a subshell's, with no children).
  setsid bash -c '. scripts/gate-lib.sh; lane_cmd "$1"; rc=$?
    times >"$TMPDIR/lane-$1.times"
    awk '"'"'NR == 2 { split($1, u, /[ms]/); split($2, s, /[ms]/); printf "    %s CPU: %.0f s\n", lane, u[1] * 60 + u[2] + s[1] * 60 + s[2] }'"'"' lane="$1" "$TMPDIR/lane-$1.times"
    exit "$rc"' lane "$1" >"$log" 2>&1 &
  pid=$!
  lane_pids+=("$pid"); lane_name[$pid]=$1; lane_log[$pid]=$log; lane_t0[$pid]=$SECONDS
}
join_lanes() {  # waits for every lane, reporting each as it ends; the first failure ends the gate
  local done_pid rc p rest
  while (( ${#lane_pids[@]} > 0 )); do
    rc=0
    wait -n -p done_pid "${lane_pids[@]}" || rc=$?
    rest=()
    for p in "${lane_pids[@]}"; do [ "$p" = "$done_pid" ] || rest+=("$p"); done
    lane_pids=("${rest[@]+"${rest[@]}"}")
    if [ "$rc" -ne 0 ]; then
      echo "==> ${lane_name[$done_pid]}: FAILED (exit $rc) after $((SECONDS - lane_t0[$done_pid])) s"
      cat "${lane_log[$done_pid]}"
      echo "gate: ${lane_name[$done_pid]} failed; the other lanes were stopped" >&2
      exit "$rc"
    fi
    echo "==> ${lane_name[$done_pid]}: passed in $((SECONDS - lane_t0[$done_pid])) s"
    cat "${lane_log[$done_pid]}"
  done
}

# A lane runs in `bash -c` without errexit, so step and cached hand on a failure themselves: a step that fails
# ends its lane with the step's code and records no pass (2026-11-24: a red click test passed g8 when they did not).
step() {
  local label="$1" start rc=0
  shift
  echo "==> $label"
  start=$SECONDS
  "$@" || rc=$?
  if [ "$rc" -ne 0 ]; then
    echo "    $label: FAILED (exit $rc) after $((SECONDS - start)) s"
    return "$rc"
  fi
  echo "    $label: $((SECONDS - start)) s"
}

# A lane that keeps its pass: run only when its inputs changed. <lane> <pathspec-array-name> <command...>
cached() {
  local name=$1 spec=$2 key
  shift 2
  local -n _cached_paths=$spec
  key=$(gate_tree_key "$name $*" "${_cached_paths[@]}")
  if gate_known "$name" "$key"; then
    echo "    $name: nothing it reads changed since it passed ($(gate_known_since "$name" "$key"))"
    return 0
  fi
  "$@" || return
  gate_mark "$name" "$key"
}

# --- The static checks: each reads a few files and takes about a second; all of them run at once, first. ---------

# Nothing that runs on a board lives here except the flasher image description
# and the SystemCore package description, which are data under devices/.
#
# no_match passes only when grep finds nothing (status 1). A match (0) fails, and so does a grep error (2): with
# `! grep` an error counted as a pass, and grep reports 2 even when it also matched, so a glob that named a missing
# directory (apps/*/src-tauri/src before the app lands) turned both checks into no-ops (G10). Only directories that
# exist are searched.
no_match() {  # <grep args...> -- <dir globs...>
  local args=() dirs=() glob d status
  while [ "$1" != "--" ]; do args+=("$1"); shift; done
  shift
  for glob in "$@"; do
    for d in $glob; do [ -d "$d" ] && dirs+=("$d"); done
  done
  [ ${#dirs[@]} -gt 0 ] || return 0
  status=0
  grep "${args[@]}" "${dirs[@]}" || status=$?
  case $status in
    1) return 0 ;;
    0) echo "    found above: not allowed here" >&2; return 1 ;;
    *) echo "    grep failed (status $status): the check did not run" >&2; return 1 ;;
  esac
}
socket_room_self_test() {
  local long short
  long=$(printf '%0.s/x' $(seq 1 40))   # 80 bytes: must be refused
  short=/mnt/ssd-samsung/atlas-next-scratch-G12/gate-abcdef   # 52 bytes: must be accepted
  socket_room_ok "$long" >/dev/null 2>&1 && { echo "gate self-test: a TMPDIR that leaves no room for a socket was accepted" >&2; return 1; }
  socket_room_ok "$short" || { echo "gate self-test: a short TMPDIR was refused" >&2; return 1; }
}
no_match_self_test() {
  local d
  d=$(mktemp -d "${TMPDIR:-/mnt/ssd-samsung/atlas-next-scratch-root}/gate-no-match.XXXXXX" 2>/dev/null) || d=$(mktemp -d)
  mkdir -p "$d/a" && echo "raze" > "$d/a/f"
  no_match -rn -i raze -- "$d/a" "$d/missing/*" >/dev/null 2>&1 && { rm -r "$d"; echo "no_match passed a match" >&2; return 1; }
  no_match -rn -i helios -- "$d/a" "$d/missing/*" || { rm -r "$d"; echo "no_match failed a clean tree" >&2; return 1; }
  rm -r "$d"
}
# A failing step fails its lane, as a lane runs it (bash -c, no errexit), and leaves no pass behind; a passing one
# passes and records its pass.
lane_failure_self_test() {
  local d out rc
  d=$(mktemp -d "${TMPDIR:-/tmp}/gate-lane-fail.XXXXXX")
  out=$(GATE_TARGET=$d bash -c '. scripts/gate-lib.sh; paths=(scripts/gate.sh); cached selftest paths step "red" false' 2>&1) && rc=0 || rc=$?
  if [ "$rc" -eq 0 ] || compgen -G "$d/.gate-pass/selftest-*" >/dev/null; then
    rm -r "${d:?}"; echo "gate self-test: a failing step passed its lane (exit $rc) or recorded a pass: $out" >&2; return 1
  fi
  GATE_TARGET=$d bash -c '. scripts/gate-lib.sh; paths=(scripts/gate.sh); cached selftest paths step "green" true' >/dev/null 2>&1 \
    && compgen -G "$d/.gate-pass/selftest-*" >/dev/null \
    || { rm -r "${d:?}"; echo "gate self-test: a passing step did not pass or recorded no pass" >&2; return 1; }
  rm -r "${d:?}"
}
# The devices lane fails when either of its checks fails, run beside each other or one after the other: stand-in
# scripts in a scratch tree, the lane's own function read from this file.
lane_keys_self_test() {
  # The files each kind of lane's key reads: a code lane holds the gate's own scripts but no data check and no tool;
  # a data lane holds every check but no tool.
  local code=() data=() listed
  . scripts/gate-lib.sh
  gate_paths code code
  gate_paths data data
  listed=$(git ls-files -co --exclude-standard -- "${code[@]}")
  grep -qx scripts/gate.sh <<<"$listed" && grep -qx scripts/ui-gate.sh <<<"$listed" && grep -qx Cargo.lock <<<"$listed" || return 1
  ! grep -qx -e scripts/area.sh -e scripts/check-devices.sh -e scripts/check-kernel-fragments.sh <<<"$listed" || return 1
  listed=$(git ls-files -co --exclude-standard -- "${data[@]}")
  grep -qx scripts/check-devices.sh <<<"$listed" && grep -qx scripts/gate.sh <<<"$listed" || return 1
  ! grep -qx -e scripts/area.sh -e scripts/deb-fast.sh <<<"$listed"
}

devices_lane_self_test() {
  local d body dv co rc want
  body=$(awk '/^step\(\) \{/,/^}/; /^devices_then_config_only\(\) \{/,/^}/' scripts/gate.sh)
  for dv in 0 1; do
    for co in 0 1; do
      d=$(mktemp -d "${TMPDIR:-/tmp}/gate-devices-lane.XXXXXX")
      mkdir "$d/scripts"
      printf '#!/bin/bash\nexit %s\n' "$dv" > "$d/scripts/check-devices.sh"
      printf '#!/bin/bash\n[ "${1:-}" = --ready ] && exit 0\nexit %s\n' "$co" > "$d/scripts/check-config-only.sh"
      chmod +x "$d/scripts/check-devices.sh" "$d/scripts/check-config-only.sh"
      rc=0; (cd "$d" && TMPDIR=$d bash -c "$body"$'\n''devices_then_config_only' >/dev/null 2>&1) || rc=$?
      rm -r "${d:?}"
      want=$(( dv || co ))
      if { [ "$want" -eq 0 ] && [ "$rc" -ne 0 ]; } || { [ "$want" -ne 0 ] && [ "$rc" -eq 0 ]; }; then
        echo "gate self-test: the devices lane gave exit $rc with descriptions exit $dv and config-only exit $co" >&2; return 1
      fi
    done
  done
}
export -f no_match socket_room_ok socket_room_self_test no_match_self_test lane_failure_self_test devices_lane_self_test lane_keys_self_test step cached
export SUN_PATH_BYTES SOCKET_SUFFIX_BYTES

static_checks() {
  local s=()
  have_crates() { compgen -G "crates/*/*/Cargo.toml" > /dev/null || compgen -G "apps/*/src-tauri/Cargo.toml" > /dev/null; }
  have_crates && s+=("format|cargo fmt --all --check")
  # The Lemnos gadget drop-in (R1d): installed exactly where the installed board file has a usb-gadget device.
  [ -f scripts/check-lemnos-gadget.py ] && s+=("lemnos gadget drop-in pairing|python3 scripts/check-lemnos-gadget.py")
  # The board-side USB network interface name (L2b): a networkd file that names the gadget's interface must name lemnos0.
  [ -f scripts/check-usb-ifname.py ] && s+=("usb gadget interface name|python3 scripts/check-usb-ifname.py")
  # The Raze's lemnos0 address (serial-hash-v1): the script's six vectors, Raze #1 (172.31.12.81/29), and its refusals.
  [ -f scripts/check-lemnos0-address.py ] && s+=("lemnos0 address (serial-hash-v1)|python3 scripts/check-lemnos0-address.py")
  # The data roots a start check insists on (orion-comm's /data/app, /data/orion...) are made by tmpfiles lines of their own.
  # Every file: health source a slot trial waits for is made at a unit's start and removed at its stop.
  if [ -f scripts/check-health-sources.py ]; then
    s+=("trial health sources made by the image|python3 -I scripts/check-health-sources.py")
    s+=("trial health sources self-test|python3 -I scripts/check-health-sources.py --self-test")
  fi
  if [ -f scripts/check-runtime-hostname.py ]; then
    s+=("images named at runtime carry no static hostname|python3 -I scripts/check-runtime-hostname.py")
    s+=("runtime hostname self-test|python3 -I scripts/check-runtime-hostname.py --self-test")
  fi
  if [ -f scripts/check-data-owners.py ]; then
    s+=("data roots made by their own tmpfiles lines|python3 -I scripts/check-data-owners.py")
    s+=("data roots self-test|python3 -I scripts/check-data-owners.py --self-test")
  fi
  if [ -f scripts/check-slots-files.py ]; then
    s+=("bridge files (every file-taking device is given its directory)|python3 -I scripts/check-slots-files.py")
    s+=("bridge files self-test|python3 -I scripts/check-slots-files.py --self-test")
  fi
  # The Raze's wired Ethernet: one network file by type, the USB gadget's link matched by none.
  if [ -f scripts/check-wired-ethernet.py ]; then
    s+=("wired ethernet (not the gadget's link)|python3 scripts/check-wired-ethernet.py")
    s+=("wired ethernet self-test|python3 scripts/check-wired-ethernet.py --self-test")
  fi
  # Every product whose networkd files ask for MulticastDNS=yes must enable systemd-resolved (PR B42).
  if [ -f scripts/check-mdns-responder.py ]; then
    s+=("mDNS responder enabled where networkd asks for mDNS|python3 -I scripts/check-mdns-responder.py")
    s+=("mDNS responder self-test|python3 -I scripts/check-mdns-responder.py --self-test")
  fi
  # Every shell script an image ships calls only commands its product lists, and the list is held to the product's
  # BusyBox config where that is a whole file (board-journal called chown on an image without it, 2026-11-23).
  if [ -f scripts/check-script-commands.py ]; then
    s+=("shipped scripts' commands|python3 -I scripts/check-script-commands.py")
    s+=("shipped scripts' commands self-test|python3 -I scripts/check-script-commands.py --self-test")
  fi
  # The board's small boot scripts (the Orion name from the serial, the journal's bind), run against made-up inputs.
  [ -f scripts/check-boot-scripts.sh ] && s+=("boot scripts|scripts/check-boot-scripts.sh")
  # Every board name and marker at the pinned revs (docs/pin-move-checklist.md, step 15).
  if [ -f scripts/check-board-names.sh ]; then
    s+=("board names at the pin|scripts/check-board-names.sh")
    s+=("board names self-test|scripts/check-board-names.sh --self-test")
  fi
  # Every product's console follows the board's security switch (PR B44; LOCK: Lemnos 46143a55 drivers/system-security/src/flow.rs:499): the getty's ExecCondition reads the view.
  if [ -f scripts/check-console-gate.py ]; then
    s+=("console follows the security view|python3 -I scripts/check-console-gate.py")
    s+=("console gate self-test|python3 -I scripts/check-console-gate.py --self-test")
  fi
  # The Raze's Orion USB link: one name in orion.conf and in the bridge's LEMNOS_ORION_LINKS, from a usb-gadget device.
  [ -f scripts/check-orion-link.py ] && s+=("orion usb link: one name on both sides|python3 scripts/check-orion-link.py")
  # The board id: one string per board (directory, Gaia name, Lemnos [board] id, bring-up family line). PR B24.
  [ -f scripts/check-board-ids.py ] && s+=("board ids agree|python3 scripts/check-board-ids.py")
  # An extending product (Gaia's `extends`) is read whole by every check above: the merge proves itself.
  [ -f scripts/product-view.py ] && s+=("product view merges as Gaia does|python3 -I scripts/product-view.py --self-test")
  # What must build on Windows and macOS (PR G9): the Orion-bound list against the graph.
  [ -x scripts/check-portable.sh ] && s+=("portable crates classification|scripts/check-portable.sh --classify")
  # SHIPPED-PATHS: the release and installer builds remap CARGO_HOME out of the programs; a probe built from two homes
  # is one program (a few seconds the first time, then cached in the target).
  [ -x scripts/shipped-paths.sh ] && s+=("shipped programs hold no CARGO_HOME path (two homes, one program)|if [ -n \"\${GATE_LANE_HOMES:-}\" ]; then export CARGO_HOME=\$GATE_LANE_HOMES/shipped-paths; fi; scripts/shipped-paths.sh check")
  [ -f scripts/bin-key.py ] && s+=("a test program's key: what it loads, and its whole bytes when it is no well-formed ELF|python3 -I scripts/bin-key.py --self-test")
  if compgen -G "crates/*/*/src" > /dev/null; then
    s+=("the socket path room check refuses a TMPDIR too long for sun_path|socket_room_self_test")
    s+=("the grep guard refuses a match even with a missing directory|no_match_self_test")
    s+=("a failing step fails its lane and records no pass|lane_failure_self_test")
    s+=("the devices lane fails when either of its checks fails|devices_lane_self_test")
    s+=("a lane's key holds the scripts it runs and not a person's tools|lane_keys_self_test")
    s+=("no build, test or app reads a script outside the code lanes' key|. scripts/gate-lib.sh && python3 -I scripts/check-script-reads.py --self-test >/dev/null && python3 -I scripts/check-script-reads.py \"\${GATE_CODE_LANE_SCRIPTS[@]}\"")
    # Names in code are allowed where they make the thing work (the app, the tools, the controller driver). The layers
    # every board goes through stay general: the core, the loaders and image formats, and the board path over Orion.
    s+=("no board or product names in the general layers (core, flash, board)|no_match -rn -i -E '\\b(raze|helios|photonvision|zero-?3e|rock-?5c|cubie|luckfox|k230d)\\b' -- 'crates/core/*/src' 'crates/flash/*/src' 'crates/board/*/src'")
    # The tests lane and the ui lane key a built test program on what it loads plus every file but the Rust sources
    # (gate_data_key): a test that read a .rs file when it ran would not run again when that file changed alone. A
    # build script reads them at build time (its outputs are keyed), and #[path] and include_str! compile them in.
    s+=("no test reads a Rust source when it runs|no_match -rnP '(?<!#\\[path = )\"[^\" ]*\\.rs\"|\"rs\"' -- 'crates/*/*/src' 'crates/*/*/tests' 'apps/*/src-tauri/src' 'apps/*/src-tauri/tests'")
    s+=("no shell-outs to ssh for board jobs|no_match -rn -E 'Command::new\\(\"(ssh|scp|sftp)\"\\)' -- 'crates/*/*/src' 'apps/*/src-tauri/src'")
  fi
  local pids=() names=() logs=() i item rc failed=0
  for i in "${!s[@]}"; do
    item=${s[$i]}
    names+=("${item%%|*}"); logs+=("$gate_tmp/static-$i.log")
    # Each check records its own seconds, so a slow one is named, not guessed.
    (t0=$EPOCHREALTIME; rc=0; bash -c "${item#*|}" || rc=$?; t1=$EPOCHREALTIME
     printf '%s\n' "$(( (${t1/./} - ${t0/./}) / 1000000 ))" >"$gate_tmp/static-$i.secs"; exit "$rc") \
      >"$gate_tmp/static-$i.log" 2>&1 &
    pids+=("$!")
  done
  for i in "${!pids[@]}"; do
    rc=0; wait "${pids[$i]}" || rc=$?
    if [ "$rc" -ne 0 ]; then
      echo "==> ${names[$i]}: FAILED (exit $rc)"; cat "${logs[$i]}"; failed=1
    else
      echo "    ${names[$i]}: ok ($(cat "$gate_tmp/static-$i.secs" 2>/dev/null || echo '?') s)"
      # A check's log is shown only when it fails, so its waits on a cargo lock are named here (the gate's own
      # CARGO_HOME is meant to leave none: scripts/cargo-home.sh).
      grep -h 'Blocking waiting for file lock' "${logs[$i]}" | while IFS= read -r line; do echo "    ${names[$i]}: ${line#"${line%%[! ]*}"}"; done
    fi
  done
  return "$failed"
}

echo "==> static checks (all at once, before any build)"
static_start=$SECONDS
static_checks || { echo "gate: a static check failed (after $((SECONDS - static_start)) s); nothing was built" >&2; exit 1; }
echo "    static checks: $((SECONDS - static_start)) s"

# --- The lanes: all at once, each cached on what it reads. --------------------------------------------------------

# The data checks read devices/ and the scripts (and their own caches), never the cargo target.
devices_then_config_only() {
  # Board files are data. The config-only build of every product (PR B32, Gaia #120): each image's Buildroot
  # configuration resolves, every fragment line takes as written, nothing is compiled. A cold GAIA_STORE fetches the
  # kernel sources (network); a warm one is offline. It needs the gaia binary and recipes check-devices.sh builds and
  # fetches: when they are already there (--ready) the two run at once, else config-only runs after. Either failing
  # fails the lane (each step's code is handed on; the function's own status is not just the last step's).
  local cfg_pid="" rc=0 cfg_rc=0
  if [ -x scripts/check-config-only.sh ] && scripts/check-config-only.sh --ready 2>/dev/null; then
    step "config-only build (every product, beside the descriptions)" scripts/check-config-only.sh >"$TMPDIR/config-only.log" 2>&1 &
    cfg_pid=$!
  fi
  if [ -x scripts/check-devices.sh ]; then
    step "device descriptions" scripts/check-devices.sh || rc=$?
  fi
  if [ -n "$cfg_pid" ]; then
    wait "$cfg_pid" || cfg_rc=$?
    [ "$rc" -ne 0 ] || rc=$cfg_rc
    cat "$TMPDIR/config-only.log"
  elif [ "$rc" -eq 0 ] && [ -x scripts/check-config-only.sh ]; then
    step "config-only build (every product)" scripts/check-config-only.sh || rc=$?
  fi
  return "$rc"
}
# Doctests: only the crates whose library has a doc example (scripts/doc-crates.py, scanned each run); rustdoc over
# the other ~40 had nothing to run and cost ~40 s.
doctests() {
  local crates args=() c
  crates=$(cargo metadata --format-version 1 --locked --offline --no-deps | python3 -I scripts/doc-crates.py) || return 1
  for c in $crates; do args+=(-p "$c"); done
  if [ ${#args[@]} -eq 0 ]; then
    echo "    doctests: no crate has a doc example; nothing to run"
    return 0
  fi
  step doctests cargo test --locked "${args[@]}" --doc
}
export -f doctests

# The tests lane runs only the test programs whose key has no pass (scripts/bin-key.py): a program's key is what it
# loads, what its package's programs load (a test can run them), every build script's output, and the data key (every
# file but the Rust sources). A change that leaves a program's loaded code and data as they were runs none of its
# tests again (an unused function: none of the 83 programs moved; 2026-11-27 probe); a change to a fixture, a script or
# Cargo.lock runs them all. The programs are built and listed first; a pass is recorded per program, and only when the
# whole run passed. A key that cannot be made (a program missing or unreadable) runs every program.
tests_by_program() {
  local listing keys data selected=() filter=() key id
  listing=$TMPDIR/nextest-list.json
  step "test programs (build and list)" bash -c 'cargo nextest list --locked --workspace --list-type binaries-only --message-format json >"$1"' list "$listing" || return
  data=$(gate_data_key) || return
  keys=$(python3 -I scripts/bin-key.py nextest "$listing" "$data") || keys=""
  local total=0
  while read -r key id; do
    [ -n "$id" ] || continue
    total=$((total + 1))
    gate_known tests-program "$key" || selected+=("$key $id")
  done <<<"$keys"
  if [ "$total" -eq 0 ]; then
    echo "    no test program could be keyed: every one runs"
    step tests cargo nextest run --locked --workspace --no-fail-fast
    return
  fi
  if [ ${#selected[@]} -eq 0 ]; then
    echo "    tests: all $total test programs load what they loaded when they passed (data $data): none runs"
    return 0
  fi
  for key in "${selected[@]}"; do
    id=${key#* }
    [ ${#filter[@]} -eq 0 ] || filter+=("|")
    filter+=("binary_id(=$id)")
  done
  if [ ${#selected[@]} -le 12 ]; then
    echo "    tests: ${#selected[@]} of $total test programs run (their loaded code or data moved): ${selected[*]#* }"
  else
    echo "    tests: ${#selected[@]} of $total test programs run (their loaded code or data moved)"
  fi
  step tests cargo nextest run --locked --workspace --no-fail-fast --no-tests=pass -E "${filter[*]}" || return
  for key in "${selected[@]}"; do gate_mark tests-program "${key%% *}"; done
}
export -f tests_by_program
export -f devices_then_config_only cached gate_tree_key gate_known gate_mark gate_known_since gate_pass_dir

# Each cargo lane builds in its own target directory under this worktree's target, so the lanes run at once instead
# of one after another behind a single cargo lock. sccache shares their compiled dependencies.
export GATE_TARGET=$target
lane_target() { printf '%s/lane-%s' "$GATE_TARGET" "$1"; }

run_cached() {  # <lane> <kind: data|code> <command...> (in a lane's subshell)
  local name=$1 kind=$2
  shift 2
  local paths
  gate_paths "$kind" paths
  cached "$name" paths "$@"
}
export -f run_cached lane_target

# The workspace for the host, then the flasher daemon for every board target it runs on (RPi/CM5/Rockchip/SystemCore
# aarch64, ARMv7/RV1126B armv7, and K230 riscv64gc). 2026-11-30: af6b2ca3 passed the gate and CI but did not compile
# for aarch64-unknown-linux-musl (musl's pthread_t is a pointer, so a shared struct was not Sync): nothing had built
# it for its own target. Checking all three pinned static musl targets needs no linker, only the targets in
# rust-toolchain.toml.
clippy_lane() {
  step clippy cargo clippy --locked --workspace --all-targets -- -D warnings &&
    step "clippy: atlas-flasher for board targets (aarch64/armv7/riscv64gc musl)" bash -c '
      set -euo pipefail
      for target in aarch64-unknown-linux-musl armv7-unknown-linux-musleabihf riscv64gc-unknown-linux-musl; do
        cargo clippy --locked -p atlas-flasher --all-targets --target "$target" -- -D warnings
      done
    '
}
export -f clippy_lane

# The relock lane: a --write-locks run that moves the products' Lemnos rev reports on the new rev
# (scripts/check-devices-relock-test.sh; it once failed a lemnos-ctl self-check falsely). It takes minutes, so it is
# selected: it runs when the change moves Lemnos (a Lemnos source line in a product's gaia.lock or in Cargo.lock) or
# touches the two scripts it tests, and is recorded "not run (no Lemnos move)" otherwise. The change is the diff from
# GATE_BASE (CI: the push's before) or else from the merge base with origin/next; with no base to diff against it runs.
relock_lane() {
  local base old moved
  base=${GATE_BASE:-$(git merge-base HEAD origin/next 2>/dev/null || true)}
  if [ -n "$base" ] && [ "$base" != 0000000000000000000000000000000000000000 ] && git cat-file -e "$base^{commit}" 2>/dev/null; then
    moved=$( { git diff "$base" HEAD -- 'devices/products/*/gaia.lock' Cargo.lock | grep -E '^[-+].*Prometheus-Dynamics/Lemnos' || true
               git diff --name-only "$base" HEAD -- scripts/check-devices.sh scripts/check-devices-relock-test.sh; } | head -n 1)
    if [ -z "$moved" ]; then
      echo "    relock: not run (no Lemnos move since ${base:0:8})"
      return 0
    fi
    echo "    relock: runs (since ${base:0:8}: ${moved:0:120})"
    old=$(git show "$base:devices/components/lemnosd/component.toml" 2>/dev/null | sed -n 's/^ref = "\([0-9a-f]\{40\}\)".*/\1/p' | head -n 1)
    [ "$old" != "$(sed -n 's/^ref = "\([0-9a-f]\{40\}\)".*/\1/p' devices/components/lemnosd/component.toml | head -n 1)" ] || old=""
  else
    echo "    relock: no base to diff against (GATE_BASE '${GATE_BASE:-}'), so it runs"
  fi
  step "relock (a --write-locks run moving Lemnos reports on the new rev)" scripts/check-devices-relock-test.sh ${old:+"$old"}
}
export -f relock_lane

lane_cmd() {  # the body of a lane, by name
  if [ -n "${GATE_LANE_HOMES:-}" ] && [ -d "$GATE_LANE_HOMES/$1" ]; then
    export CARGO_HOME=$GATE_LANE_HOMES/$1
  fi
  case $1 in
    devices) run_cached devices data devices_then_config_only ;;
    relock) if [ -x scripts/check-devices-relock-test.sh ]; then relock_lane; fi ;;
    kernel) if [ -x scripts/check-kernel-fragments.sh ]; then run_cached kernel data step "kernel fragments (the check, then its self-test)" scripts/check-kernel-fragments.sh --self-test; fi ;;
    uboot) if [ -x scripts/check-uboot-fragments.sh ]; then run_cached uboot data step "u-boot fragments (the check, then its self-test)" scripts/check-uboot-fragments.sh --self-test; fi ;;
    clippy)
      # Cargo.lock is committed. --locked fails the gate when it is stale: run `cargo update -w` and commit it.
      CARGO_TARGET_DIR=$(lane_target clippy) run_cached clippy code clippy_lane ;;
    alone)
      # The two programs, built alone. A workspace build turns on every feature some member asks for, a test-only one
      # included (atlas-board-slots' bundle-source, which its own tests enable): alone, the programs get none of them,
      # as a release build does. So a program that reaches for a test-only source fails here.
      CARGO_TARGET_DIR=$(lane_target alone) run_cached alone code step "programs alone (no test-only feature)" cargo check --locked -p atlas-next -p atlas-app ;;
    tests)
      # cargo-nextest runs every test as its own process, all binaries at once; doctests run after it. Tests that share
      # something across processes take a lock for it (atlas-sim-node::ports reserves ports by file lock).
      if cargo nextest --version >/dev/null 2>&1; then
        CARGO_TARGET_DIR=$(lane_target tests) run_cached tests code bash -c '. scripts/gate-lib.sh && tests_by_program && doctests'
      else
        CARGO_TARGET_DIR=$(lane_target tests) run_cached tests code step tests cargo test --locked --workspace
      fi ;;
    ui)
      # The app's own checks: its UI build, its Rust side with the simulated devices, and the click tests. The browser
      # stays in the worktree's target (fetched once).
      if [ -x scripts/ui-gate.sh ]; then
        PLAYWRIGHT_BROWSERS_PATH=${PLAYWRIGHT_BROWSERS_PATH:-$GATE_TARGET/ms-playwright} \
          CARGO_TARGET_DIR=$(lane_target ui) run_cached ui code step "ui gate" scripts/ui-gate.sh
      fi ;;
  esac
}
export -f lane_cmd

have_crates() { compgen -G "crates/*/*/Cargo.toml" > /dev/null || compgen -G "apps/*/src-tauri/Cargo.toml" > /dev/null; }
lane devices lane_cmd devices
lane relock lane_cmd relock
lane kernel lane_cmd kernel
lane uboot lane_cmd uboot
if have_crates; then
  lane clippy lane_cmd clippy
  lane alone lane_cmd alone
  lane tests lane_cmd tests
else
  echo "no crates yet"
fi
lane ui lane_cmd ui
join_lanes

gate_mark gate "$gate_key"
# A green gate's target becomes the seed for its key when there is none yet (only with ATLAS_CARGO_SEED_DIR set).
scripts/cargo-seed.sh save
echo "gate passed in $((SECONDS - gate_started)) s"
