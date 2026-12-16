# Atlas

Atlas is the one UI for the hardware, on the desktop and on the web, and the tool that finds every
board, flashes it, updates it, watches it and recovers it.

- **Documentation**: [docs.prometheus-dynamics.ca](https://docs.prometheus-dynamics.ca/)
- **Atlas Releases** (Linux `.deb`/`.rpm`/`.AppImage`, Windows `.msi`/`.exe`, macOS `.dmg`, CLI): [GitHub Releases](https://github.com/Prometheus-Dynamics/Atlas-Hardware-Manager/releases)
- **HeliOS OS & Add-ons Releases**: [HeliOS Releases](https://github.com/Prometheus-Dynamics/HeliOS/releases)

- **Desktop app** (`apps/desktop`, Svelte on Tauri): Raze cameras, SystemCores, ESP32 boards,
  sensors, boot ROM devices and disks, with the board, camera, pipeline, field, calibration and
  dashboard screens.
- **Web UI**: the same source built for a browser. Boards serve it: HeliOS's `helios-api` hosts it
  on `:5800` on a Raze and `:5808` on a SystemCore.
- **CLI** (`atlas`, `atlas-next`): list, flash, slots, boot history, rollback, the SystemCore
  package install, ESP32 flashing.

## Build

```bash
# The device recipes (HeliOS, a submodule at a pinned commit): needed by every cargo build, not by the web bundle
git submodule update --init

# The web UI bundle, from a clean checkout. Output: apps/desktop/dist-web/
(cd apps/desktop && bun install --frozen-lockfile && bun run build:web)

# The desktop app
(cd apps/desktop && bun install --frozen-lockfile && bun run build)
cargo build -p atlas-app --features custom-protocol --release

# The app with simulated devices
(cd apps/desktop && bun run app:sim)
```

`scripts/gate.sh` is the local check. Run it before a push to `dev`.

## Read next

- [`docs/design.md`](docs/design.md): what Atlas is and how it is built.
- [`docs/guide/`](docs/guide/README.md): the app, the CLI, platforms, boards.
- [`AGENTS.md`](AGENTS.md): how to work here, and the rules.
- [`TODO.md`](TODO.md): what is open.

## Licence

GPL-2.0-or-later, see [`LICENSE`](LICENSE). `vendor/ext4-view` is third-party code under its own
licence.
