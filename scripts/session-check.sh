#!/usr/bin/env bash
# Whether this session can be used for headless work without harm to the desktop (why: scripts/headless.sh).
#
#   scripts/session-check.sh          a bus other than the desktop's must come with its own runtime folder and start
#                                     no service; the desktop's own session, or none, is fine
#   scripts/session-check.sh --own    the same, and the desktop's own session is refused too (a recording)
#   scripts/session-check.sh --test   its own test, with the desktop's document mount checked before and after
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
desktop=/run/user/$(id -u)

refuse() { echo "session-check: $1. Run it as: scripts/headless.sh <command>" >&2; exit 1; }

check() {
  local bus=${DBUS_SESSION_BUS_ADDRESS:-} names
  if [[ -z $bus || ${bus%%,*} == "unix:path=$desktop/bus" ]]; then
    [[ $1 != --own ]] || refuse "this is the desktop's own session"
    return 0
  fi
  [[ ${XDG_RUNTIME_DIR:-$desktop} != "$desktop"* ]] ||
    refuse "a bus of its own with the desktop's runtime folder ($desktop): what it starts mounts over the desktop's, and breaks every Flatpak app when it ends"
  names=$(dbus-send --session --print-reply --dest=org.freedesktop.DBus / org.freedesktop.DBus.ListActivatableNames |
    grep -o 'string "[^"]*"' | grep -v '"org.freedesktop.DBus"' || true)
  [[ -z $names ]] || refuse "its bus starts services by itself ($(wc -l <<<"$names") of them)"
}

# The desktop's document mount: the line's mount id, so one taken away and put back counts as changed.
doc_mount() { awk -v at="$desktop/doc" '$5 == at { print $1 }' /proc/self/mountinfo; }

self_test() {
  local before after self=$here/session-check.sh
  command -v dbus-run-session >/dev/null || { echo "no dbus-run-session here: there is no such session to refuse"; return 0; }
  before=$(doc_mount)
  # Bare, with the desktop's folder (nothing is started on this bus: it is only asked what it could start).
  if XDG_RUNTIME_DIR=$desktop dbus-run-session -- "$self" 2>/dev/null; then
    echo "session-check: a bare dbus-run-session was not refused" >&2; return 1
  fi
  # Its own folder is not enough: its bus still starts services.
  if XDG_RUNTIME_DIR=/nonexistent dbus-run-session -- "$self" 2>/dev/null &&
    [[ -n $(ls /usr/share/dbus-1/services 2>/dev/null) ]]; then
    echo "session-check: a bus that starts services was not refused" >&2; return 1
  fi
  "$here/headless.sh" "$self" --own
  # The worst a recording can do, asking for the document portal by name: nothing starts it here.
  if "$here/headless.sh" dbus-send --session --print-reply --reply-timeout=5000 \
    --dest=org.freedesktop.portal.Documents /org/freedesktop/portal/documents org.freedesktop.DBus.Peer.Ping >/dev/null 2>&1; then
    echo "session-check: the headless bus started a document portal" >&2; return 1
  fi
  after=$(doc_mount)
  if [[ $before != "$after" ]]; then
    echo "session-check: the desktop's $desktop/doc mount changed (was ${before:-none}, is ${after:-none})" >&2; return 1
  fi
}

case ${1:-} in
  --test) self_test ;;
  --own | "") check "${1:-}" ;;
  *) echo "usage: scripts/session-check.sh [--own | --test]" >&2; exit 2 ;;
esac
