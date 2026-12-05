# Atlas `next`: what is open

Open work is under "Now". The lettered groups below (A to G) are the build-out list; a row's brief
is in `docs/prs/`. `[x]` is done, `[ ]` is open, `[~]` is obsolete.

## Now (2026-12-04)

Round 1: finish what was in flight and have it on `next`.

- [x] The gate's names check covers the general layers only (`crates/core`, `crates/flash`,
  `crates/board`); names elsewhere are allowed.
- [x] Licence: GPL-2.0-or-later.
- [x] Docs to the current shape: `README.md`, `AGENTS.md`, `docs/design.md`,
  `docs/design-language.md`, this file.
- [x] The web UI bundle has one build command from a clean checkout:
  `(cd apps/desktop && bun install --frozen-lockfile && bun run build:web)`, output
  `apps/desktop/dist-web/`. HeliOS builds it from a pinned Atlas commit with a Gaia component.

Round 2, on the coordinator's revs:

- [x] **`devices/` leaves Atlas.** HeliOS is its only home, here as the git submodule `helios/`
  at `0663fa5e`. The app's board catalog, the first-flash address scheme and the Pi boot files
  read `helios/devices`. Atlas's copy, its recipe checks and the gate's recipe lanes are gone;
  the checks about the recipes are HeliOS's.
- [x] **Lemnos re-pinned** to `553b481c` (from `46143a55`), by
  [`docs/pin-move-checklist.md`](docs/pin-move-checklist.md). The recipes stay at HeliOS
  `0663fa5e`. The Gaia pin is HeliOS's.
- [x] **Orion re-pinned** to `6dff3e2f` (from `eff90c72`): no interface change.
- [ ] **Retire the protocol-2 `atlas flasher`** (`crates/flash/flasher*`, `docs/flasher.md`). The
  Lemnos flasher (`atlas flash --lemnos-flasher`, `system.flash/1`) is the one flasher.

Next in the UI line:

- [ ] The web UI talks to Orion's WebSocket directly (today: `helios-api`'s `/call` and `/updates`).
- [ ] The Pipelines screen edits live daedalusd graphs; calibration and NT4 pose publishing.

Board runs (G1 onward, and "Board checks owed" below) wait for a board slot from the coordinator.

## Earlier list (2026-11-30)

In order, as the coordinator approved them on 2026-11-30. Each lands on next by itself, through the local gate.

- [x] **FLASH-PAGE-STEPS** (ruling A, 2026-11-30: one engine, the flash flow, on the storage-gadget path `atlas flash`
  proved on Raze #1). Stage 1 (42c32744): `crates/flash/gadget-flash` (the flow's seams over a host), and `atlas flash`
  through the flow with its lines and tests as before. Stage 2: the app's flash job runs the same flow (kind
  `flash-flow`, one step the job limit does not cut: `JobKind::limited`); the Flash page's six steps are the flow's;
  the simulated gadget board (`apps/desktop/src-tauri/src/sim/gadget.rs`: the real `atlas-rpi` driver, the real gadget
  seams and disk write over a simulated board) is flashed end to end in the click tests, with a read-back mismatch
  (Retry writes again), a board that never comes back (First boot keeps trying, in seconds), and a Rockchip board
  refused at step 4.
- [x] **The app flashes a real gadget board** (after B45, coordinator 2026-11-30): `atlas flash`'s Linux host moved
  to `crates/flash/gadget-linux` (the CLI re-exports it; its tests unchanged). On Linux the product app registers the
  Raspberry Pi boot ROM driver on a USB boot link and a `GadgetRom` over that host: it boots the target's boot ROM (or
  uses its gadget already up), writes and reads back as the logged-in user, restarts through the console, and counts
  the first boot when the scan identifies a board whose serial ends with the boot ROM's, running the slot, after the
  restart (`SeenBoards`). Proof so far: fake-sysfs host tests (a full flow; a sighting from before the restart does
  not end it) and unit tests. On a board: under Board checks owed.
- [x] **B45**: check-devices runs lemnos-ctl validate on every board file. **Done** on pr/flash-steps (see below).
- [x] **D6F's atlas-files fix**, rewritten on next: a lapse after the whole file was acknowledged is not a restart.
  **Done**: a push whose board acknowledged every byte holds no partial file, so a lapse acknowledges the hold and
  records no restart; the next attempt asks the board where it is. Test `late_commit::a_lapse_after_the_whole_file_
  was_acknowledged_is_not_a_restart` (Orion's test board holding the commit, a program offering a `lemnos.device` so
  the session counts lapses, the way in shut past the lease on a manual clock); it fails with the old behaviour, and
  the partial-file lapse test still records its restart.
- [x] **The eMMC write on a Raze through the flasher**: **Done** (2026-12-02): `atlas flash --lemnos-flasher` (`crates/tools/cli/src/lemnos_flash.rs` + `atlas-first-flash` + `flasher-bcm2712` boot-set) wrote and on-board SHA-256-verified compact `255.0 MiB` `pv1512-raze.img.xz` over Orion `system.flash/1` onto brand-new CM5 `3b10f9c1` (`da0d98773b10f9c1`) in `60.54 s` (`eMMC write 17.52 s`, `verify 2.15 s`) and requested `system.reboot.reboot`; opt-in `--wipe` added to `atlas flash` for full residual eMMC zeroing (compact write stays default).
  *(Historical note: protocol-2 flasher also wrote and read back Raze #1's eMMC with no hands on 2026-11-29.)*
- [x] **The UI lane's click waits are wall time** (coordinator 2026-11-30, after run 46513956742): the board page's
  waits key off the app being ready. The bridge's `POST /ready` waits for the page's call to be answered, the open board
  to be read again, answering (connection live, slots read since, first readings in, or a log line held), and the
  page to hold that read. `acted` and `simNode` in the specs wait on it, and an `expect`'s 8 s is left for drawing.
  The test timeout (120 s) only ends a hang. Confirm and Roll back are off while a call runs, as the other slot buttons
  were (the page drops a click made while a call runs). Diagnostic `scripts/ui-starve.sh` (not a measurement): at CPUs 30-31 beside an uncached
  `cargo build -j 16`, the old tests failed 20 of 90, the new passed 90 of 90 twice, and the new specs with `/ready`
  answering at once (the plant) failed 11.
- [x] **The flash and settings pages' waits are still wall time**: the flash page's waits key off the app too.
  `POST /ready` takes `"flash": {step, states, attempt, status, disk, phase}` and waits for the page to hold a flash
  view in that state (a step at rest, or in the states given, after so many tries; the run's status; the disk write's
  status and phase). Every flash-spec wait after a click or a change to the simulated world uses it. Three waits stay
  on the clock on purpose: "the seconds since the restart grow" (a time is what it checks), Retry now's poll for a wait
  with more than 3 s left, and First boot's failure panel (on the page only in the short gap between tries, which no
  state of the app holds: it is read whole in one look while it is there; CI on 79e76cbf went red with each check
  waiting for its own gap). A run that ends is waited for by its status too (`booted` comes after the boot step's
  done); a refused step waits for the person, so its run does not end and its wait is the step alone. Diagnostic:
  the flash spec five times over at 2 CPUs, 85 of 85. Settings needed none: its failure was the old
  30 s test timeout, which the 120 s hang guard replaced. Diagnostic (2 CPUs, uncached neighbour): the full suite
  passed every flash test (89 of 90; the one failure is the next row), and with `ready` ignoring `flash` (the plant) a
  flash test failed.
- [x] **A trial's restart is not waited for on the board page**: done 1eab2560. `read_after` (`/ready`) waits while the
  slots say `rebooting` and the board does not run the trial yet; a trial running unconfirmed is read at once. sim-node
  keeps `rebooting` until confirm or fall back, as lemnosd 87e4f04b does.
- [x] **The app's fixed deadlines on the board path** (coordinator 2026-11-30, from the ui-starve diagnostic), as ruled:
  board-page installs on the jobs' timing (a352a2b9, 960 s, was 600 s under the 900 s ceiling); a call's answer waits
  while the node is heard from (`CALL_REPLY`, Orion `Reply::Alive` up to `BRIDGE_RUN_WAIT`), `CONNECT_TIMEOUT` bounds
  connect and hello only, and only a dead link ends a session (a slow answer fails that call alone, the session kept);
  `DESCRIBE_WAIT` = `BRIDGE_RUN_WAIT`; `CANCEL_CONFIRM` = `CALL_WAIT`; a busy board is tried again with no end, the
  person's stop kept and the time so far shown; the scan offers a board while its session is up, so a slow scan never
  shows it offline. StartInDoubt keeps its words. The rest stays as listed to the coordinator.
- [ ] **Board checks owed** (each one run when the boards are back):
  - [x] `atlas flash` on a Raze: proven live on brand-new CM5 `3b10f9c1` (`da0d98773b10f9c1`, 2026-12-02) via `atlas flash --lemnos-flasher` (compact `255.0 MiB` `pv1512-raze.img.xz` written, SHA-256 verified on-board, restarted; self-updated factory CM5 EEPROM `2025-12-08` via `pieeprom.upd`+`pieeprom.sig` on `p1` and booted cleanly with `/data` auto-grown to `14.3 GiB`).
  - [ ] The app's Flash page on a Raspberry Pi gadget board (a Raze): found on USB in its boot ROM, flashed, restarted, and
    booted once the scan sees it run the slot. Unproven on a board: that the boot ROM's USB serial is the tail of the
    serial the running board reports (the first boot's match), the console restart from the app, and the boot files'
    first fetch from the app (reqwest).
- [ ] **Converge or retire** (coordinator 2026-11-30). **Ruling 2026-12-04: the Lemnos flasher is the one flasher;
  protocol 2 is retired in round 2 (see "Now").**
  - `atlas flasher` (protocol 2, `crates/flash/flasher*`, docs/flasher.md): a flasher that runs on the board over a
    vendor USB interface. What it is for today: health (eMMC life time), a read of any range, the data backup, the
    write and `reboot --into emmc|usb-boot`, all in one boot with no button after the first; proven on Raze #1
    2026-11-29. The frozen Raze #1 routine (target/flasher-pv1494) uses it. **Ruling 2026-11-30: hold.** Whether
    eMMC health, range reads, the data backup and `reboot --into` are product board jobs is on the user's list.
  - D6 Lemnos first flash (`crates/board/first-flash`: `system.flash/1` over the Orion bridge on a flasher node). What
    it is for today: the flash flow's write against a board's own Lemnos, proven in Gaia's board QEMU profile
    (`examples/emulated_flash.rs`), **live on Raze hardware** (`3b10f9c1`, 2026-12-02, via `atlas flash --lemnos-flasher`:
    boot-ROM handover, `system.flash/1` write, `system.flash.verify`, `system.reboot.reboot`), and **registered in the
    desktop app** (`apps/desktop/src-tauri`: `LemnosRom` + `RpiLoader` + `OrionFlasher` + `PushKind` + `LemnosSlotWatch`,
    with unit and Playwright E2E coverage). **Ruling 2026-11-30: converge.** Adding non-Raze family flasher images
    (B9 `flasher-rk35xx`, parked) remains.
- [x] **Board page rulings (2026-11-23):** **Done** (`30aafeaf`, log time and Last boots came with `ed5b2b4b`): readings lead with temperature, power and current (one of each first, then board order); the fallback row stays; the flash `File` row shows the filename with its folder on a faint second line, fixed height, and no tooltip. (Future telemetry: Lemnos `SYSTEM-STATS`, Styx camera fps.)
- [x] **Terminal**: **Done** (`63f9c123`): `apps/desktop/src-tauri/src/board_terminal.rs` and `Board.svelte` open a shell through Orion via `atlas-access::OrionCarrier`.
- [x] **B14 (mock-up row)**: **Done** (`c1db7332`): the slot row being written is titled from the image's own version.
- [x] **Bus kind (mock-up F21)**: **Done** (`ed674b88`): the Flash page's disk Bus column comes from the disk's own bus.
- [x] **RAZE-DEV-PRODUCT**: **Done** (`589153af`): `devices/products/raze-dev` extends `raze-base`, unsigned (`sign_key_env = ""`, `sign_key_id = ""`, `sign_pubkey_env = ""`), verified with `scripts/build-product.sh raze-dev --until raze-base::bundle` with no bench keys.

Done since the 2026-11-23 list:
- update-try fix: 53c35b4c (docs/flakes.md update-try-2, closed).
- The hunt for flash.spec.ts:131: named and closed (flash-goto-load); the UI bridge serves on hyper, a1af7efe.
- Pin moves 15-18 and the Lemnos moves since: 6546e96c (15), 8f1b4794 (16), cd893ab8 (17), 0ccba79c (18, Lemnos
  cef3018e), 7e9d6b9e (Lemnos dd0bc420), 357df9d5 (Lemnos b5201d60).
- D6 on the board side: the protocol-2 flasher 0b22b58d, FLASHER-BOOT-RETRY ff7ee7ed, the boot ROM wait 314e9491,
  the eMMC write with no root 178c42c0, the gadget's boot files fetched on first use 69826367 and fd34214d.
- Confirm / Roll back: ed5b2b4b (rebased from dd0c7932).
- `atlas doctor usb`: 029c77a2.

## A. Foundation

The core every other group builds on: types, the driver contract, inventory, jobs, logging, the catalog and trust.

- [x] [A1](docs/prs/A1.md) Types and the driver contract (wave 1; needs nothing). **Done** on next: 8538d00f
- [x] [A2](docs/prs/A2.md) Inventory and store (wave 2; needs A1). **Done** on next: 69cbde49
- [x] [A3](docs/prs/A3.md) Scan, jobs and events (wave 2; needs A1). **Done** on next: 0da5ff01
- [x] [A4](docs/prs/A4.md) The simulated node and mock devices (wave 2; needs A1). **Done** on next: 59e5f4d1
- [x] [A5](docs/prs/A5.md) Logging (wave 1; needs nothing). **Done** on next: 31049753
- [x] [A6](docs/prs/A6.md) The device catalog (wave 2; needs A1). **Done** on next: 67fd5cb7
- [x] [A7](docs/prs/A7.md) Releases and trust (wave 2; needs A1). **Done** on next: 73c8795d
- [x] [A8](docs/prs/A8.md) Core follow-ups from the first wave (wave 3; needs A1, A6, D1). **Done** on next: 8c5e3e92
- [x] [A9](docs/prs/A9.md) The simulated node out of the drivers, and one driver for every family (wave 4; needs A1, A4). **Done** on next: 3311ceaa
- [x] [A10](docs/prs/A10.md) A key that says what it is, a board's Lemnos state, and the board session as its own crate (wave 4; needs A9, C1). **Done** on next: 231c763f, 7ffeda37
- [x] [A12](docs/prs/A12.md) The session keeps the key it first saw (wave 5; needs A10, C8). **Done** on next: 0e610ce6, 71303a10
- [x] [A14](docs/prs/A14.md) The session carries calls while a transfer runs: long operations stepped between calls (needs A12; the real interleaving waits for Orion R2). **Done** on next: 07c88735, 698a5933. Note: The real interleaving waits for Orion R2, as the brief says. Not verified on a board.
- [x] [A15](docs/prs/A15.md) A board's lease is kept while Atlas holds something on it (a hold guard, a keep-alive only while holds exist); absent `hello.offers` is NOT REPORTED, not "offers nothing" (needs A14; the renewal is `describe` at Lemnos I6h, the offers cap at M8c). **Done** on next: 57fefdf4, 6648980d, 590f30e9, 2e197ee5 (merge 433cfc34). LEASE_IN_FORCE is true (crates/board/session/src/lease.rs:46) (checked 2026-11-23 against origin/next a98a2cf6).

## B. Board descriptions

Every board as Gaia `next` data in `devices/`. Starts first; the Raze and the ZERO 3E before the rest.

- [x] [B1](docs/prs/B1.md) Layout, schema and checks (wave 1; needs nothing). **Done** on next: 319fa57b, a026f8a2
- [x] [B2](docs/prs/B2.md) BCM2712 family and the Raze (wave 2; needs B1). **Done** on next: 9fe1b312
- [x] [B3](docs/prs/B3.md) RK35xx family and the ZERO 3E (wave 2; needs B1). **Done** on next: ef505140. Note: devices/products/zero-3e-base was deleted on next by Z2 (30859db4, 2f9c1268, PR #125 merge 1ab54a74), folded into zero-3e-bench. Recorded …
- [x] [B4](docs/prs/B4.md) ROCK 5C and ROCK 4D (wave 3; needs B3). **Done** on next: bf2a7b42
- [x] [B5](docs/prs/B5.md) Allwinner A733 family and the Cubie A7A, A7S, A7Z (wave 2; needs B1). **Done** on next: c55abfa5
- [x] [B6](docs/prs/B6.md) Luckfox Pico Pro and Aura (wave 2; needs B1). **Done** on next: `devices/families/rv1126b`, `devices/boards/luckfox-aura`, `devices/boards/luckfox-pico-pro` (app-only), from-source `u-boot-rockchip.bin` (`220ba73f`).
- [x] [B7](docs/prs/B7.md) K230D Zero and AI-CAM (wave 2; needs B1). **Done** on next: `devices/families/k230`, `devices/boards/k230d-zero`, `devices/boards/k230d-ai-cam` (`k230d-zero.img` / `k230d-ai-cam.img` built & staged).
- [x] [B8](docs/prs/B8.md) SystemCore and robot devices (wave 2; needs B1). **Done** on next: `devices/boards/systemcore`, `devices/boards/roborio`, `devices/products/systemcore-package` (builds `systemcore-orion.ipk` 3.0 MiB, `systemcore-lemnos.ipk` 2.0 MiB, `systemcore-config.ipk` 2.3 KiB via Gaia `gaia.package.ipk`).
- [x] [B9](docs/prs/B9.md) The flasher image, per family (wave 3; needs B2, B3). **Done** on next: `flasher-bcm2712` (`aabe2074`, updated `220ba73f`) and `flasher-rk35xx` (`220ba73f`, TF-A BL31_ELF + Buildroot `2026.02.3` `bc493976`).
- [x] [B10](docs/prs/B10.md) App data for every board (wave 3; needs A6, B1). **Done** on next: c2720db3
- [x] [B11](docs/prs/B11.md) Bring-up products for the ROCK 5C and ROCK 4D (wave 4; needs B4). **Done** on next: 5edb759c. Note: Brief path devices/pending/rock-*-bringup is not used; a38e2070 (B22) moved them out of pending to products. Recorded as the moved location.
- [~] [B12](docs/prs/B12.md) Allwinner A733: a candidate source tree, and a bring-up product for the Cubie A7 boards (wave 4; needs B5). **Obsolete**: PADS bf46b1c8 deleted cubie-a7-bringup ("superseded by the A7S board's own statement"). The A733 sources and sun60i landed (b08ea1e6, 23902f97, e05de9ea) (checked 2026-11-23 against origin/next a98a2cf6).
- [x] [B13](docs/prs/B13.md) The bring-up and base consoles, and the SSH host key on the data partition (wave 5; needs B11). **Done** on next: `dev-bringup-hostkey` (`7b9c2f59`), `devices/pending` removed (`a38e2070`), and Raze kernel console `console=serial0,115200` (no `tty1`, 2026-11-23 ruling) in `devices/boards/raze/board.toml`, `raze.fragment` `OPEN` comments resolved, and `scripts/check-console-gate.py` enforces kernel `console=` gating via `serial-getty@.service.d/30-security-console.conf` and refuses `console=tty1` on `system-security` boards.
- [x] [B14](docs/prs/B14.md) The flasher's built-in kernel options, per family (wave 4; needs B2, B3, B9). **Done** on next: e33f224b
- [x] [B15](docs/prs/B15.md) A USB device-mode port in each board's description, and stable gadget addresses on the bring-up products (wave 5; needs B11, Lemnos Q2e). **Done** on next: 99cf31da (the device-mode port in the board files; RK ports held in lemnos-board.pending.toml). The bring-up half is obsolete: Z2 2f9c1268 deleted zero-3e-bringup (checked 2026-11-23 against origin/next a98a2cf6).
- [x] [B18](docs/prs/B18.md) Lemnos lock to 4a2d3b7d: every Lemnos pin moved, one-rev check per product, ZERO 3E port validated, Raze refusals on record (needs B15; Lemnos 4a2d3b7d). **Done** on next: 1aad8733, 203b5096
- [~] [B19](docs/prs/B19.md) Cubie A7 (Allwinner A733): vendor sources pinned, and a bring-up that shows life without a console (wave 5; needs B12, B13, B15). **Obsolete**: PADS bf46b1c8 deleted the bring-up this needed. The A7S vendor and kernel pins landed (e05de9ea, b08ea1e6) (checked 2026-11-23 against origin/next a98a2cf6).
- [x] [B20](docs/prs/B20.md) The Raze board file, written to Lemnos Q2d (6905b681); takes effect when the lock moves past 4a2d3b7d (needs B18; Lemnos 6905b681). **Done** on next: 6aebe13b, 03ef52a8
- [x] [B21](docs/prs/B21.md) VBUS on each board's device-mode port, prepared for Lemnos Q2f (ZERO 3E complete; ROCK 5C held by Lemnos Q2g; ROCK 4D held; needs B15, B18, B19; Lemnos Q2f at 96080d36). **Done** on next: 3f5cef6e, 9174ecd6. Note: ROCK 5C and ROCK 4D stay held (Lemnos Q2g, held), as the brief states. Not a gap in this PR.
- [x] [B22](docs/prs/B22.md) Gaia lock to 7db227f (next head): the checker refuses a binary of another commit, the plain check is offline, the bring-up products leave pending/ with a named bench-key input (needs B17, B18, B19). **Done** on next: 68e7b43b, 05ec67c6
- [x] [B24](docs/prs/B24.md) Bring-up USB network: Gaia's usb-gadget-network (configfs NCM, pinned Gaia 4509f6b) for the ZERO 3E and the Cubie A7S; addresses from the board id and serial; the board-id check (needs B15, B16, B19, B22). **Done** on next: 65845581, e53afe34
- [x] [B16](docs/prs/B16.md) Each family's kernel trimmed to what its boards use, stripping on, and dtbs built with symbols (wave 5; needs B2, B3, B14; Lemnos 4c6678f3 kernel doc). **Done** on next: 5ff282f6, d2ec7bec
- [x] [B25](docs/prs/B25.md) Every kernel fragment line takes, checked in the gate (wave 6; needs B16, B24). **Done** on next: b8b71845, 68606f5b
- [x] [B42](docs/prs/B42.md) The board answers for its hostname by mDNS on lemnos0 (needs B24, B41). **Done** on next: Orion mDNS on lemnos0 and end0 (`df6153f7`), `orion-node-name` + `scripts/check-runtime-hostname.py` + `scripts/check-mdns-responder.py` (`9f6ebf8f`), and live board mDNS resolution proven via `scripts/board-check/board-check.py` (`GREEN mdns`: `raze-b00a37bc.local` on Raze #1 `172.31.12.81` and `raze-3b10f9c1.local` + `photonvision.local` on CM5 `3b10f9c1` `172.31.137.177`, 2026-12-02).
- [x] [B43](docs/prs/B43.md) check-devices checks the board's DHCP server against the lemnos0 scheme (needs B24). **Done** (2026-11-30): scripts/check-devices.sh runs `scripts/check-lemnos0-address.py --devices` on its product view: for every product whose product.toml names lemnos0-addressing (flasher-bcm2712, raze-base, zero-3e-bench), the shipped script is run for every serial vector and its network file's server is checked: `DHCPServer=yes`, the pool exactly the /29's hosts minus the board's address, `DefaultLeaseTimeSec` (and any `MaxLeaseTimeSec`) the conf's `lease_seconds`, `EmitRouter=no` and `EmitDNS=no`. A refusal names the product, the file and the key. Nine planted network files (one per refusal) are refused in the script's self-test; with each check turned off its plants pass (pool 3, lease 1, route/DNS 2). check-devices' self-check plants a 600 s lease in the shipped script, and fails when the rule refuses nothing.
- [x] [B44](docs/prs/B44.md) Every product's console follows the security switch: off is an open root console, on requires a login and never an empty password (needs B13; rewritten 2026-11-23 by the coordinator's ruling). **Done** on next (`9f6ebf8f`): `scripts/check-console-gate.py` checks every merged product under `devices/products/` carrying `system-security` and a getty, plus `--self-test` wired in `scripts/gate.sh`.
- [x] [B45](docs/prs/B45.md) check-devices runs lemnos-ctl validate on every board file (needs B20, B18). **Done** (2026-11-30): scripts/check-devices.sh builds lemnos-ctl at the products' Lemnos commit and validates every board file; Raze and ZERO 3E pass. The ROCK 4D and ROCK 5C `.pending.toml` files are refused (every entry is commented out, so Lemnos finds no `format`): notes, owned by those boards' bring-up when the files go live.
- [x] [B46](docs/prs/B46.md) build-product.sh --build-mode and --medium (needs B22). **Done** on next: 999790a9 (scripts/build-product.sh --build-mode clean|dev-reuse and --medium) (checked 2026-11-23 against origin/next a98a2cf6).

## C. One board driver

Every job on a board through the Orion client, against a simulated node.

- [x] [C1](docs/prs/C1.md) Connect, discover and identify (wave 3; needs A1, A4). **Done** on next: f3d6a065, 45f4b79c. Note: Branch-only origin/pr/C1 head 34dee858 is not an ancestor of next; its own commits are board-data, not the driver, and the driver content …
  Open (2026-11-23): cubie-a7s-bench exists only on origin/pr/C1 (34dee858; 19 commits not on next, 14 of them touching cubie-a7s-bench). It is rebuilt on next before G5.
- [x] [C2](docs/prs/C2.md) Readings and logs (wave 4; needs C1, A10). **Done** on next: dcc54b1e, 5173ef08
- [x] [C3](docs/prs/C3.md) Actions (wave 4; needs C1, A10). **Done** on next: ee2cbc6a, d6873262
- [x] [C4](docs/prs/C4.md) Files (wave 4; needs C1, A10). **Done** on next: 65fcd9d6, b7cfe61c
- [x] [C5](docs/prs/C5.md) Slots and updates (wave 5; needs C3, C4, A7, X1). **Done** on next: 4167bbea, 931a9b11
- [x] [C6](docs/prs/C6.md) Trial and confirm watch (wave 6; needs C5). **Done** on next: d4980aa4, 17afe516
- [x] [C7](docs/prs/C7.md) Board data: backup, restore, files (wave 5; needs C4). **Done** on next (`9d59cfea`, pipelined + `Known` push speedup in `556d132f`): `crates/drivers/board-data` (`atlas-board-data`) over Orion file roots, proven on `SimNode` and live Raze #1.
- [x] [C8](docs/prs/C8.md) SSH and the recovery shell (wave 4; needs C1, A10). **Done** on next: 544d0d03, 2817b81e
- [x] [C9](docs/prs/C9.md) NetworkTables viewer (wave 4; needs C1). **Done** on next: 2b171f8c
- [x] [C10](docs/prs/C10.md) Identity facts as Lemnos publishes them (wave 4; needs C1, A10). **Done** on next: c760cfcd, 17ae39ac
- [x] [C11](docs/prs/C11.md) The device description as Lemnos sends it (wave 4; needs C2). **Done** on next: 53a8ee94, 698030b7

## D. Flashing

Our own loader for every chip family, then the flasher image, then an ordinary update.

- [x] [D1](docs/prs/D1.md) USB transport, hotplug and ids (wave 2; needs A1). **Done** on next: 3c28a32a
- [x] [D2](docs/prs/D2.md) Raspberry Pi USB boot (wave 3; needs D1). **Done** on next: 0309989b
- [x] [D3](docs/prs/D3.md) Rockchip maskrom and loader (wave 3; needs D1). **Done** on next: 177a93c7
- [x] [D4](docs/prs/D4.md) Kendryte K230 burn (wave 3; needs D1). **Done** on next: 917cd9bf
- [x] [D5](docs/prs/D5.md) Allwinner FEL (wave 3; needs D1). **Done** on next: f131517e
- [x] [D16](docs/prs/D16.md) FEL: an AArch64 thunk for the A733 (needs D5; untested on board). **Done** on next: ec718494, 742282e8. Note: Untested on a board, as the TODO line says.
- [x] [D19](docs/prs/D19.md) atlas-rpiboot boots a real BCM2712; first, since D6 stands on it (needs D2; board step on Raze #2). **Done** on next (came in with pr/F3-PM2): aa2565e0, 9d5fd9b0. The board step on Raze #2 passed 3 of 3.
- [x] [D6](docs/prs/D6.md) Flash a blank board (wave 6; needs C5, B9, D2, D3, D10, D11, D12, D13, D15). **Done** (BCM2712/Raze) on next: `aabe2074`..`11745afd`, `ce6223ba`, compact MBR images (`8028bf7f`), `atlas flash --lemnos-flasher` live-proven end-to-end on brand-new CM5 `3b10f9c1` (`60.54 s` write + on-board SHA-256 verify + `system.reboot.reboot`, 2026-12-02), and opt-in `--wipe` flag in `atlas flash` (non-Raze `flasher-rk35xx` stays parked under B9).
- [x] [D7](docs/prs/D7.md) Disk writer and its helper (wave 2; needs A1). **Done** on next: 36a82285
- [x] [D18](docs/prs/D18.md) Writing a card on Windows and macOS, as far as it can be proven here (needs D7; host test: docs/host-tests/disk-writer.md). **Done** on next: 6516193f, e035e81b. Note: Windows/macOS proof is only as far as the brief says (CI in G9).
- [x] [D8](docs/prs/D8.md) UBI images for NAND boards (wave 2; needs A1). **Done** on next: bcb99680
- [x] [D9](docs/prs/D9.md) Slot bundles from the image (wave 3; needs A7). **Done** on next: 612af214
- [x] [D10](docs/prs/D10.md) Fastboot client (wave 3; needs D1). **Done** on next: 6ad6634f
- [x] [D11](docs/prs/D11.md) Read a slot out of the first-flash image (wave 4; needs D9). **Done** on next: 5481c8d5
- [x] [D12](docs/prs/D12.md) Find a board's Orion link over USB by its interface string (wave 4; needs D1, A8). **Done** on next: d184b333
- [x] [D17](docs/prs/D17.md) atlas-usb hands out a claimed link as a read/write pair (wave 5; needs D12). **Done** on next: bc21a127, 2a94889f
- [x] [D13](docs/prs/D13.md) slot.json schema 3, and the bundle made from the image (wave 5; needs D9, D11). **Done** on next: ed39d3cf
- [x] [D14](docs/prs/D14.md) Verity keys in the slot manifest, and the bundle from an image in one call (wave 6; needs D13). **Done** on next: 13d83259
- [x] [D15](docs/prs/D15.md) The first-flash manifest, made by Atlas from the image (wave 6; needs D11, D13). **Done** on next: f370e114, c9aba065. Note: Commit subjects carry "PROVISIONAL" markers, as the brief expects.

## E. Robot network and SystemCore

The robot's own devices, and Atlas installing its package on the controller.

- [x] [E1](docs/prs/E1.md) The robot's own devices (wave 3; needs A1, A3). **Done** on next: 780542d8 (plus SystemCore USB gadget `172.27.0.1` / `172.26.0.1` discovery).
- [x] [E2](docs/prs/E2.md) Install on a SystemCore (wave 4; needs E1, C1, B8). **Done** on next: `crates/drivers/controller` (`.ipk` reader + pure-Rust `russh` `SshInstaller` + `SimController`) and `crates/tools/gateway` (`atlas-gateway` Orion provider + bounded image cache + detached `gateway.flash`).
- [x] [E3](docs/prs/E3.md) Through the SystemCore (wave 7; needs E2, D6, X6). **Done** on next: `crates/drivers/controller-reach` (`list_behind`, `select_target`, detached `start_flash`/`attach_flash`/`wait_flash`, `request_usb_boot`/`wait_for_board`, proven on two simulated Orion nodes + simulated USB bus).
- [x] [E4](docs/prs/E4.md) The SystemCore's page data (wave 5; needs E2, C2). **Done** on next: `crates/drivers/controller-info` (`NodeFacts`, resources, `boards` behind gateway, `gateway` flag).
- [x] [E5](docs/prs/E5.md) Install a product on a SystemCore (wave 5; needs E2, X4). **Done** on next: `crates/drivers/controller-products` (architecture-filtered `.ipk` catalog scanning, signature gating, install/update/remove offers; names no product in code).

## F. App and CLI

Mockups first, then a faster, cleaner app on the new core.

- [x] [F1](docs/prs/F1.md) Design language and mockups (wave 1; needs nothing). **Done** on next: 288c070e (docs/mockups/, docs/design-language.md). The mock-up differences still open are under "Now" (checked 2026-11-23 against origin/next a98a2cf6).
- [x] [F2](docs/prs/F2.md) The app shell (wave 3; needs A2, A3, A5). **Done** on next: 31a0fb42 (the app shell; scripts/ui-gate.sh checks that every command is async) (checked 2026-11-23 against origin/next a98a2cf6).
- [x] [F3](docs/prs/F3.md) Device list and discovery (wave 4; needs F1, F2, C1, A6). **Done** on next: 6754d638, c966c9ba (apps/desktop/src/lib/devices, e2e devices.spec.ts) (checked 2026-11-23 against origin/next a98a2cf6).
- [x] [F4](docs/prs/F4.md) The board page (wave 6; needs F3, C2, C3, C5, C7, C8). **Done** on next: readings, `system.stats/1` tiles, hardware, logs, actions, slots, Confirm/Roll back (`ed5b2b4b`), Terminal (`63f9c123`), Files & backup (`9319b678`), and camera preview (`156a30fe`).
- [x] [F5](docs/prs/F5.md) The flash flow (wave 7; needs F3, D6, D7). **Done** on next (`FLASH-PAGE-STEPS`, `42c32744` + gadget-linux host): all six `flash-flow` steps are wired in `apps/desktop/src/lib/flash/Flash.svelte` and proven end-to-end in click tests. Real-board boot-ROM proof is tracked under "Board checks owed".
- [x] [F6](docs/prs/F6.md) Robot and SystemCore pages (wave 6; needs F3, E1, E2, E4). **Done** on next: live `controller.*` RPCs (`status`, Orion/Gateway install & remove via pure-Rust `russh`, `.ipk` product catalog install/remove, `flash_behind`), unified Controller view in `apps/desktop/src/lib/robot/Systemcore.svelte`, USB SystemCore discovery (`172.27.0.1` / `172.26.0.1`), and E2E coverage in `e2e/robot.spec.ts`.
- [x] [F7](docs/prs/F7.md) Settings, keys and security (wave 4; needs F2, A7). **Done** on next: c04e4249 (trusted keys, the security switch, keep-last-N, the support bundle, settings.spec.ts) (checked 2026-11-23 against origin/next a98a2cf6).
- [x] [F8](docs/prs/F8.md) The CLI (wave 7; needs C5, D6, E2). **Done** on next: `crates/tools/cli` (`atlas`: `ls`, `flash`, `doctor` with `--gateway <orion-addr>` paths, cross-platform `controller status|install|remove|products|boards|flash`, `slots`, `last-boot`, `rollback`, `usb-boot`, `flasher`, `console`) and `crates/tools/next` (`atlas-next`).
- [x] [F9](docs/prs/F9.md) Packaging and self-update (wave 4; needs F2). **Done** on next: d1f44d60, 474dc880, 3abfc204, 0ce71655, c77f8f0c (bundles, scripts/deb-fast.sh, self-update in src-tauri/src/update.rs and crates/core/release/src/app_update.rs) (checked 2026-11-23 against origin/next a98a2cf6).

## G. Board runs and finish

Every job with real clicks on real boards, then docs and the lock.

- [ ] [G1](docs/prs/G1.md) Raze, direct (wave 8; needs F4, F5, B2, B9, X1, X2, X3; board run). **Not started**
- [ ] [G2](docs/prs/G2.md) Raze behind the SystemCore (wave 9; needs G1, F6, E3, X5, X6; board run). **Not started**
- [ ] [G3](docs/prs/G3.md) ZERO 3E (wave 8; needs F5, B3, D3; board run). **Not started**
- [ ] [G4](docs/prs/G4.md) ROCK 5C (wave 9; needs G3, B4; board run). **Not started**
- [ ] [G5](docs/prs/G5.md) Cubie A7 (wave 8; needs F5, B5, D5; board run). **Not started**
- [ ] [G6](docs/prs/G6.md) Luckfox (wave 8; needs F5, B6, D8; board run). **Not started**
- [ ] [G7](docs/prs/G7.md) K230D (wave 8; needs F5, B7, D4; board run). **Not started**
- [ ] [G8](docs/prs/G8.md) Docs, lock, hand-over (wave 10; needs G1, G2, G3, F8, F9). **Partly**: `docs/guide/` operator/user guide landed (`bc493976`); final lock and hand-over wait on board runs.
- [x] [G9](docs/prs/G9.md) What must build on Windows and macOS is checked in CI (needs nothing; native CI on windows-latest and macos-latest; scripts/check-portable.sh). **Done** on next: 8d586b49, 9e1e9328
