# Building an app image on raze-base

raze-base is the Raze's OS: the board, the kernel, Lemnos (lemnosd, lemnos.ko, the board file), Orion and the
read-only slot it all boots from. An app image (PhotonVision, HeliOS) is raze-base plus the app: the app's program,
its unit, its user and its packages. This file is the contract an app product builds on (coordinator's ruling
2026-11-29).

## How a product takes raze-base today

Gaia next has no way yet for one product to extend another (the coordinator has asked Gaia for a product `extends`;
when it lands, an app product names raze-base and adds only its own part, and Atlas carries a checked example). Until
then, every path in a product.toml is relative to that file, so:

- Pin Atlas next at a fixed relative path in the app's repository (a git submodule, for example `atlas/`).
- The app's product.toml names the Raze board and raze-base's components through that path:
  `board = "../../atlas/devices/boards/raze/board.toml"`,
  `lemnosd = "../../atlas/devices/components/lemnosd/component.toml"`, and so on.
- It takes raze-base's `[components]`, its image's `components`, `initramfs`, `os` (with `os/raze.fragment`),
  `recipe = "slot-disk"` and its `[images.settings]` from [product.toml](product.toml) at the pinned commit, and adds
  its own. Its own `product` and `id` settings name the app image; everything else stays as raze-base has it.
- Leave out the bench components: `bench-comm-root` (the comm core as root) and `bench-trial-deadman` (the bench's
  way back to dev 993). `raze-orion-ssh` is the way in over SSH (Orion's own server; logins go through Orion's trust
  store) and is the app image's choice. A shipped app image is signed with a released key, not the bench key
  (`sign_key_id`, and the board's `[security]` keys list, `raze-lemnos-board`'s `slot-keys`).

## What the app adds

**A component** with its program, its systemd unit as a `[[services]]` entry with `enable = true`, and its own user:

```toml
[[users]]
name = "photonvision"
uid = 950                      # a fixed id: every owner of files on /data has one
group = "photonvision"
groups = ["appdata", "orion"]
home = "/data/app"
```

- Its ids go in the app product's own copy of [os/data-owners](os/data-owners): raze-base's lines and one for the app's
  user (any user that can own files on /data has a fixed id, so an update never orphans its files; ids 900 to 904 are
  taken). check-devices holds the components' users to that table, and check-slot-users.sh the built root.
- `appdata` (gid 904, declared by `raze-base-files`) writes the app's data.
- `orion` (gid 901, declared by `orion`) reaches the comm core's socket, `/run/orion/orion.sock` (mode 0660, group
  orion). That is how a program on the board talks to Orion: no Orion setting is needed for it.

**Its data on /data.** The root is read-only EROFS; `/data` is the board's data partition (label `lemnos-data`).
The app's places are:

| Directory | Owner | Made by | Through Orion's files service |
| --- | --- | --- | --- |
| `/data/app` | root:appdata 2770 | raze-base-files (the comm core's drop-in, before node logic starts) | root `app`, rw |
| `/data/calibrations` | root:appdata 2770 | the same | root `calibrations`, rw |
| `/var/log` | (the journal, kept on /data) | board-journal.service | root `logs`, ro |

Setgid, so what is made inside keeps the group; Orion's node logic writes with umask 0007, so a file a client
places is 0660 in group appdata, which the app reads and writes. Everything else on `/data` is Lemnos's (the slots)
and Orion's (its state): an app does not write there.

**Orion lines, only when it needs more.** The ways in (port 9200 and mDNS on `lemnos0` and `end0`), the clock and the
three file roots are raze-base's product lines (`raze-base-files`: `30-raze-ways-in.conf`, `30-raze-file-roots.conf`).
An app that wants another file root adds a drop-in on `orion-node.service` with
`Environment="ORION_FILES_ROOT_<NAME>=<directory> rw|ro"`, and makes the directory itself.

**Its packages** in its own OS fragment beside raze-base's: `os = { provider = "buildroot", source = "buildroot",
fragments = ["../../atlas/devices/products/raze-base/os/raze.fragment", "os/app.fragment"] }` (for example the JRE
for PhotonVision). raze-base's fragment is the board's; the app's adds to it.
