# Pin move checklist

A pin move changes a rev Atlas builds on: Orion or Lemnos (the workspace `Cargo.toml`), or the device recipes
(HeliOS, the `helios` submodule). Go through every step, for every move. The move's commit message names each
step's result.

The images, their components' revs and the Gaia pin are HeliOS's: they move there, by HeliOS's own checklist.

## Before the move

1. **Use only revs the coordinator has sent or confirmed.** A rev seen in a peer's branch, log or message is not
   a pin until the coordinator names it for this move.

## The move

2. **Crates.** Change the git revs in the workspace `Cargo.toml` and in any crate's `Cargo.toml`. Update
   `Cargo.lock` for those sources only (`cargo update -p <crate> --precise <rev>`), with no unrelated bumps.
   An Orion move also moves the board check's bench tool, `scripts/board-check/orion-run/Cargo.toml` and its own
   `Cargo.lock` (it is outside the workspace), and it is built again before the next board check:
   `cargo build --release --locked --manifest-path scripts/board-check/orion-run/Cargo.toml`.
3. **Recipes.** To move the recipes: `git -C helios fetch origin && git -C helios checkout <rev> && git add helios`.
   The app's board catalog, the first-flash address scheme and the Pi boot files are read from `helios/devices` at
   that commit, so the catalog tests run with the move.
4. **JOB_WAIT.** Read Lemnos's bound on a board-side flash commit at the new rev:
   `git -C <lemnos> show <rev>:service/orion/src/stream.rs | grep -n JOB_WAIT`.
   It must equal `BOARD_COMMIT_CEILING` in `crates/board/files/src/bounds.rs` ("a backstop, not a pace"). If it
   moved, the constant, its line citation and `STEP_MARGIN` move in the same commit. If the line moved, update the
   citation.
5. **Other bounds.** Read the bounds table in Lemnos's `docs/daemon.md` at the new rev (the flash commit ceiling,
   and the install and install_file stall bounds). A bound that changed is named in the commit, with what Atlas
   does about it.
6. **No workaround.** A fault in Lemnos, Orion, Gaia or HeliOS goes to its owner through the coordinator, with a
   repro. Atlas does not work around it without a ruling.

## Every marker

7. Before the move is reported:
    - List every `LOCK`, `PROVISIONAL` and "to be checked" marker in the tree (`grep -rn` over the tracked files, not
      `docs/prs/`, which is history and is not checked).
    - Re-verify each marker that names Lemnos or Orion against the new revs, at the board's file:line. Then update the
      marker to the truth at the new rev, or remove it. A marker that names a rev names the new one.
    - Every board-facing string constant either imports the board's exported item, or carries a citation on one of the
      3 lines above it. The citation form is a comment that names the repo, the pinned rev, and the board's file:line:

          // board: Lemnos f84a02fc service/orion/src/files.rs:38 (DESTINATION_PREFIX)
          // board: Orion 68964ada crates/client/files/src/push.rs:411

      The rev is a prefix of the pinned rev (at least seven hex digits). A citation may not name a rev the pin does not
      carry, and neither may a `LOCK` block.
    - Run `scripts/check-board-names.sh` and `scripts/check-board-names.sh --self-test`. The script fails when:
      (a) a `LOCK` line that names Lemnos or Orion has no rev in its comment block, or names one the pin does not carry;
      (b) a `board:` citation names no rev, or a rev the pin does not carry;
      (c) a board-facing string constant has no citation within 3 lines above it (its value starts with `lemnos.`,
          `lemnos/`, `system.`, `/data/`, `/etc/lemnos`, `/run/orion` or `/etc/board`, or is a contract tag `x.y/N`);
      (d) `ATLAS_BENCH_NO_RENEW` appears outside `crates/tools/next/src/hold.rs` and the docs.
      The pinned revs are read from the workspace `Cargo.toml` and from the pinned recipes
      (`helios/devices/components/*/component.toml`), so a rev an image's component is on is pinned too.
    - The script must flag zero.

## Checks

8. The checks of the crates the move touches (`scripts/check-scoped.sh`), or the gate (`scripts/gate.sh`).
    - The gate runs in a target directory of its own (`CARGO_TARGET_DIR`): `gate.sh` refuses one another worktree built
      in, because cargo would take that worktree's newer artefacts as fresh for this tree's sources.
    - One build at a time. A red is explained by its cause before anything is run again.
9. **Board.** A board run waits for a board slot from the coordinator. Boards are flashed only through Atlas.

## After

10. Report the landed head and the revs to the coordinator.
