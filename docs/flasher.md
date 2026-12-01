# `atlas flasher`: a board's eMMC through its own USB-boot flasher

`atlas flasher` boots a board in USB boot into a small flasher that runs on the board itself. It then talks to the
flasher's daemon over a vendor USB interface. One boot covers everything: health, reading, backup, write, verify and
reboot. It needs no root and no button after the first boot.

```
atlas flasher status --board <serial> [--boot-set DIR] [--timeout S]
atlas flasher backup --board <serial> --dest <new dir> [--data-label L | --data-part N] [--whole-disk]
atlas flasher read   --board <serial> --offset B --length B --out FILE
atlas flasher write  --board <serial> --image FILE.img
atlas flasher reboot --board <serial> --into emmc|usb-boot
```

**No backup unless one is asked for** (user rule, 2026-11-30). Nothing writes a backup on its own: `write` and
`atlas flash --image` never read the disk first, and dev runs never back up. `backup` copies the data partition (its
files, plus p1 raw) and reads only the partition table, each partition's first 4 KiB, p1 and the data partition. The
whole disk is read only with `--whole-disk`.

Every command does the same first steps:
1. If the board's boot ROM is on USB, `atlas` serves it the boot set and logs every file the ROM asks for. A round
   can end with the ROM resetting between its two stages before it asks for anything, or with an error opening the
   second stage while the ROM is still on its port (both seen on Raze #1 and #2 on 2026-11-29). `atlas` then serves
   the second stage again, for up to 3 rounds, and logs each round's events and outcome. A board whose second stage
   died comes back to its boot ROM by itself (Raze #2 did, 8.5 s after the reset, on 2026-11-29), so `atlas` waits up
   to 20 s for the same serial on any port and serves it again. If the ROM stays away, the error names the port and
   the hub chain (`vid:pid` at each tier). A file request that fails on the wire (EPROTO; seen on the first request
   to the second stage behind hub 1-4 on 2026-11-30) is asked again with the same backoff as a stall, until the
   round's stop.
2. `atlas` waits for the flasher (`1d6b:0104` with a vendor interface named `atlas-flasher`) and sends `hello`. A
   board whose serial does not end with `--board` is refused.
   With `ATLAS_FLASHER_IN_WRITE=<bytes>` (whole 512-byte packets), the hello asks the daemon to hand its IN
   endpoint at most that many bytes per write, instead of a whole frame (up to 1 MiB). This is an experiment for the
   2026-11-30 wedge; a daemon without the knob ignores it.
3. It prints `info`: the eMMC's size, name, manufacturer, `life_time` and `pre_eol_info`.

## The parts

- `crates/flash/flasher-proto`: protocol 2. Frames have an 8-byte header ('J' JSON or 'D' data, u32 LE length) and
  are at most 1 MiB. The requests are Hello, Info, Write{size, sha256} (raw), Read{offset, length}, Verify and
  Reboot{into}.
- `crates/flash/flasher`: the daemon. It is static aarch64 musl, about 650 KB stripped.
  - `read` opens the eMMC read-only.
  - `write` checks the image's SHA-256 as it writes.
  - `reboot usb-boot` arms the firmware's one-shot RPIBOOT (mailbox tag `0x0003808b` = 3 on `/dev/vcio`) before
    the reboot. If the firmware refuses, nothing reboots.
- `crates/flash/flasher-client`: the host side, built on nusb. It finds the board by serial, checks every read's count
  and SHA-256, and runs write, then verify, then reboot.
- `crates/tools/cli/src/flasher.rs`: the commands above.
  - `backup` copies the data filesystem's files with `debugfs -c`, as `atlas flash --backup-data` does, into
    `data/`. It also saves p1 raw as `data/p1.img` and writes `data/SHA256SUMS`. The ranges it reads go into a sparse
    scratch file at their own offsets, which is removed after.
  - `backup --whole-disk` first writes `emmc.img` (sparse) and `emmc.sha256` for the whole disk, and copies the files
    out of that image.

## When the link stops

On 2026-11-30, with Raze #1 on port 1-4.2 behind hub 1-4, the daemon's IN write sat in the kernel with no error on
either side, and the cause is open. The 2026-11-29 run, with the board alone on the bus, read 15.6 GB at 41 MB/s.
Record: `/mnt/nvme-wd/atlas/logs/flasher/r1-wedge-20261130/`. What each side does now:
- **The daemon queues at most 4 frames.** A read waits for room instead of loading the disk into RAM. Progress
  replies are dropped when the queue is full; the last one is always sent.
- **A new request stops a stream.** While a read waits for room, the daemon watches for a new request. When one comes,
  Atlas has stopped reading, so the daemon drops the queue, interrupts a stuck write (SIGUSR1, which ends the write
  with EINTR) and answers the request.
- **`hello` skips stale bytes.** The client drops everything up to a JSON frame starting `{"type":"hello"`. The
  leftovers of an earlier stream can hold bytes that look like a frame header, and they are never taken for a frame.
  Elsewhere, bytes that are no frame are skipped to the next possible frame start, and the skip is reported once.
- **A read with no data for 120 s says so.** The error gives the bytes that came, the wait, and the port and its hub
  chain.

## The boot set

The boot set is a directory with `2712/*` (the boot ROM's second stage), `config.txt` (`boot_ramdisk=1`) and `boot.img`.
- `boot.img` is the kernel, DTBs and initramfs of dev's raze-flasher bundle 11, which has booted on hardware. Its
  initramfs has one newc overlay appended, holding only `usr/bin/atlas-flasher`. The kernel lets a later archive
  override an earlier one.
- The bundle's `/init` does the rest:
  - it builds the configfs gadget (FunctionFS `flasher` plus ACM);
  - it respawns the daemon on `/dev/mmcblk0`;
  - it feeds the watchdog;
  - it keeps a root shell on the ACM console.

## Why these were carried from dev 675bd03

Each item needs a reason, so the reasons are listed here.
- **The daemon, the protocol and the client.** On next, `flasher-bcm2712` has no eMMC grant (D6.md), and
  `mass-storage-gadget64` cannot read health, reboot to the ROM or verify on the board. Only the board-side flasher
  gives all of these from one boot with no button. The user ruled on 2026-11-29 that "the right flasher" is needed
  for proper controls and debugging.
- **The session tests** (`flasher-client/tests/session.rs`). They run the real daemon session against the real
  client, with a file in place of the eMMC. They prove the guarantees: a read leaves a 0400 disk unchanged, a bad
  SHA-256 is caught, another board is refused, and a refused mailbox means no reboot.
- **dev's kernel and /init.** They are reused as built, not rebuilt. They have already booted on Raze hardware, and
  only the daemon changed.

## First hardware run (Raze #1, 2026-11-29)

- The ROM took the boot set in one round. The flasher answered 22 s later.
- The whole 15.6 GB eMMC read at 43 MB/s, and every backed-up file's SHA-256 verified.
- Logs: `/mnt/nvme-wd/atlas/logs/flasher/`.
