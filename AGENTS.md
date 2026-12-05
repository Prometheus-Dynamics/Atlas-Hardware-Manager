# Working on the Atlas `next` branch

`next` is a clean-slate rebuild of Atlas. It started empty on purpose. `dev` is the frozen
reference, and nothing here changes it. Read [`docs/design.md`](docs/design.md) first.

## If you are picking this up

1. Read [`docs/design.md`](docs/design.md).
2. Run `python3 scripts/pr-status.py` to see what's merged, open, ready and blocked.
3. Take a PR marked ready and read its brief at `docs/prs/<id>.md`. The brief is the whole
   assignment.

[`TODO.md`](TODO.md) is the full list.

## Working a PR

- Base branch `next`, working branch `pr/<id>`, one PR into `next`.
- Read `dev` as a reference: `git show origin/dev:<path>`. Bring in only what the brief lists, and
  rework it to fit. Never check out another agent's checkout.
- Read Orion, Lemnos and Gaia `next` the same way. Orion `docs/design.md` and `docs/client.md` say
  how a board is reached. Gaia `docs/design.md`, `docs/extends.md` and its `examples/` say what a
  board description is.
- Stay inside the paths your PR creates. Don't edit the root `Cargo.toml`, `TODO.md` or a changelog.
- Add a crate by creating its directory under `crates/<folder>/`. Name it `atlas-<directory>`.
- If your PR needs a core interface changed (`crates/core/*`), stop and say so in the PR text. Core
  interfaces change only through A-series PRs.
- A need named `X<n>` is an outside block (see `docs/design.md`). Don't work around it and don't
  open PRs in other repositories for it.
- A PR merges when `scripts/gate.sh` passes and its own CI checks exit 0. Paste the proof named in
  the brief into the PR text.

## The dependency lines (read from each repo's `next` and this tree, 2026-11-29)

- **Gaia.** Atlas pins Gaia `bd3cdd7e` (`devices/gaia.lock`): data partitions fitted to their contents
  (`size = "fit"`, 25545e8a) with full-group inode tables (bd3cdd7e), Buildroot downloads locked by digest (989600c1), the stock host's busybox pinned and checked
  (efaf0f88), builds seeing each git source's locked commit (a64ee69b), slot bundles signed on the host
  (Gaia `docs/signing.md`; a `[generate.bundle]` names `signature = "lemnos-slot-bundle"`, never
  `key_args`, so no key enters a sandbox), and product `extends` (Gaia
  `docs/extends.md`). A product names another and writes only what it adds; Gaia merges them and
  locks the base as `extends.<name>`. Nothing that extends a product can remove a base component.
  `products/raze-app-example` is the checked app on `raze-base`. The pin also carries build roots from
  a Dockerfile (`f8eaae7c`), make builds with a locked-network `[prefetch]` (`31268fa4`) and git
  sources from a local commit (`0b482580`); Atlas uses none of them yet.
- **Lemnos.** Atlas pins Lemnos `87e4f04b` (workspace `Cargo.toml`, the components' locks). Moving
  to a later `next` is a pin move, done by [`docs/pin-move-checklist.md`](docs/pin-move-checklist.md).
- **Orion.** Atlas pins Orion `68964ada` (workspace `Cargo.toml`).
- **Waits are derived, never typed.** `crates/board/session/src/monitor.rs`: a Lemnos call's bound
  is 8 times its 2 s deadline, so 16 s (Lemnos `docs/daemon.md:816` at `87e4f04b`). The bridge waits
  that plus a 2 s margin (`BRIDGE_RUN_WAIT`, 18 s), and a call waits 2 s more (`CALL_WAIT`, 20 s).
  A call's wait starts when it is handed to lemnosd. Time queued behind Atlas's own work is reported
  apart ("queued N behind ...").
- **The lease is renewed every 4 s of silence.** `renew_cadence` (`crates/board/session/src/lease.rs`)
  is `period - 3 * wait - margin` = 60 - 54 - 2 s, so a first missed renewal and two more full waits
  fit before the lease lapses. A timed-out renewal is retried at once. 4 s is the derived result;
  don't set it back to 20 s.
- **raze-base and raze-bench.** `products/raze-base` is the clean base an app extends (its
  `IMPORT.md`). `products/raze-bench` extends it with `bench-comm-root` and `bench-trial-deadman`,
  and has its own `product` and `id`, so its slot is `raze-bench-<version>`. The bench board runs
  raze-bench. The checks read an extending product merged, through `scripts/product-view.py`. Landed
  on `next` (`5636aed7`, landing head `85bd7dcc`); CI red under investigation (a UI slots test,
  `docs/flakes.md` slots-set-default-ci).

## Workers and the landing gate

- The landing gate is the proof. The lander runs `scripts/gate.sh` on the merged result; a worker
  does not run the full gate before pushing. A worker runs `scripts/check-scoped.sh`, the
  fail-before proof for its change, and fmt and clippy on what it touched. Nothing lands on a red
  gate.
- Repeat runs are set by risk and stated in the PR text. Many runs only for a change to timing or
  concurrency. Three runs for a join of branches that each passed, and for ordinary changes.
- A red landing gate is read and given a named cause. Never rerun it in hope.
- Concurrent heavy jobs are capped to the cores they are given.
- A worker starts warm: it reuses a kept worktree and its build directory once the previous item
  has landed, or it starts from the cargo seed (`scripts/cargo-seed.sh`).
- A brief names the exact base commit and the files in scope, and is small enough to finish in one
  context. Long work hands off through a written state file.
- Board runners run one per board, in parallel with software work.

## Rules

- One way to a board: Orion. No SSH commands, console commands, HTTP gateways or protocols of
  Atlas's own for board jobs.
- Atlas runs nothing on a board. Don't add a board-side program or script. If a board needs one,
  it is a Lemnos driver or an Orion feature: say so in the PR text.
- Loaders are our own Rust, no vendor tools, for every chip family.
- lemnosd does not go down: it is the board's kernel as far as we are concerned. Nothing is
  designed around it being stopped. No fallback, script, unit or screen exists "in case lemnosd
  isn't running"; a board whose Lemnos isn't answering is faulted and restarting.
- In a product, every Lemnos component (the boot script, `lemnos-slot-init`, lemnosd, the bridge) is
  locked to ONE Lemnos rev. They are one program in several files; a mix does not boot reliably.
- No library needs another to work. An Orion node with no Lemnos is normal (a PC, someone else's
  board, a controller before our package): show it and offer everything Orion itself provides.
  Only a node that is expected to run Lemnos is faulted when Lemnos doesn't answer. The device
  key is `family:serial` when the board publishes them, else the node's Orion key fingerprint;
  only jobs that need a board identity (flashing, slot installs) require the first.
- "dev had it" is never a reason to keep something. If the shape is wrong, replace it. Each thing
  carried from `dev` has its own reason written beside it (a comment, or a line in the PR text),
  or it does not come over. This applies to board files above all: rootfs files, env files, udev
  rules, `config.txt` lines, kernel fragments.
- A boot blob (DDR init, loader, firmware) is pinned to a commit whose version is known to boot
  that board, and the board file says which version and whether it was verified on hardware.
  Never track a moving branch. Never bump a blob without a board run.
- Board and product names in code are allowed. What is not wanted is solving something for one
  named product when the general thing could be built. Prefer names out of code; keep them where
  they are what makes the thing work (UI code especially). The layers every board goes through
  (`crates/core`, `crates/flash`, `crates/board`) name none, and the gate checks that.
- No driver depends on another driver. One capability set, in the driver contract.
- The app never blocks on a device. Every Tauri command is async; scans and jobs run in the
  background and report by events.
- UI work starts from an approved mockup, and is proven with real pointer clicks against the
  simulated node or a live board, never by calling functions from a test.
- The app logs itself: UI errors, every failed call, breadcrumbs.
- No confirmation on a reversible action. A confirmation never changes the layout.
- Failure rule: never give up, backoff capped at 5 to 10 s, no default auto-off, an easy manual off.
- Lean: report the size of anything that lands on a board (the flasher image, the SystemCore
  package) and its change.
- Boards you can't reach are marked `untested on board`. Don't hold work back for one.
- Never claim something works without having run it. Report failures with their output.
- Never push tags. Never force-push `next` or `dev`. Don't change `dev`.
- Don't estimate how long anything will take. Describe size by scope and risk.
- Builds and scratch go on NVMe or SSD, never the Github HDD. Each worktree has its own
  `CARGO_TARGET_DIR`. Builds use `taskset -c 6-31` and `-j 13`.
- Never kill processes by name on this machine; only PIDs you started.

## Board runs

Briefs marked `Runs: board` need real hardware and run in a local session on the user's machine.
The Raze, the SystemCore chain and the ZERO 3E are on the bench. Board work on a Raze needs no
approval. Never reflash the SystemCore; installing a package on it is fine. For a board's USB
network use its own bound, never-default connection profile, never `nmcli dev connect`.
