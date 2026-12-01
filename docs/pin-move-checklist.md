# Pin move checklist

A pin move changes the Lemnos, Orion or Gaia rev that Atlas builds on. Go through every step, for every move.
The move's PR names each step's result.

## Before the move

1. **Use only revs the coordinator has sent or confirmed.** A rev seen in a peer's branch, log or message is not
   a pin until the coordinator names it for this move.
2. **One rev per repo.** Every Lemnos component in a product is on the same rev. `scripts/check-devices.sh`
   checks this. The one named exception is `flasher-lemnos-way-back` in `products/flasher-bcm2712` (see the
   component's comment); a new exception needs a ruling and a self-test in the script.

## The move

3. **Component refs.** For each `devices/components/*/component.toml` that names the repo, change the `rev` and
   rewrite its comment so it says the new rev, what it adds, who sent it (coordinator and date, pin move N) and
   the rev it replaces (`before:`).
4. **Crates.** Change the git revs in the workspace `Cargo.toml` and in any crate's `Cargo.toml`. Update
   `Cargo.lock` for those sources only (`cargo update -p <crate> --precise <rev>`), with no unrelated bumps.
5. **Gaia.** Change `devices/gaia.lock` (`commit =`, with the reason comment), then rewrite the products' locks
   with `scripts/check-devices.sh --write-locks`.
6. **JOB_WAIT.** Read Lemnos's bound on a board-side flash commit at the new rev:
   `git -C <lemnos> show <rev>:service/orion/src/stream.rs | grep -n JOB_WAIT`.
   It must equal `BOARD_COMMIT_CEILING` in `crates/board/files/src/bounds.rs` (900 s at Lemnos a6251ecf,
   "a backstop, not a pace"). If it moved, the constant, its line citation and `STEP_MARGIN` move in the same
   PR. If the line moved, update the citation.
7. **Other bounds.** Read the bounds table in Lemnos's `docs/daemon.md` at the new rev (the flash commit ceiling,
   and the install and install_file stall bounds). A bound that changed is named in the PR, with what Atlas does
   about it.
8. **No workaround.** A fault in Lemnos, Orion or Gaia goes to its owner with a repro. Atlas does not work around
   it without a ruling.

## Checks

9. `scripts/check-devices.sh --self-test` and `scripts/check-devices.sh`.
   A move of Lemnos also runs the gate's `relock` lane (`scripts/check-devices-relock-test.sh`): a `--write-locks` run
   that moves the products' Lemnos rev must report on the new rev (it once failed a lemnos-ctl self-check falsely,
   reading the old rev). The gate selects it when the change moves Lemnos and records "not run (no Lemnos move)"
   otherwise.
10. The scoped check (`scripts/check-scoped.sh`), then the full gate (`scripts/gate.sh`) with the UI gate.
    - The gate runs in a target directory of its own (`CARGO_TARGET_DIR`): `gate.sh` refuses one another worktree built
      in, because cargo would take that worktree's newer artefacts as fresh for this tree's sources.
    - Nothing else of yours runs beside the gate: no second gate, build, `check-devices.sh` or Gaia plan. On
      2026-11-23 a gate failed on two UI tests that timed out while `check-devices.sh` ran beside it, and passed
      alone. A red gate is explained by its cause before it is run again; the host's load average at its start and
      end goes in the report.
11. **Images.** Build each product the move touches with the pinned Gaia, signed. The bench board runs
    `raze-bench` (raze-base plus the two bench components, by Gaia's `extends`; slot `raze-bench-<version>`), so a
    move that touches raze-base builds raze-bench for the board and raze-base to show the clean base still builds. Record the version, slot name
    and the sizes of the image (`.flash`) and of the slot inside it (`.slot`), before and after. The sizes of every
    output are in the build's printed listing and in `<out>/<product>.outputs.txt`; `--out` copies the one OS image only.
12. **Board profile.** Run the move's bar in Gaia's board profile (`scripts/qemu-rpi-slots.sh --profile board`)
    at the pinned Gaia. Reach Orion the way the board is reached (the USB gadget through `--usb-host` and
    `--usb-host-forward`). Report each line of the bar with the log lines that show it.
    The recipe below is from pin move 18 (2026-11-29). `G` is the pinned Gaia's checkout, `~/.cache/atlas/gaia/<commit>/src`.
    Run each step through `scripts/area.sh run`.
    - **Virt kernel.** It needs the image's version and slot as `--setting`s. Without them Gaia refuses the build with
      "an argument names @slot@, and the image raze-base sets no `slot` in its settings". Take both values from
      `scripts/build-product.sh raze-bench --plan`:

          $G/scripts/qemu-virt-kernel.sh devices products/raze-bench/product.toml boards/raze/board.toml <vk> \
            --recipes $G/recipes --tool python=/usr/bin/python3 \
            --setting raze-base.version=<version> --setting raze-base.slot=<raze-bench slot>

    - **Stock host.** Build it with `$G/scripts/qemu-stock-host.sh <dir>`, with no `--busybox`: Gaia's pinned busybox
      (1.35.0 x86_64-linux-musl, checked by SHA-256) is fetched once and used. A busybox without an applet the init
      runs (`ash` among them) is refused by name before anything is built. The init panic of pin move 18 ("Attempted
      to kill init", from our own busybox without `ash`) is fixed in Gaia efaf0f88.
    - **Run.** Boot the built disk (`raze-base.disk` from the raze-bench build's outputs, not `.flash`):

          $G/scripts/qemu-rpi-slots.sh --profile board --kernel <vk>/Image --state <state> --watchdog-scale 459 \
            --usb-host <stock host> --usb-host-forward 19200:9200 --net netns --fresh <raze-base.disk>

    - **Watchdog timing.** The serial log does not timestamp systemd's lines. Read lemnosd's start and first feed from
      the run's own journal instead: `debugfs -c -R "rdump /journal <dir>"` on the copied data partition, then
      `journalctl --file <system.journal> -o short-monotonic`.
13. **Board.** Send the run sheet to the coordinator and wait for its approval before any board contact. Flash
    through atlas-stage and the RAM bed. Hold the board lock (`flock -w /run/lock/raze-gpu.lock`).

## After

14. Report the landed head, the revs, and `ATLAS_SCRATCH_ROOT` to the coordinator.
15. **Every marker.** At each pin move, before step 14 is sent:
    - List every `LOCK`, `PROVISIONAL` and "to be checked" marker in the tree (`grep -rn` over the tracked files, not
      `docs/prs/`, which is PR history and is not checked).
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
      The pinned revs are read from the workspace `Cargo.toml` and from `devices/components/*/component.toml`, so a
      component on another Lemnos rev (a flasher's) is pinned too.
    - The script must flag zero before the move is reported.
