#!/usr/bin/env bash
# Runs a command in a session of its own, with nothing of the desktop's: no display, a runtime folder of its own, and
# a bus that starts no service.
#
#   scripts/headless.sh <command> [args...]
#
# A bare `dbus-run-session` keeps the desktop's runtime folder, and its bus starts a document portal that mounts over
# the desktop's /run/user/<uid>/doc and takes that mount away when it ends: after that no Flatpak app starts
# (2026-12-10). scripts/session-check.sh refuses such a session.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# In /tmp, not TMPDIR: a socket's whole path must fit in 108 bytes, and only sockets go here.
run=$(mktemp -d /tmp/atlas-own.XXXXXX)
trap 'rm -rf "$run"' EXIT
env -u DISPLAY -u WAYLAND_DISPLAY -u DBUS_SESSION_BUS_ADDRESS XDG_RUNTIME_DIR="$run" \
  dbus-run-session --config-file="$here/headless-bus.conf" -- "$@"
