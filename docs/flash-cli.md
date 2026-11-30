# `atlas flash`: a board's eMMC from the command line, no root

`atlas` (crates/tools/cli) writes an OS image to the eMMC of a board in USB boot, or copies its data partition
off read-only. It needs no root and no sudo. Installing the package is the only root step: it installs the udev rule
`/usr/lib/udev/rules.d/61-atlas-flash.rules`, and its post-install script makes udev apply it.

## Write an image

```
atlas flash --image <file.img | file.img.xz> --board <serial | /dev/disk/by-id/…> [--sha256 <hex>] [--no-restart] [--json]
```

1. The user holds the board's boot button and plugs it in, so it shows as a USB boot ROM.
2. `atlas` boots the ROM into the storage gadget, Raspberry Pi's `mass-storage-gadget64`. Its files come from
   Raspberry Pi's usbboot at one commit, each pinned by sha256 (`crates/tools/cli/src/usbboot.rs`). The package
   does not carry them: the first flash fetches them into `~/.cache/atlas/usbboot/<commit>`, and later flashes
   read them from there. Every use checks each file's sha256 again; a cached file that changed is fetched again.
   With no network on the first flash, the error lists the three files with their URLs and sha256. Download them
   on another computer into one folder and pass it with `--boot-files <folder>` (or `ATLAS_USBBOOT_DIR`); each file
   is checked against its pin and nothing is fetched. A folder already laid out the way atlas-rpiboot reads it
   (`2712/bootcode5.bin`, `boot.img`, `config.txt`) is taken as it is. `atlas` then waits for the gadget's disk.
3. `--board` gives the boot ROM's serial, or the gadget's longer serial, or its by-id link. The disk is taken only
   when it meets all of these:
   - it is on the boot ROM's USB port;
   - its serial ends with the ROM's serial;
   - its USB id is one of the catalog's storage-gadget ids.
   A `/dev/sdX` name is refused, because it could be any disk.
4. `atlas` refuses to write when any of these is true. In every case nothing is written.
   - The disk is mounted.
   - The disk is not removable.
   - This user cannot open it. The error names the udev rule.
5. The write (atlas-disk's writer) decodes `.xz` as it goes and verifies as it writes. After the write, `atlas`
   reads the whole length back from the disk and checks that its sha256 equals the image's. `--sha256` also checks
   the image against the hash you name.
6. Unless `--no-restart`, the gadget restarts through its serial console, and the board boots from its eMMC.

## Copy the data partition off (read-only)

```
atlas flash --backup-data <new dir> --board <serial | by-id> [--path /data/<dir>] [--data-label lemnos-data | --data-part <n>]
```

- The board is found and booted the same way as for a write.
- The disk is opened read-only. The data filesystem is found by its ext4 label (default `lemnos-data`) or by its
  partition number. Its files are copied with `debugfs -c` (`rdump`), which never writes.
- The default `--path /data` copies everything on the partition. A whole-/data copy also saves the boot partition
  (p1) raw, as `p1.img`. That keeps the boot records the board's boot counting writes there (tryboot, restart
  counts). A RAM-only record (pstore) cannot be reached this way: the gadget boots its own kernel.
- The new directory gets a `SHA256SUMS` of every copied file. A directory that already exists is refused.
- The tests (crates/tools/cli/tests/flash.rs) prove that nothing is written: the disk node is read-only (0400), and
  the disk's sha256 is the same before and after the copy.

## Read a running board's state (read-only)

```
atlas console --board <serial> slots|watchdog|uptime
```

This asks the shell on the board's USB gadget serial console (ACM) one fixed question and prints the answer and its
exit status. The questions are `lemnos slots info`, lemnosd's lines from this boot's journal that name the watchdog or
its feed, and `uptime`. Nothing else can be typed, so the command never writes or changes anything on the board.
- The port is the ACM tty of the one USB device whose serial ends with `--board`, and never this host's own console.
- The host side of the port is set to raw first. A tty's default echo would send the board's output back into its
  shell as input.
- If the console asks for a login, Atlas stops after the first Enter and types nothing else. It never logs in.
- The shell's answer is framed by markers the shell works out itself (`$((40+2))`), so the echo of the typed line is
  never taken for an answer.

It exists for the first eMMC boot of a new image (coordinator ruling, 2026-11-29): the PC has no network to the
board's gadget, and the slot report and the watchdog feed must still be shown. The code is
`crates/tools/cli/src/board_console.rs`.

## Access

The rule gives the logged-in user (`uaccess`) these:
- the boot ROM (`0a5c:2712`);
- the storage gadget's whole disk (`0a5c:0104`);
- the gadget's serial console.

It keeps udisks off the gadget's partitions, so the desktop does not mount them while they are being written. It
gives nothing to other USB disks. dev's `60-atlas-usbboot.rules` gave the gadget's disk to nobody. A hand copy of
that file in `/etc/udev/rules.d` would shadow a file of the same name, so the new rule has its own name.

## Outcome

`--json` prints one JSON line at the end with:
- the disk and its port, and the gadget's serial;
- the bytes written, the image's sha256 and the read-back's sha256;
- whether the board was restarted;
- for a backup, the files copied and the manifest.
