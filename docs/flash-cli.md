# `atlas flash`: a board's eMMC from the command line, no root

`atlas` (crates/tools/cli) writes an OS image to the eMMC of a board in USB boot, or copies its data partition
off read-only. It needs no root and no sudo. Installing the package is the only root step: it installs the udev rule
`/usr/lib/udev/rules.d/61-atlas-flash.rules`, and its post-install script makes udev apply it.

## Write an image

```
atlas flash --image <file.flash | file.img.xz> --board <serial> [--lemnos-flasher <folder>] [--sha256 <hex>] [--no-restart] [--json]
```

The whole disk is written through **the Lemnos flasher**: a small system `atlas` starts in the board's RAM, which says
which kind of board it is for, refuses an image for another kind, writes the disk and verifies it on the board. Its
folder (`boot.img`, `config.txt`, `bootfiles.bin`) is made by the image's build. `atlas` takes the first of these, and
refuses before anything is sent when there is none (`crates/board/first-flash/src/folder.rs`):

1. `--lemnos-flasher <folder>`, or `ATLAS_LEMNOS_FLASHER_DIR`;
2. `lemnos-flasher` beside the image, or beside the folder it is in;
3. `lemnos-flasher` in `~/.local/share/atlas` (`$XDG_DATA_HOME/atlas`);
4. `/usr/lib/atlas-hardware-manager/usbboot/lemnos-flasher`.

The app's Flash page looks in the same places, except beside the image, when it starts; with none it shows the board
and refuses the flash. No Atlas package carries a flasher yet.

### For recovery: the storage gadget

```
atlas flash --storage-gadget --image <file.img | file.img.xz> --board <serial | /dev/disk/by-id/…> [--wipe] [--boot-files <folder>]
```

**No board check is made**: none of our code runs on the board, so an image for another board is written all the same.
Only `--storage-gadget` chooses it; `--wipe`, `--boot-files` and a by-id disk name are refused without it.

1. The user holds the board's boot button and plugs it in, so it shows as a USB boot ROM.
2. `atlas` boots the ROM into the storage gadget, Raspberry Pi's `mass-storage-gadget64`. Its files come from
   Raspberry Pi's usbboot at one commit, each pinned by sha256 (`crates/flash/gadget-linux/src/usbboot.rs`). The
   package does not carry them: the first flash (here or in the app) fetches them into `~/.cache/atlas/usbboot/<commit>`, and later flashes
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

These steps are the flash flow's (`crates/core/flash-flow`), the one engine the app's Flash page runs too: the boot is
its loader, the gadget's disk its flasher, the write and read-back its write, and the restart its first boot. The
storage-gadget seams are `crates/flash/gadget-flash`; this computer's part of them (sysfs, the udev rule's access,
rpiboot, the console) is `LinuxGadgets` in `crates/flash/gadget-linux`, which the app's Flash page uses too, for a
Raspberry Pi boot ROM it finds on USB. Where the page waits and tries again, `atlas flash` stops at the first failure
and prints it, as it always has. It does not watch the board's first boot; the page does (the scan seeing the board
run the slot written).

## A board named by its serial: the board's state chooses the way

```
atlas flash --image <file.flash> --device <serial> [--lemnos-flasher <boot set>] [--fresh] [--no-restart]
```

With `--device <serial>`, `atlas` first reads what the board says about itself over Orion (signed by its own key, no
pin, at most 10 s), at the address the serial gives (the Lemnos flasher's address scheme), unless the board is in USB
boot (its boot ROM or its storage gadget) on this computer. `crates/tools/cli/src/flash_choice.rs` has the rules:

- **The slot.** A board that answers as `running`, is the board named, is of the image's board and offers
  `system.slots/1` takes the image's slot through `system.slots`: `atlas slots <board> install <image>`, then
  `atlas slots <board> trial <slot>` (with `--no-restart`, the install only). The data partition, the board's Orion
  identity, its settings and its saved time stay. This is the pin rule's path: a board not pinned here, or answering
  with another key, is refused (exit 3) and nothing is written. The LED ring is dark while the install and the trial
  run, and put back after (below).
- **The whole disk.** A board in USB boot, one that answers as the Lemnos flasher, a running board of another product
  than the image's (unless `--keep-data`), and any board with `--fresh`, takes the first flash above. A `.flash` image is the whole disk, its data partition included: what the eMMC held is replaced, `/data` and the Orion
  identity with it. One line says so before the write, naming the slot the board runs and its key's fingerprint when it
  answered. Nothing asks. A running board is restarted into its boot ROM first (`atlas usb-boot`), and `atlas` waits up
  to 90 s for it there.
- **Refused.** A board that answers with another serial, or that is not of the image's board: nothing is sent, and
  `--fresh` does not lift it. And a board that leaves out a fact the whole disk would follow from: no answer, no
  serial, no state, no board, or no `system.slots` in what it offers. A missing fact never chooses the whole disk; the
  table in `flash_choice.rs` has each fact, with a test. `--fresh` lifts it, except for the serial and the board.

Whether the image is for the board, when the board is in USB boot:

- **The Lemnos flasher** says which kind of board it is (`family`, its board file's `[board] id`). Atlas sends nothing
  until it has, and refuses when the image is for another kind; the flasher refuses such an image itself too. But that
  is the board the flasher was built for, not the one it runs on: started on another board with the same chip, it still
  says its own. **Not covered yet**; Lemnos is to have the flasher prove it by the board's own chips (2026-12-10).
- **The storage gadget** says nothing about the board, so there **nothing checks it**. That is why only
  `--storage-gadget` chooses it.

## The LED ring dark during board work

```
atlas leds <orion address> dark
```

On the bench the LED ring pulls a board's supply down (user ruling, 2026-12-05), so every Atlas board session darkens
it at its start and puts back what was there at its end, also when the run fails (`crates/board/actions/src/leds.rs`).
The way is Lemnos's: the device that carries `indicator/1` with `pixels/1` takes one owner's frames on its application
layer. Atlas draws an all-dark frame, holds the layer while its session lasts (again after the board restarts), then
gives it up (`indicator/1` `release`); a session that ends without that is released by the board itself. Each step is
one line, with the ring's layer, pattern and brightness before and after.

- `atlas flash` does it around a slot install and its trial.
- `atlas leds <board> dark` does it for a board session another program runs: it holds the ring dark until its stdin
  closes. The board check runs it around all its items.
- It cannot darken a ring whose application layer another caller owns (an app drawing on the ring: the board answers
  BUSY), nor a state the board shows above that layer (the Lemnos flasher's write states among them). It says so.

## Read an image without a board

```
atlas image <file> [--sha256 <hex>]
```

Reads the file the way `atlas flash` does before it sends anything and prints the same line: board, slot, decoded
size, the decoded image's SHA-256, the stream, and `first-flash-signature=key <id>` or `=none`. That record is the
file's second stream, checked by the board in `system.flash/1`; it is not the slot's own signature inside the image.
Atlas names the record's key and does not verify it; the board does. `--sha256` is the decoded image's digest, not the
file's (`sha256sum` of a `.flash` file gives the file's). No port, board or network is touched.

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

## When the board does not show up

```
atlas doctor usb [--watch <seconds>]
```

A board in its boot ROM that never appears on USB leaves little trace: sysfs shows its port as `not attached`,
and the kernel's own view ("new high-speed USB device number 78" with no "New USB device found" after it) was
only in dmesg. `atlas doctor usb` reads what this user can read without root:

- sysfs (`/sys/bus/usb`): every controller (PCI address, id, driver, buses) and every port of its root hub and
  hubs, with `state`, `connect_type` and `over_current_count`, and the device on each. For `--watch` seconds
  (default 3) it samples the ports every 100 ms. A port that a device keeps trying (into `default` or
  `addressed` and back, never `configured`) or that drops from `configured` to `not attached` is named.
- the kernel log of the last 10 minutes: `journalctl -k`, else `/dev/kmsg`. When neither is readable it says
  so and why. Per port it counts the tries the kernel saw that never reached the device's descriptor, and its
  errors (descriptor read, address, enumerate, cannot enable, over-current), after the port's last good
  enumeration. A controller that died is named too.

For each port it flags, it says what it saw and what to do: another port (on another controller when there is
one), a data cable, a power cycle with the cable in, how many hubs are in the way, which controller the port is
on and what else that controller carries, and that recovering the controller (unbind and bind it again from
its driver, an administrator's action, or a reboot) disconnects all of those. It never prints a command to run
as root.

`atlas flash` prints the same report after it fails because the board was not on USB at all ("no board …").

The tests read a USB tree recorded from a PC (`crates/tools/cli/tests/fixtures/usb`, recorded with
`scripts/record-usb-sysfs.py`, which leaves serial numbers out) and that PC's real kernel log. The cases are a
healthy log, a boot ROM the kernel saw twice and never read (2026-11-30), descriptor-read errors (2026-11-29),
and the same errors cleared by a later good enumeration.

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
