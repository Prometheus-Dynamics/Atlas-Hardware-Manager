# Atlas `next`: the PR list

Every PR has a brief in `docs/prs/`. `python3 scripts/pr-status.py` shows what is ready.
Needs named `X<n>` are outside blocks, listed in `docs/design.md`.

Status of every item, checked on 2026-11-22 against `origin/next` f9daf4c2 and every `origin/pr/*` branch. On 2026-11-23,
every open row was checked again against `origin/next` a98a2cf6, and the work in hand is listed under "Now":
- **Done**: the brief's deliverables are on `next`; the landing commits are named.
- **Partly**: names what is missing, including work that exists only on an unmerged branch.
- **Not started**: nothing of it is on any branch.

Totals: 65 done, 13 partly, 14 not started, 2 obsolete (94 items: the 88 of 2026-11-22 and the six added that day,
B42-B46 and D19). Every row that was not done was checked again on 2026-11-23 against its brief and origin/next
a98a2cf6. `[~]` marks an obsolete row.

## Now (2026-11-30)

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
- [ ] **The eMMC write on Raze #2 through the flasher**: Raze #2 is parked. The protocol-2 flasher wrote and read back
  Raze #1's eMMC with no hands on 2026-11-29; Raze #1 is on hold (USB, see `atlas doctor usb`). **Waits** for a board.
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
- [ ] **A trial's restart is not waited for on the board page**: after Trial, `/ready` can take a read made while the
  board still says `rebooting` (the sim's trial answers, then restarts), so under starvation the page still shows the
  old running slot past the 8 s drawing bound (ui-starve 2026-11-30, board.spec "a trial on an unhealthy board falls
  back"). The slots status's `state` (`rebooting`) is not read by the app today; keying ready on it, or on the
  board's boot record gaining the trial's entry, would close it. **Not started.**
- [ ] **The app's fixed deadlines on the board path** (coordinator 2026-11-30, from the ui-starve diagnostic): on a
  starved computer the app's own deadlines fired. Once an install failed with "the board did not confirm that
  system.slots.install_file started … timed out", and once a trial was not running when Roll back was asked. On a
  person's busy laptop that is a real failure, not a test artifact. List each fixed deadline on the board path (Orion
  calls, slot calls, install start, trial follow, reconnect, busy-retry bound), and for each say whether it should
  scale, retry, or stay, and why. **Not started.**
- [ ] **Board checks owed** (each one run when the boards are back):
  - `atlas flash` through the flash flow, on a Raze: one image written, read back and restarted (FLASH-PAGE-STEPS
    stage 1 moved it onto the flow; its fake-host tests show the same lines and outcome as before).
  - The app's Flash page on a Raspberry Pi gadget board (a Raze): found on USB in its boot ROM, flashed, restarted, and
    booted once the scan sees it run the slot. Unproven on a board: that the boot ROM's USB serial is the tail of the
    serial the running board reports (the first boot's match), the console restart from the app, and the boot files'
    first fetch from the app (reqwest). Waits for the user's USB fix.
- [ ] **Converge or retire** (coordinator 2026-11-30):
  - `atlas flasher` (protocol 2, `crates/flash/flasher*`, docs/flasher.md): a flasher that runs on the board over a
    vendor USB interface. What it is for today: health (eMMC life time), a read of any range, the data backup, the
    write and `reboot --into emmc|usb-boot`, all in one boot with no button after the first; proven on Raze #1
    2026-11-29. The frozen Raze #1 routine (target/flasher-pv1494) uses it. **Ruling 2026-11-30: hold.** Nothing
    changes while the Raze #1 hold stands. Whether eMMC health, range reads, the data backup and `reboot --into` are
    product board jobs is on the user's list.
  - D6 Lemnos first flash (`crates/board/first-flash`: `system.flash/1` over the Orion bridge on a flasher node). What
    it is for today: the flash flow's write against a board's own Lemnos, proven in Gaia's board QEMU profile
    (`examples/emulated_flash.rs`); its handover is unproven on a board, and the simulated Orion core cannot stand in
    for it (it always says `state = running` and commits files with no words). **Ruling 2026-11-30: converge.** It
    already implements the flow's `Flasher` seam, though nothing registers it. It is the only step-4 writer in code
    for a family without a storage gadget (Rockchip is refused at step 4, and crates/flash/rockchip has no image
    write). Registering it waits for a flasher image per family (B9 rk35xx) and boards to prove the handover.
- [ ] **Board page rulings (2026-11-23):** the log time and Last boots came with Confirm / Roll back. Open: the
  readings lead with temperature, power and current, then Lemnos SYSTEM-STATS once it lands; camera fps later from
  Styx. The fallback row stays, recorded as a difference from the mock-up; the flash file's name is on its row, with
  its folder on a faint second line and no tooltip.
- [ ] **Terminal**: the Board page's Terminal tab still says "The terminal is not in this build". It needs a production
  carrier in atlas-access (C8), then the terminal widget. **Not started.**
- [ ] **B14 (mock-up row)**: the row being written is titled from the image's own version ("Slot 5 · 2026.11.14"),
  not the file's name, until the board gives an id. **Not started.**
- [ ] **Bus kind (mock-up F21)**: the Flash page's disk Bus column comes from the disk's own bus ("card reader ·
  removable", "USB 3 · removable"), not the link's label. **Not started.**
- [ ] **RAZE-DEV-PRODUCT**: a dev variant of raze-base that never ships, unsigned, its slots device with
  `signature = "not-required"`, so `--until raze-base::bundle` runs without the bench seed. **Not started.**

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
- [ ] [B6](docs/prs/B6.md) Luckfox Pico Pro and Aura (wave 2; needs B1). **Partly**: devices/families/rv11xx is not on next. The brief's family is missing from the baseline. Not in PR-merged form.
- [ ] [B7](docs/prs/B7.md) K230D Zero and AI-CAM (wave 2; needs B1). **Partly**: devices/families/k230 is not on next. The K230D bring-up products are not on next.
- [ ] [B8](docs/prs/B8.md) SystemCore and robot devices (wave 2; needs B1). **Partly**: devices/products/systemcore-package is not on next.
- [ ] [B9](docs/prs/B9.md) The flasher image, per family (wave 3; needs B2, B3). **Partly**: flasher-bcm2712 is on next (aabe2074, through D6). flasher-rk35xx is missing; origin/pr/B9 b2efaf42 is not merged (checked 2026-11-23 against origin/next a98a2cf6).
- [x] [B10](docs/prs/B10.md) App data for every board (wave 3; needs A6, B1). **Done** on next: c2720db3
- [x] [B11](docs/prs/B11.md) Bring-up products for the ROCK 5C and ROCK 4D (wave 4; needs B4). **Done** on next: 5edb759c. Note: Brief path devices/pending/rock-*-bringup is not used; a38e2070 (B22) moved them out of pending to products. Recorded as the moved location.
- [~] [B12](docs/prs/B12.md) Allwinner A733: a candidate source tree, and a bring-up product for the Cubie A7 boards (wave 4; needs B5). **Obsolete**: PADS bf46b1c8 deleted cubie-a7-bringup ("superseded by the A7S board's own statement"). The A733 sources and sun60i landed (b08ea1e6, 23902f97, e05de9ea) (checked 2026-11-23 against origin/next a98a2cf6).
- [ ] [B13](docs/prs/B13.md) The bring-up and base consoles, and the SSH host key on the data partition (wave 5; needs B11). **Partly**: dev-bringup-hostkey landed (7b9c2f59); devices/pending was removed (a38e2070). Open: the Raze kernel console. Ruled 2026-11-23: console=serial0,115200 (no tty1); the old mask rule goes if the switch-gated getty drop-in covers it, proved by the gate check. Not yet written (raze.fragment:86 still says OPEN) (checked 2026-11-23 against origin/next a98a2cf6).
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
- [ ] [B42](docs/prs/B42.md) The board answers for its hostname by mDNS on lemnos0 (needs B24, B41). **Partly**: Orion mDNS on lemnos0 and end0 is on next (df6153f7, 30-raze-ways-in.conf). Missing: the hostname-from-node-name step (in pr/pin15), the check-devices refusal for mDNS without a responder, and the board proof (checked 2026-11-23 against origin/next a98a2cf6).
- [x] [B43](docs/prs/B43.md) check-devices checks the board's DHCP server against the lemnos0 scheme (needs B24). **Done** (2026-11-30): scripts/check-devices.sh runs `scripts/check-lemnos0-address.py --devices` on its product view: for every product whose product.toml names lemnos0-addressing (flasher-bcm2712, raze-base, zero-3e-bench), the shipped script is run for every serial vector and its network file's server is checked: `DHCPServer=yes`, the pool exactly the /29's hosts minus the board's address, `DefaultLeaseTimeSec` (and any `MaxLeaseTimeSec`) the conf's `lease_seconds`, `EmitRouter=no` and `EmitDNS=no`. A refusal names the product, the file and the key. Nine planted network files (one per refusal) are refused in the script's self-test; with each check turned off its plants pass (pool 3, lease 1, route/DNS 2). check-devices' self-check plants a 600 s lease in the shipped script, and fails when the rule refuses nothing.
- [ ] [B44](docs/prs/B44.md) Every product's console follows the security switch: off is an open root console, on requires a login and never an empty password (needs B13; rewritten 2026-11-23 by the coordinator's ruling). **Partly**: raze-base's getty gate and scripts/check-console-gate.py are on next. The check covers raze-base-files only, not every product.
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
- [ ] [C7](docs/prs/C7.md) Board data: backup, restore, files (wave 5; needs C4). **Not started**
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
- [ ] [D6](docs/prs/D6.md) Flash a blank board (wave 6; needs C5, B9, D2, D3, D10, D11, D12, D13, D15). **Partly**: on next (came in with pr/F3-PM2), aabe2074 to 11745afd and ce6223ba. That covers the bcm2712 flasher product, its way in, its /init and way back, and the whole flash in emulation. Missing: the refresh and the Raze #2 eMMC write listed under "Now".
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

- [x] [E1](docs/prs/E1.md) The robot's own devices (wave 3; needs A1, A3). **Done** on next: 780542d8
- [ ] [E2](docs/prs/E2.md) Install on a SystemCore (wave 4; needs E1, C1, B8). **Not started**
- [ ] [E3](docs/prs/E3.md) Through the SystemCore (wave 7; needs E2, D6, X6). **Not started**
- [ ] [E4](docs/prs/E4.md) The SystemCore's page data (wave 5; needs E2, C2). **Not started**
- [ ] [E5](docs/prs/E5.md) Install a product on a SystemCore (wave 5; needs E2, X4). **Not started**

## F. App and CLI

Mockups first, then a faster, cleaner app on the new core.

- [x] [F1](docs/prs/F1.md) Design language and mockups (wave 1; needs nothing). **Done** on next: 288c070e (docs/mockups/, docs/design-language.md). The mock-up differences still open are under "Now" (checked 2026-11-23 against origin/next a98a2cf6).
- [x] [F2](docs/prs/F2.md) The app shell (wave 3; needs A2, A3, A5). **Done** on next: 31a0fb42 (the app shell; scripts/ui-gate.sh checks that every command is async) (checked 2026-11-23 against origin/next a98a2cf6).
- [x] [F3](docs/prs/F3.md) Device list and discovery (wave 4; needs F1, F2, C1, A6). **Done** on next: 6754d638, c966c9ba (apps/desktop/src/lib/devices, e2e devices.spec.ts) (checked 2026-11-23 against origin/next a98a2cf6).
- [ ] [F4](docs/prs/F4.md) The board page (wave 6; needs F3, C2, C3, C5, C7, C8). **Partly**: the page is on next (pr/F-app, f986c421). Missing: the terminal (needs a production carrier in atlas-access), Files and backup (C7), the camera preview (checked 2026-11-23 against origin/next a98a2cf6). Confirm/Roll back landed as ed5b2b4b (2026-11-30).
- [ ] [F5](docs/prs/F5.md) The flash flow (wave 7; needs F3, D6, D7). **Partly**: the page is on next (pr/F-app, f986c421), as far as the loader. Missing: steps 4-6 ("not in this build", Flash.svelte:95, :301-305), which come with the D6 refresh (checked 2026-11-23 against origin/next a98a2cf6).
- [ ] [F6](docs/prs/F6.md) Robot and SystemCore pages (wave 6; needs F3, E1, E2, E4). **Partly**: the pages are on next. Missing: the install offer is read-only ("Orion and Lemnos not in this build", Systemcore.svelte:132); it needs E2 and E4 (checked 2026-11-23 against origin/next a98a2cf6).
- [x] [F7](docs/prs/F7.md) Settings, keys and security (wave 4; needs F2, A7). **Done** on next: c04e4249 (trusted keys, the security switch, keep-last-N, the support bundle, settings.spec.ts) (checked 2026-11-23 against origin/next a98a2cf6).
- [ ] [F8](docs/prs/F8.md) The CLI (wave 7; needs C5, D6, E2). **Partly**: the CLI is crates/tools/next (atlas-next: list, install, trial, confirm, remove, usb-boot). Missing from the brief: ls, flash, doctor, last-boot, rollback, and the gateway paths (E2) (checked 2026-11-23 against origin/next a98a2cf6).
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
- [ ] [G8](docs/prs/G8.md) Docs, lock, hand-over (wave 10; needs G1, G2, G3, F8, F9). **Partly**: docs/guide/ absent on every ref; the hand-over docs are not written.
- [x] [G9](docs/prs/G9.md) What must build on Windows and macOS is checked in CI (needs nothing; native CI on windows-latest and macos-latest; scripts/check-portable.sh). **Done** on next: 8d586b49, 9e1e9328
