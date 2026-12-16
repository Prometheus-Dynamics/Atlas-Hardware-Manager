# Atlas: the design

Atlas is the one UI for the hardware, on the desktop and on the web, and the tool on your computer
for every board: find it, flash it, update it and manage its slots, watch it, and get in when it
is broken.

## Where Atlas sits

- **Orion** is the API everything talks over.
- **HeliOS** is the home of the OS and firmware: the device recipes (`devices/`), the MCU firmware
  (`boards/`) and `helios-api`, which serves Atlas's web UI on a board.
- **Lemnos** owns board management as drivers: update, slots, confirm, rollback, reboot, USB, the
  flasher on the board side.
- **Daedalus** runs vision graphs as a daemon; **Eidos** and **Styx** plug into it.
- **Gaia** builds every image, the MCU firmware included.
- **Atlas** is the UI over all of it, and the PC side of flashing.

## The shape

```
  your computer                                    a board, in any state
 +----------------------------------+
 | desktop app (Tauri)    CLI       |              running:  Orion + lemnosd, the product's
 |        \              /          |                        services, helios-api serving
 |         atlas core               |   Orion                the web UI
 |  inventory, jobs, events, store  | <---------> 
 |        |              |          |              boot ROM, then the flasher image: Orion +
 |  board driver     robot and      |              lemnosd in flasher state (system.flash/1)
 |  (Orion client)   controller     |
 |        |          drivers        |              behind a SystemCore: the controller runs
 |  loaders: Pi USB boot, Rockchip, |              Orion and forwards
 |  K230, Allwinner FEL, disk       |
 |  writer; ESP32 over espflash     |   USB        ESP32 boards: USB serial
 +----------------------------------+

  a browser  --->  helios-api on the board (:5800 Raze, :5808 SystemCore)  --->  the same UI,
                   built as static files (apps/desktop/dist-web)
```

## One UI, two builds

`apps/desktop/src` is one Svelte source.

- **Desktop**: Tauri embeds `dist/`. The UI reaches the core through one async command (`call`)
  and one event stream. USB boot ROM flashing, disk writes and pop-out windows are desktop only.
- **Web**: `bun run build:web` writes `dist-web/` with `VITE_ATLAS_MODE=web`. In a browser the UI
  uses the same `call` names over `POST /call` and `GET /updates`, which `helios-api` answers on
  the board. On one board it opens straight on that board; with several it shows the fleet.
  The web build is also stored in a board's flash. The 3D part (three.js, its controls and loader, the
  studio scene, the models) is loaded only when a 3D view opens. Two switches make a smaller build:
  `VITE_ATLAS_3D=off` leaves the 3D part out (the 3D views show their "3D cannot start" state), and
  `VITE_ATLAS_MODELS=<names>|none` keeps only those models (a view without its model draws its plain
  stand-in). Every build prints its size (files, raw bytes, gzip -9 bytes per file). The models ship packed
  (`scripts/slim-glb.mjs`: lossless, every buffer meshopt-compressed and every value proved bit for bit; the
  decoder is in the studio scene's chunk), and the UI gate refuses one that is not (`scripts/slim-glb.py
  --check`). `scripts/glb-render-compare.mjs` renders two versions of a model in headless Chromium (WebGL from
  SwiftShader) and compares them against moving the old one by 0.01 mm.
- **Click tests** use the same web transport against `atlas-ui-bridge`, the real core with
  simulated devices.

Next step in this line: the web UI talking to Orion's WebSocket directly.

## The screens

Devices; the board page (overview, logs, hardware and IMU, files, terminal, OS slots, Orion
topics and NT4); Cameras; Pipelines (Daedalus graphs with Eidos and Styx nodes); 3D Field;
Calibration; Colour calibration; the telemetry dashboard; Flash & Update; SystemCore; the ESP32
page; app logs; Settings.

## Rules of the design

1. **Orion is the way to a board.** Jobs on a board are Orion actions, topics and files. Where a
   product serves something of its own that Orion does not carry yet (a PhotonVision stream, a
   `helios-api` pipeline call), the app may read it there; new work goes over Orion.
2. **Atlas ships no board-side program.** Board management is Lemnos drivers. Identity, readings,
   logs, files and access are Orion. The web UI on a board is static files that HeliOS serves.
3. **One flasher.** Atlas loads a board from its boot ROM in Rust (Raspberry Pi USB boot, Rockchip
   maskrom, K230 burn, Allwinner FEL), starts the flasher image, and writes through
   `system.flash/1` over Orion with an on-board verify. SD cards and removable disks are written
   directly. ESP32 boards are flashed with `espflash`.
4. **Board descriptions are HeliOS's.** Atlas reads them at a pinned HeliOS commit (the git
   submodule `helios/`) for its board catalog, the first-flash address scheme and the Pi boot
   files. The recipes' checks and the image builds are HeliOS's.
5. **Slots.** Root slots are EROFS image files on one ext4 data partition, checked by dm-verity,
   any number side by side. Install, set default, trial boot (falls back if not confirmed),
   guarded remove, keep-last-N with pins. One OS image per product is the only download.
6. **The SystemCore** gets its packages (`.ipk`) installed by Atlas over SSH in one step. After
   that it is an Orion node: Atlas talks through it to the boards behind it.
7. **The app never blocks on a device.** It opens at once; scans and jobs run in the background
   and report by events. Every Tauri command is async.
8. **Names.** Board and product names in code are allowed where they make the thing work. The
   layers every board goes through (`crates/core`, `crates/flash`, `crates/board`) name none.
9. **Apps log themselves.** UI errors, every failed call and breadcrumbs go to a log file that a
   support bundle includes.
10. **Trust.** Releases and images are signed. Atlas holds a trusted key list. The board checks
    signatures when security is on: off by default for FRC, one switch.
11. **Failure rule.** Never give up, backoff capped at 5 to 10 s, no default auto-off, an easy
    manual off.

## Repository layout

```
apps/desktop/         the UI (src/), its Tauri side (src-tauri/), the click tests (e2e/)
crates/core/*         types, the driver contract, inventory, jobs, slots, releases, logging
crates/board/*        the board path over Orion: session, topics, actions, files, first flash, NT
crates/drivers/*      board, robot, controller, disk, one per boot ROM family, espressif
crates/flash/*        boot ROM protocols, image formats, the disk writer, ESP32 flashing
crates/tools/*        the CLIs, the gateway, the privileged disk helper
crates/testing/*      the simulated node and Orion test helpers
scripts/              the gate, the board check, the work area
helios/               HeliOS at a pinned commit (a git submodule): its devices/ is read, nothing is built
```
