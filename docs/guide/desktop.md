# Atlas Desktop & Unified Web UI Guide

The Atlas app (`apps/desktop`, Tauri 2 + Svelte 5) is the unified Mission Control UI and device manager for Razes/cameras, SystemCores, non-camera sensors, ESP32s, and USB bootloader devices. Every scan, telemetry stream, camera frame, controller call, and flash job runs asynchronously in Rust and streams updates via events.

## Launching & Building

```bash
# Development (with simulated devices via ATLAS_SIM=demo)
cd apps/desktop && bun run app:sim

# Native Desktop release binary (full speed, recommended for live bench use)
cd apps/desktop && bun run build
cargo build -p atlas-app --features custom-protocol --release

# Embedded Web Mode bundle (served directly from a board on :5800; hides desktop-only USB/disk tools)
cd apps/desktop && bun run build:web
```

## Unified Left Rail & Device Discovery

- **Instant startup:** Opens immediately with the last saved inventory while background USB-NCM, mDNS (`_orion._tcp.local.`), SystemCore USB (`172.27.0.1` / `172.26.0.1`), ESP32 USB-serial, and USB boot-ROM watchers run.
- **Calm status + manual scan:** The header shows a calm `Watching · USB & network` indicator with an explicit **Scan now** button.
- **Clean grouping, zero mislabeling:** Devices are grouped under **Controllers**, **Boards & Sensors**, **Bootloaders**, **Offline**, and **Disks**. Generic silicon USB boot-ROM IDs (e.g., Broadcom `0a5c:2712`) are always labeled **`Bootloader Device (<chip>)`** — never guessed as a specific product — so you always choose the exact target image explicitly.
- **No false faults:** Standard Orion nodes without Lemnos appear normally and offer Orion logs, files, actions, and topics without showing a Lemnos error.

## Unified Board & Vision Studio Workspaces

Selecting a running board opens its **Mission Control Workspace Bar** (keyboard shortcuts `1`–`6`):

1. **Overview (`1`):**
   - **Uncluttered Vitals Strip:** CPU %, Temperature, Memory, Power, and Camera FPS with live sparklines.
   - **Identity & Network Strip:** Copyable IP, copyable mDNS (`*.local`), Serial, and a primary **Open Web UI** button.
   - **Animated Controls:** Locate and Reboot with live state transitions (`Rebooting…` -> `Offline` -> `Reconnecting…` -> `Back online`).
   - **OS A/B Slots & Compact Last Boots:** Install / Update (routes directly to unified Flash & Update), Pin/Unpin, Trial, Confirm, Rollback, Set default, Remove, and collapsible boot history.
   - **Dock (`Logs | Hardware | Files | Camera | Terminal`):** Live Logs (with automatic activity/health/boot fallback), two-column File Explorer (directory tree + preview/edit/save/download/backup), and a scrollable Orion Terminal with Ctrl+C, ↑/↓ history, auto-resize, and **Pop-out Window** (`#/terminal/<id>`).
2. **Pipelines (`2`):** Interactive **Daedalus / Eidos** vision node graph studio with presets, draggable DAG nodes, per-stage frame budget bar, and node parameter inspector.
3. **Cameras (`3`):** Live **Styx** camera feed viewer + ISP controls (sensor mode, exposure, gain, white balance, recording).
4. **3D Field & Cal (`4`):** 60 FPS Field Pose & AprilTag frustum view + camera extrinsics/intrinsics calibration.
5. **Hardware & IMU (`5`):**
   - **Real 3D CAD IMU Viewer:** Renders `/models/raze-case.glb` (or a generic Sensor Module frame) via Three.js WebGL with `OrbitControls`, `RoomEnvironment` PBR lighting, `Zero yaw`, and smooth 60 FPS SLERP driven by 20 Hz `board_fast:<id>` Orion telemetry (zero Svelte DOM churn).
   - **60 FPS Canvas Strip-Charts:** Hardware telemetry charts rendered directly on HTML5 Canvas.
   - **Lemnos Hardware Table:** Full device health, bus, contract, and status inventory.
6. **Orion & NT4 (`6`):** Live searchable Orion topic & action tree (click to copy) + FRC Team / NT4 Server IP bridge settings.

## SystemCore Controller Management (`F6`)

Selecting a SystemCore opens its live controller page:
- **Orion & Gateway lifecycle:** One-click install and remove over pure-Rust `russh` SSH bootstrap (never shells out to `ssh`/`scp`), with inline confirmation and live `NodeFacts` / resource inventory.
- **Product Catalog (`.ipk`):** Lists available and installed controller packages (`systemcore-orion`, `systemcore-lemnos`, `systemcore-config`) with one-click install/remove.
- **Boards Behind Controller:** Shows boards discovered through the controller's gateway with direct **Flash** support.

## Unified Flash & Update

Handles both **running-board OTA slot updates** and **USB Boot-ROM first-flash** from one screen:
- **GitHub Releases tab:** Shows latest channel release with `Update available` badge, release notes, and one-click download & install.
- **Local file tab:** Pick local `.flash`, `.img.xz`, or `.img` images with signature verification.
- **4-stage animated pipeline:** `Transfer` -> `Verify` -> `Reboot` -> `Reconnect`.

## Settings

- **Security & Trusted Keys:** Toggle signature enforcement and manage trusted Ed25519 keys.
- **Release Channels & Slots:** Configure `stable` / `beta` / `nightly`, default `keep-last-N`, and Atlas self-updates.
- **Signature Verification Log:** Audit trail of verified and refused bundles.
- **Appearance & Diagnostics:** Dark/Light theme and one-click support bundle export.
