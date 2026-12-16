# Atlas: design language

The look of the Atlas UI ("Mission Control"), for the desktop app and the web build alike. The
reference is the running app: `bun run app:sim` shows every screen with simulated devices, and
`scripts/ui-gate.sh --screens <dir>` writes a picture of each, light and dark.

## The shell

- A left rail lists the devices in groups: Controllers, Boards & Sensors, Bootloaders, Offline,
  Disks. One record per board; its links are shown on the record, not as extra rows.
- One top bar: where you are, the device's state, its main actions.
- A board opens on its workspace bar: Overview, Pipelines, Cameras, 3D Field & Calibration,
  Hardware & IMU, Orion & NT4.
- The page fills the window and does not scroll as a whole. Long content (logs, files, node
  lists, the terminal) scrolls inside its own panel.
- On the web, a single board opens straight on that board; desktop-only tools (USB boot ROM
  flashing, disk writes, native pop-outs) are hidden.

## Tokens

All colours, fonts and sizes of the shell are custom properties on `:root` in
`apps/desktop/src/styles/atlas.css`. `docs/mockups/atlas.css` is the same file, byte for byte,
and `scripts/ui-gate.sh` checks that. What a running app needs on top is in `app.css`.

| Token family | Use |
|---|---|
| `--bg`, `--rail`, `--glass`, `--glass-hover`, `--glass-strong`, `--inset` | page, rail, panel, hover, group rows, wells |
| `--hairline`, `--glass-border`, `--glass-border-strong` | rules, panel edges, control edges |
| `--fg`, `--fg-muted`, `--fg-faint`, `--fg-disabled` | text in four steps |
| `--accent` (and `-text`, `-tint`, `-tint-strong`), `--on-accent` | the crimson accent: the primary action, running work, the selected item |
| `--ok`, `--warn`, `--err`, `--info`, `--offline` (each with `-bg` and `-fg`) | state chips and dots |
| `--series-1` … | chart lines, in this order |
| `--font-ui`, `--font-code` | IBM Plex Sans and IBM Plex Mono, bundled; no font is loaded from the network |

Slate neutrals with a crimson accent. Light and dark are a pair: dark follows the system, and
`data-theme` on `:root` overrides it either way.

## Shared parts

`apps/desktop/src/lib/ui`: `Page` (the full-height grid), `Icon`, `Notice`, `Skel` (loading),
`Spark` (sparkline), `StudioControl` (a labelled slider, select or switch for the studio screens),
`HelpTip`, `PrefsControls`. `lib/shell` holds the rail and the command palette. Charts are
`board/UnifiedChart.svelte` (canvas); 3D views use three.js (`lib/3d`).

## Words and state

- Plain words, sentence case. A state is said on the device itself: "Online", "Rebooting…",
  "Needs Orion".
- An action that cannot happen now is not shown.
- No confirmation on anything reversible. An irreversible action confirms in place, without
  moving the layout.
- Live values update in place. Motion is for state changes the person caused or is waiting on
  (a reboot, a flash stage, a locate).

## Checks

`scripts/ui-gate.sh`, which the gate runs:

- every Tauri command is async;
- the stylesheet equals `docs/mockups/atlas.css`;
- the UI builds and type-checks;
- the click tests pass in headless Chromium against the UI bridge with simulated devices, with
  real pointer clicks;
- no screen overflows at 1024x680, 1320x860 and 1830x1030.

The HTML pages in `docs/mockups/` are the first sketches of the device, board, flash, robot,
SystemCore and settings screens. The screens added since are not in them.
