# Atlas User & Operator Guide

Atlas is the single UI (desktop app and the web UI that boards serve) and CLI for Prometheus Dynamics hardware: plug in a board over USB or reach it on the local network, inspect its health and telemetry, manage OS slots, and flash or recover it without SSH commands or manual IP math.

- **[Desktop App Guide](desktop.md)** — zero-math discovery, board observability, `system.stats/1` tiles, `F4` camera preview, slots, flashing, NetworkTables, and settings.
- **[CLI Reference (`atlas`)](cli.md)** — cross-platform Orion commands (Linux, Windows, macOS) and Linux USB flashing (`atlas flash`, D6 `--lemnos-flasher`, `--wipe`, `atlas flasher`, `atlas doctor usb`).
- **[Hand-Over: What `next` Replaces on `dev`](next-vs-dev.md)** — architectural changes and replacement checklist.

## Platform Support

| Platform | Orion Client Crates & `atlas` CLI (`slots`, `last-boot`, `rollback`, `usb-boot`, `https`) | Desktop App (`apps/desktop`) | USB Boot-ROM / Gadget Flashing (`atlas ls`, `flash`, `flasher`, `doctor`) |
| --- | --- | --- | --- |
| **Linux** (`x86_64`) | Supported | Supported (Tauri 2) | Supported (no root after installing `61-atlas-flash.rules`) |
| **Windows** (`x86_64-pc-windows-msvc`) | Supported (Orion `d409789e`) | Supported (build natively on Windows with MSVC) | Linux-only (`sysfs` / udev) |
| **macOS** | Supported (Orion `d409789e`) | Supported (build natively on macOS) | Linux-only (`sysfs` / udev) |

State and operator identity paths follow platform conventions automatically:
- **Linux:** `${XDG_STATE_HOME:-~/.local/state}/atlas` and `${XDG_CONFIG_HOME:-~/.config}/atlas/identity.key`
- **Windows:** `%LOCALAPPDATA%\atlas` (fallback `%APPDATA%\atlas` or `%USERPROFILE%\.atlas`)
- **macOS:** `~/Library/Application Support/atlas` (or `XDG_*` if set)

## Zero-Math Board Discovery

Plug a Lemnos/Orion board into a PC over USB or Ethernet — you do not need to compute IP addresses or edit static routes:

1. **USB-NCM (`172.31.x.y/29`):** Each board assigns itself a deterministic `serial-hash-v1` IPv4 address (`172.31.<hi>.<lo>.1`) and runs DHCP on its USB-NCM interface (`lemnos0`), handing the host a lease in the same `/29` subnet (`172.31.0.0/16`, excluding `172.31.250.0/24`). Atlas scans local interfaces via `if-addrs`, maps any host lease back to the board's `.1:9200` Orion peer address, and connects automatically.
2. **mDNS (`_orion._tcp.local.`):** Boards on Ethernet or Wi-Fi advertise `_orion._tcp.local.` with their hostname and port. Atlas discovers them automatically and surfaces both the resolved IP and the `<host>.local` name.
3. **Device identity:** Boards running Lemnos are keyed by `<family>:<serial>`. Any standard Orion node without Lemnos (such as a PC or third-party node) is shown normally by its Orion key fingerprint and offers all Orion features without being marked faulted.

## Ready-to-Flash Image Layout

Product images are built hermetically with Gaia, in HeliOS (its `scripts/build-product.sh <product> --out <dir>`). Two image formats are produced depending on the board:

- **`.flash` (signed multi-block XZ, slot-disk boards such as Raze / ZERO 3E):** One file serves both first-flash eMMC/SD writes and live slot installs (`atlas slots <addr> install <file>`). Every `scripts/build-product.sh` run verifies the slot mounts, users/IDs, set-id strip list, `libseccomp` / `CONFIG_SECCOMP_FILTER`, shipped script commands, and reads the slot back out of the `.flash` file via `atlas-bundle` to confirm byte-for-byte equality with the signed `.bundle`.
- **`.img` (raw GPT microSD image, bring-up / single-partition boards such as Luckfox Aura, K230D Zero, K230D AI-CAM):** Write directly to a removable microSD card after verifying `SHA256SUMS`.
- **Flasher boot sets (`flasher-bcm2712`, `flasher-rk35xx`):** RAM-only BusyBox initramfs running `lemnosd` + `lemnos-orion` + Orion in `flasher` state (`system-flash` with `allow_first_flash = true`). Loaded over USB boot ROM (`rpiboot` on BCM2712; fastboot-capable U-Boot on RK35xx) so Atlas can push a `.flash` image over Orion with no vendor flasher tool.

## Hardware & Board-Run Status

| Board | Family | Product(s) | Status |
| --- | --- | --- | --- |
| **Raze (CM5)** | `bcm2712` | `raze-base`, `raze-bench`, `raze-dev`, `raze-app-example`, `flasher-bcm2712` | Verified on hardware (Raze #1 / #2: eMMC flash, slot install/trial/confirm/rollback, USB-NCM + Ethernet + mDNS, Lemnos `46143a55` + Orion `d409789e`) |
| **Radxa ZERO 3E** | `rk35xx` | `zero-3e-bench`, `flasher-rk35xx` | Bring-up kernel + DDR v1.23 verified on hardware; `zero-3e-bench` slot image & `flasher-rk35xx` untested on board |
| **Radxa ROCK 5C** | `rk35xx` | `rock-5c-bringup` | Untested on board (Ethernet only; do not connect host-only USB ports to a PC) |
| **Radxa ROCK 4D** | `rk35xx` | `rock-4d-bringup` | Untested on board |
| **Waveshare Luckfox Aura** | `rv1126b` | `waveshare-luckfox-aura` (from-source v2 IDB `u-boot-rockchip.bin`, Gaia `74509393`) | Untested on board (microSD image built & cryptographically verified; UART0 1500000 baud) |
| **BPI-CanMV-K230D-Zero** | `k230` | `bpi-canmv-k230d-zero` | Untested on board (reaches login in QEMU; microSD image built) |
| **CanMV-K230D-AI-CAM** | `k230` | `canmv-k230d-ai-cam` | Untested on board (reaches login in QEMU; microSD image built) |
| **Radxa Cubie A7S / A7A / A7Z** | `sun60i` | `radxa-cubie-a7s` (A7A/A7Z blocked on public kernel DTS) | Untested on board (`sun60i` TF-A/U-Boot/kernel patch series & `trim.fragment` wired and Kconfig-checked) |
| **SystemCore** | — | Board record + Orion client | Package install supported; never reflash SystemCore |
