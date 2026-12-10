# Atlas CLI Reference (`atlas`)

The `atlas` binary (`crates/tools/cli`) shares the exact same session, slot, bundle, and flash engines as the Desktop App. All board communication uses Orion — no SSH commands or ad-hoc HTTP protocols.

## Cross-Platform Commands (Linux, Windows, macOS)

These commands talk to any reachable Orion board (`orion+tcp://<host>:9200` or `<host>:<port>`):

```bash
# Manage OS slots (delegates to atlas-next core)
atlas slots <device> list
atlas slots <device> install <image.flash | bundle>
atlas slots <device> trial <slot-id>
atlas slots <device> confirm <slot-id>
atlas slots <device> remove <slot-id>
atlas slots <device> rollback

# Inspect why the last boot ended
atlas last-boot <device> [--json]

# Roll back an unconfirmed trial slot (restarts into default slot)
atlas rollback <device> [--json]

# Restart a running board into USB boot (no boot button, no SSH)
atlas usb-boot <device> [--json]

# Manage a SystemCore controller (pure-Rust russh bootstrap + Orion queries)
atlas controller status <host> [--json]
atlas controller install <host> [--user root] [--password ...] [--catalog <dir>]
atlas controller remove <host> [--user root] [--password ...]
atlas controller products <host> [--catalog <dir>] [--json]
atlas controller boards <host> [--json]
atlas controller flash <host> --port <port> --image <image.flash>
```

**Exit codes (`slots`, `last-boot`, `rollback`, `usb-boot`):**
- `0` — completed
- `1` — refused or failed
- `2` — invalid arguments / usage
- `3` — board identity pin mismatch refused the connection
- `4` — outcome unknown after reconnect

## Linux USB Flashing & Recovery Commands

On Linux, `atlas` runs **without root or `sudo`** once `/usr/lib/udev/rules.d/61-atlas-flash.rules` is installed (the package post-install applies it via `udevadm`).

### List connected USB boards

```bash
atlas ls [--json]
```

Lists every board currently in USB boot ROM or exposing its storage gadget, with USB port path and serial.

### Flash an image (`atlas flash`)

```bash
# Through the Lemnos flasher, which checks that the image is for the board (picks the one board in USB boot)
atlas flash --image <file.flash | file.img.xz> [--device <serial>] [--lemnos-flasher <folder>] [--sha256 <hex>] [--no-restart] [--json]

# Recovery only: through the storage gadget. No check that the image is for the board
atlas flash --storage-gadget --image <file> --device <serial | by-id> [--wipe]
```

Key safety guarantees:
- The Lemnos flasher's folder is looked for beside the image, in `~/.local/share/atlas` and in the installed package; with none the flash is refused (see [flash-cli.md](../flash-cli.md)).
- `/dev/sdX` paths are refused; only a verified USB port + matching serial + catalog gadget ID is accepted.
- Mounted or non-removable disks are refused before writing a single byte.
- `.xz` / `.flash` images stream-decode during write and are verified by full read-back SHA-256.
- **No automatic backup:** `atlas flash` never writes a backup unless you explicitly run `--backup-data`.
- **`--wipe`** (with `--storage-gadget`): Compact MBR/GPT images skip trailing zero padding (~31 MiB compressed / ~255 MiB raw instead of 14.56 GiB). Pass `--wipe` only when you explicitly want to zero residual eMMC sectors past the image end.

### Read-only data backup (`atlas flash --backup-data`)

```bash
atlas flash --backup-data <new-dir> --board <serial | by-id> [--path /data/<subdir>] [--data-label lemnos-data | --data-part <n>] [--json]
```

Opens the gadget disk strictly read-only, copies `/data` via `debugfs -c`, saves `p1.img` raw on whole-`/data` backups, and writes `SHA256SUMS`.

### Diagnostics (`atlas doctor usb` & `atlas console`)

```bash
# Diagnose why a board is not enumerating on USB (no root required)
atlas doctor usb [--watch <seconds>]

# Read-only ACM serial queries on a running board (slots, watchdog, or uptime only)
atlas console --board <serial> slots|watchdog|uptime
```

**Exit codes (`ls`, `flash`, `doctor`):** `0` done, `1` failed, `2` usage, `3` no single matching board in USB boot.
