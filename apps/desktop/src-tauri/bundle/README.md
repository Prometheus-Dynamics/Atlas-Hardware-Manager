What a package carries besides the two programs.

- `linux/install-kind-deb`, `linux/install-kind-rpm`: one word, installed as
  `/usr/lib/atlas-hardware-manager/install-kind`. The app reads it to know which installer
  replaces it (`src/update.rs`, `install_kind`); no package tool is run to find out.
- `linux/atlas-hardware-manager.desktop`: the menu entry of the fast `.deb` (`scripts/deb-fast.sh`).
  Tauri's bundler writes its own for the packages `scripts/bundle.sh` makes.

- `linux/61-atlas-flash.rules`: the udev rule, installed in `/usr/lib/udev/rules.d/`. It gives the
  logged-in user (`uaccess`) a board's USB boot ROM, its storage gadget's whole disk and its serial
  console, and keeps the desktop from mounting the gadget's partitions, so `atlas flash` needs no
  root and no sudo (docs/flash-cli.md). Named 61 so a hand copy of dev's `60-atlas-usbboot.rules`
  in `/etc/udev/rules.d` does not shadow it.
- `linux/postinst`: the .deb's postinst and the .rpm's `%post`: udev reloads its rules and applies
  them to what is plugged in. It never fails the install.

Both Linux packages are laid out by `scripts/linux-files.sh`, which also stages `/usr/bin/atlas`.
The storage gadget's boot files are not carried: they are Raspberry Pi's (30 MiB), and `atlas flash`
fetches them on first use, pinned by commit and sha256 (`crates/flash/gadget-linux/src/usbboot.rs`).

Not carried from `dev`, each for its reason: dev's udev rules as they were (their gadget disk rule
gave no access to the logged-in user; the new rule above replaces them), the `atlas` command
wrapper (F8; `/usr/bin/atlas` is now the command line itself), and the Windows driver tool and its
installer hooks (the boot ROM access on Windows, which `atlas flash` does not do yet).
