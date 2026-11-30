# `atlas flasher`: a board's eMMC through its own USB-boot flasher

`atlas flasher` boots a board in USB boot into a small flasher that runs on the board itself. It then talks to the
flasher's daemon over a vendor USB interface. One boot covers everything: health, reading, backup, write, verify and
reboot. It needs no root and no button after the first boot.

```
atlas flasher status --board <serial> [--boot-set DIR] [--timeout S]
atlas flasher backup --board <serial> --dest <new dir> [--data-label L | --data-part N]
atlas flasher read   --board <serial> --offset B --length B --out FILE
atlas flasher write  --board <serial> --image FILE.img
atlas flasher reboot --board <serial> --into emmc|usb-boot
```

Every command does the same first steps:
1. If the board's boot ROM is on USB, `atlas` serves it the boot set and logs every file the ROM asks for. A round
   can end with the ROM resetting between its two stages before it asks for anything, or with an error opening the
   second stage while the ROM is still on its port (both seen on Raze #1 and #2 on 2026-11-29). `atlas` then serves
   the second stage again, for up to 3 rounds, and logs each round's events and outcome. A board whose second stage
   died comes back to its boot ROM by itself (Raze #2 did, 8.5 s after the reset, on 2026-11-29), so `atlas` waits up
   to 20 s for the same serial on any port and serves it again. If the ROM stays away, the error names the port and
   the hub chain (`vid:pid` at each tier).
2. `atlas` waits for the flasher (`1d6b:0104` with a vendor interface named `atlas-flasher`) and sends `hello`. A
   board whose serial does not end with `--board` is refused.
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
  - `backup` writes `emmc.img` (sparse) and `emmc.sha256` for the whole disk.
  - It then copies the data filesystem's files out of that image with `debugfs -c`, as `atlas flash --backup-data`
    does. It also saves p1 raw as `p1.img` and writes `SHA256SUMS`.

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
