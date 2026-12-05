# Working on Atlas `next`

Atlas is the one UI for the hardware, desktop and web, and the PC side of finding, flashing,
updating, watching and recovering boards. Read [`docs/design.md`](docs/design.md) first.
[`TODO.md`](TODO.md) is the list of what is open.

## How work lands

- `next` is the live branch. Work is pushed straight to it: fast-forward, no PRs, no force.
- A local pass is enough. Run `scripts/gate.sh`, or only the lanes your change touches
  (`scripts/check-scoped.sh`); push when it is green. GitHub CI matters for a release only.
- Docs-only and licence-only commits cost no run.
- One gate run per landing. A red is given a named cause and fixed; it is never rerun in hope.
- Tests wait on state, not on the clock.
- Releases, tags and version bumps are the user's. Never push a tag.
- Work in this repo. Something needed from another repo goes through the coordinator.

## The dependency lines

- **Orion and Lemnos** are pinned by full commit in the workspace `Cargo.toml`. Moving a pin
  follows [`docs/pin-move-checklist.md`](docs/pin-move-checklist.md), on the revs the coordinator
  sends.
- **HeliOS** is the home of the device recipes (`devices/`), their checks and the image builds.
  Atlas reads the recipes at a pinned commit: HeliOS is the git submodule `helios/`, and the board
  catalog, the first-flash address scheme and the Pi boot files come from `helios/devices`. After
  a clone or a pull that moved the pin: `git submodule update --init`. Atlas keeps no recipe and
  no recipe check of its own; the Gaia pin is HeliOS's.
- **The web UI bundle** is built here and packaged by HeliOS:
  `(cd apps/desktop && bun install --frozen-lockfile && bun run build:web)` writes
  `apps/desktop/dist-web/` from a clean checkout.
- **Waits are derived, never typed.** `crates/board/session/src/monitor.rs`: a Lemnos call's bound
  is 8 times its 2 s deadline; the bridge waits that plus a margin (`BRIDGE_RUN_WAIT`), and a call
  waits a little more (`CALL_WAIT`). The lease is renewed on a cadence derived from its period
  (`crates/board/session/src/lease.rs`). Change the inputs, not the results.

## Rules

- Orion is the API everything talks over. A job on a board is an Orion action, topic or file.
  Where a product serves something Orion does not carry yet, the app may read it there; new work
  goes over Orion.
- Atlas ships no board-side program. If a board needs one, it is a Lemnos driver, an Orion
  feature or a HeliOS service: say so to the coordinator.
- UI work goes into Atlas's UI (`apps/desktop/src`). Both builds, desktop and web, come from it.
- Board and product names in code are allowed. What is not wanted is solving something for one
  named product when the general thing could be built. Prefer names out of code; keep them where
  they are what makes the thing work (UI code especially). The layers every board goes through
  (`crates/core`, `crates/flash`, `crates/board`) name none, and the gate checks that.
- lemnosd does not go down: it is the board's kernel as far as we are concerned. A board whose
  Lemnos isn't answering is faulted and restarting; nothing is built "in case lemnosd isn't
  running".
- An Orion node with no Lemnos is normal (a PC, someone else's board, a controller before our
  package): show it and offer everything Orion itself provides. The device key is
  `family:serial` when the board publishes them, else the node's Orion key fingerprint.
- The app never blocks on a device. Every Tauri command is async; scans and jobs run in the
  background and report by events.
- UI changes are proven with real pointer clicks against the simulated node (`scripts/ui-gate.sh`)
  or a live board, and with no overflow at the three window sizes.
- The app logs itself: UI errors, every failed call, breadcrumbs.
- No confirmation on a reversible action.
- Failure rule: never give up, backoff capped at 5 to 10 s, no default auto-off, an easy manual
  off.
- One OS image per product is the only download. No host-side setup is needed to reach a board.
- Lean: report the size of anything that lands on a board (the flasher image, the SystemCore
  packages, the web UI bundle) and its change.
- A boot blob (DDR init, loader, firmware) is pinned to a commit whose version is known to boot
  that board. Never track a moving branch.
- Don't estimate how long anything will take. Describe size by scope and risk.

## This machine

- Work under `/mnt/nvme-wd/atlas/` (`scripts/area.sh`): `wt/` worktrees, `target/` one
  `CARGO_TARGET_DIR` per worktree, `cache/`, `logs/`. Never the Github HDD, never a shared target,
  never `/tmp` for big files.
- Heavy work runs at nice 10 on CPUs 6-31 with 13 jobs (`eval "$(scripts/area.sh env <name>)"`).
- No `sudo`. Stop a process by PID only, and only one you started.

## Boards

- Boards are flashed only through Atlas, with an Atlas-checked image. No backups unless the user
  asks.
- A board image must pass the board check (`scripts/board-check/board-check.py`): unique MACs,
  NetworkTables both ways, settings persist with no database write errors, no failed background
  units, supply at or above 5.0 V.
- Board work waits for a board slot from the coordinator. Never reflash the SystemCore; installing
  a package on it is fine. For a board's USB network use its own bound, never-default connection
  profile, never `nmcli dev connect`.
- A board that is not on the bench is marked `untested on board`. Don't hold work back for one.
