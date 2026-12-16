# Hand-Over: What `next` Replaces on `dev`

The `next` branch is a clean-slate rebuild of Atlas. `dev` remains untouched as a frozen reference; promoting or replacing `dev` is always the user's call.

## What `next` Replaces

| Area | On `dev` (legacy) | On `next` (current) |
| --- | --- | --- |
| **Board transport** | Mixed SSH commands, HTTP `/.well-known/pd-device`, custom `board-stream`, ad-hoc scripts | **Orion only** (`orion+tcp` / USB-NCM / mDNS `_orion._tcp.local.`). Zero SSH board jobs; zero board-side Atlas scripts. |
| **Flashing & recovery** | Elevated `atlas-helper` daemon + `mass-storage-gadget64` only + `60-atlas-usbboot.rules` | Unprivileged Linux flashing via `61-atlas-flash.rules` (`uaccess`), pure-Rust loaders (`atlas-rpiboot`, `atlas-fastboot`, `atlas-fel`, `atlas-rockusb`), **D6 Lemnos RAM flasher** (`flasher-bcm2712`, `flasher-rk35xx`), opt-in `--wipe`, and `atlas doctor usb`. |
| **Board descriptions & OS builds** | Per-board `devices/<model>/` with hand-maintained manifests and unpinned fragments | Hermetic Gaia-locked `devices/{families,boards,components,products}/`, kept in HeliOS and read by Atlas at a pinned commit, with product `extends` (`raze-base` -> `raze-bench`/`raze-dev`/`raze-app-example`), single Lemnos rev rule, automated kernel/U-Boot Kconfig checks, and post-build slot read-back verification (`atlas-bundle`). |
| **Board observability & UI** | HTTP endpoints (`metrics`, `logs`, `actions`, `camera_stream`) | Live `lemnos.health`, `system.stats/1` CPU % / load / uptime / memory tiles, zero-math USB-NCM + mDNS discovery, copyable IP / `*.local`, one-click `:5800` app URL, and `F4` on-demand Orion camera preview. |
| **Cross-platform support** | Linux-focused CLI + helper | Orion `d409789e` cross-platform client crates & `atlas` CLI (`slots`, `last-boot`, `rollback`, `usb-boot`, `https`) compiling cleanly on `x86_64-pc-windows-msvc`, macOS, and Linux. |
| **Dependency lock & gate** | Ad-hoc checks | Committed workspace `Cargo.lock`, per-product `gaia.lock`, and hermetic `scripts/gate.sh` (38 static checks, `devices` + `config-only`, 10 kernel Kconfig resolves, 3 U-Boot Kconfig resolves, clippy + musl board targets, 1700+ Rust tests, 98 real-click Playwright + 69 UI Rust tests). |

## Remaining Items Before Replacing `dev`

- **Hardware sign-off on non-Raze boards:** `zero-3e-bench`, `flasher-rk35xx`, `waveshare-luckfox-aura`, `bpi-canmv-k230d-zero`, `canmv-k230d-ai-cam`, and `radxa-cubie-a7s` are built/planned and marked **untested on board** until verified on physical hardware.
- **Native Windows / macOS desktop bundles:** Pure-Rust Orion client crates cross-check on `x86_64-pc-windows-msvc` from Linux; full Tauri installers (`.msi` / `.dmg`) are built on native `windows-latest` / `macos-latest` CI runners (C deps `lzma-sys`, `aws-lc-sys`, `ring`).
- **STM32 / additional chip families:** Out of scope for this milestone.
