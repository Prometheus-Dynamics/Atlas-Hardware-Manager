#!/bin/bash
# A --write-locks run that moves the products' Lemnos rev reports on the new rev (green when the tree is), never a
# failure made by reading the old rev (pin move to Lemnos 87e4f04b, 2026-12-01: the lemnos-ctl self-check failed
# falsely on that run).
#
#   scripts/check-devices-relock-test.sh [OLD_REV]
#
# On a copy of this commit's tree (git archive HEAD), the products' gaia.locks are set back to OLD_REV (default: the
# Lemnos rev before the current one, read from git log of devices/components/lemnosd), then --write-locks runs. Pass:
# it exits 0, says it checks again on the written locks, and the locks are back on the current rev.
# Planted: ATLAS_RELOCK_PLANT=1 runs the copy with the recheck removed, which must fail this test.
set -euo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)
cd "$repo"
current=$(sed -n '/^\[sources.src\]/,/^\[/s/^ref = "\([0-9a-f]\{40\}\)".*/\1/p' devices/components/lemnosd/component.toml | head -n 1)
old=${1:-}
if [[ -z $old ]]; then
  for c in $(git log --format=%H -n 20 -- devices/components/lemnosd/component.toml); do
    r=$(git show "$c:devices/components/lemnosd/component.toml" | sed -n 's/^ref = "\([0-9a-f]\{40\}\)".*/\1/p' | head -n 1)
    if [[ -n $r && $r != "$current" ]]; then old=$r; break; fi
  done
fi
[[ $current =~ ^[0-9a-f]{40}$ && $old =~ ^[0-9a-f]{40}$ ]] || { echo "relock-test: no current or old Lemnos rev ($current / $old)" >&2; exit 2; }

t=$(mktemp -d)
trap 'rm -rf "${t:?}"' EXIT
git archive HEAD | tar -x -C "$t"
if [[ ${ATLAS_RELOCK_PLANT:-0} == 1 ]]; then
  python3 -I - "$t/scripts/check-devices.sh" <<'PY'
import sys, re
p = sys.argv[1]; s = open(p).read()
s2, n = re.subn(r'if \[\[ \$write_locks -eq 1 && \$fail -eq 0 \]\]; then\n.*?\nfi\n', '', s, count=1, flags=re.S)
assert n == 1, "plant: the recheck block was not found"
open(p, "w").write(s2)
PY
fi
n=0
for l in "$t"/devices/products/*/gaia.lock; do
  grep -q "$current" "$l" || continue
  sed -i "s/$current/$old/g" "$l"; n=$((n + 1))
done
[[ $n -gt 0 ]] || { echo "relock-test: no product lock carries Lemnos $current" >&2; exit 2; }

rc=0
out=$(ATLAS_DEVICES_RESULT_CACHE=0 bash "$t/scripts/check-devices.sh" --write-locks 2>&1) || rc=$?
left=$(grep -l "$old" "$t"/devices/products/*/gaia.lock 2>/dev/null | grep -v flasher-bcm2712 || true)
if [[ $rc -ne 0 ]]; then
  grep -E 'FAIL|self-check:|checking again' <<<"$out" | tail -n 8 >&2
  echo "relock-test: FAILED: a --write-locks run moving Lemnos ${old:0:8} -> ${current:0:8} exited $rc" >&2; exit 1
fi
grep -q "checking again on the written locks" <<<"$out" || { echo "relock-test: FAILED: the run did not check again on the written locks" >&2; exit 1; }
[[ -z $left ]] || { echo "relock-test: FAILED: locks still on ${old:0:8}: $left" >&2; exit 1; }
echo "relock-test: a --write-locks run moving Lemnos ${old:0:8} -> ${current:0:8} over $n product locks reports green on the new rev"
