# Atlas Desktop App Guide

The Atlas Desktop App (`apps/desktop`, Tauri 2 + SvelteKit) is non-blocking by design: every scan, reading, camera frame, and flash job runs asynchronously in Rust and streams updates to the UI via events.

## Launching & Building

```bash
# Development (with simulated nodes available via ATLAS_SIM=1)
cd apps/desktop && pnpm tauri dev

# Standalone production binary (Linux, Windows, or macOS)
cargo build -p atlas-app --features custom-protocol --release
```

## Left Rail & Device Inventory

- **Instant startup:** Opens immediately with the last saved inventory while background USB-NCM, mDNS (`_orion._tcp.local.`), and USB boot-ROM scans run.
- **Connection badges:** Each board row displays its friendly name, current state (`Ready`, `Faulted`, `Flasher`, `USB boot`, `Offline`), and resolved IP when connected over USB-NCM or LAN.
- **No false faults:** Standard Orion nodes without Lemnos appear normally and offer Orion logs, files, actions, and topics without showing a Lemnos error.

## Board Page

Selecting a connected board opens its tabbed Board page with a top **Observability Strip** (`data-board-info`):

- **Identity & network:** Friendly name, board serial, copyable resolved IP, copyable mDNS hostname (`*.local`), and live aggregate `lemnos.health` status pill.
- **App shortcut:** One-click **Open app** button launches the board's web application URL (`app.url` if published by the board, otherwise `http://<ip>:5800` for boards serving a web UI on port 5800) in the system browser.

### Tabs

1. **Overview / Hardware:**
   - **System stats (`system.stats/1`):** Automatically synthesizes clear **CPU %** (with 1m/5m/15m load averages and uptime) and **Memory** (used/total GiB and percentage) tiles from Lemnos's `system.stats/1` topic.
   - **Sensors & peripherals:** Live readings with units, limits, and device health badges; clicking a device opens its live detail view.
2. **Slots:**
   - Lists installed slots, active running slot, default slot, and last-boot reason.
   - Supports one-click **Install** (push `.flash` or `.bundle`), **Trial**, **Confirm**, **Rollback**, and **Remove** (reversible actions need no modal confirmation; destructive confirmations stay inline without shifting layout).
3. **Actions & Logs:**
   - Trigger board-declared Orion/Lemnos actions with live progress and cancellation.
   - Stream live board logs and download diagnostic files.
4. **Camera (`F4`):**
   - Automatically detects camera preview topics (`FieldType::Bytes` under `lemnos.*`, `camera.*`, or `styx.*`) or published HTTP stream URLs.
   - Renders on-demand frames (JPEG, PNG, or WebP, capped at 1 MiB per frame) directly in the Board dock without saturating the USB link.

## Flash Page

- Detects boards in USB boot ROM (e.g., BCM2712 `0a5c:2712`) or running the flasher.
- Runs the same `atlas-flash-flow` engine as the CLI: boots the RAM flasher or storage gadget, streams and verifies `.img` / `.img.xz` / `.flash` images, and watches for the board's first boot back into Orion.
- Never silently gives up on transient failures: retries with bounded backoff (capped at 5–10 s), keeps a manual stop button in reach, and shows an explicit **Retry now** control.

## Robot & NetworkTables (`NT4`)

- Add a robot by team number or host address to see its roboRIO, radio, and attached vision/coprocessor boards grouped under one robot view.
- Built-in NetworkTables 4 viewer and optional local NT4 test server (powered by Orion's `orion-nt4`) let you inspect and edit topics without a roboRIO.

## Settings

- **Security switch:** Off by default for FRC bench convenience; when enabled, unsigned images are refused before any write.
- **Signing keys:** Add or remove trusted public keys (inline confirmation, no layout jump).
- **Retention & theme:** Configure `keep-last-N` slot policy, release channel, and Light/Dark theme (persisted across restarts).
- **Support bundle:** Exports a single local archive containing app logs, breadcrumbs, failed-call history, and non-secret state for bug reports.
