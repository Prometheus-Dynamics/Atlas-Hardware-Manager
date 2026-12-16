//! `atlas`: see docs/flash-cli.md.

#[cfg(target_os = "linux")]
mod linux {

    use std::path::PathBuf;
    use std::process::ExitCode;
    use std::time::Duration;

    use atlas_cli::controller;
    use atlas_cli::doctor;
    use atlas_cli::flash::{self, Backup, Options, Outcome};
    use atlas_cli::ids::Ids;
    use atlas_cli::lemnos_flash;
    use atlas_cli::ls;
    use atlas_cli::slots;
    use atlas_cli::sysfs::Host;
    use atlas_cli::usbboot::Source;

    /// How long a slot install waits for the LED ring to be dark before it sends: as long as board-check's own settle
    /// (scripts/board-check/board-check.py DarkLeds.settle), which covers a session coming up and its first calls.
    const LEDS_SETTLE: Duration = Duration::from_secs(60);

    const USAGE: &str = "usage:
  atlas ls [--gateway <orion-addr>...] [--json]              every board in USB boot or running its storage gadget
                                                            on this computer or behind listed gateways
  atlas flash --image <file.img[.xz]> [--device <serial | path | by-id>] [--gateway <orion-addr>...] [--sha256 <hex>] [--fresh | --keep-data] [--lemnos-flasher <folder>] [--no-restart] [--json]
                                                            with no --device: the one board in USB boot flashes; with
                                                            several, name one with --device. With --device
                                                            <serial>, the board's state chooses: a running board of the
                                                            image's board takes the image's slot (its /data stays); a
                                                            board in USB boot, or --fresh, the whole disk; one that
                                                            leaves a fact out is refused
  atlas doctor [usb] [--gateway <orion-addr>...] [--watch <seconds>]
                                                            why a board does not show: local ports and gateway boards
  atlas controller status|install|remove|products|boards|flash ...
                                                            manage a SystemCore controller and boards behind its gateway
  atlas gateway [--port <9210>] [--lan] [--bind <ip:port>] [--json]
                                                            host USB-attached serial boards over Orion (default 127.0.0.1:9210)
  atlas mcu flash --image <helios-mcu-*.image> [--port <path | by-id | usb serial>] [--chip <chip>] [--json]
                                                            write an MCU image at 0x0 through the app's flash_bin: checked
                                                            against its manifest first; the board's nvs settings kept, or
                                                            erased with the reason said
  atlas gateway status [--json]                             show the active local Orion/USB gateway (from gateway.json)
  atlas tunnel <remote-orion-addr> [--port <9210>] [--lan] [--listen <ip:port>] [--json]
                                                            tunnel a remote Orion/USB gateway to a local port
  atlas slots <device> list|install <file> [--keep-data]|trial <slot>|confirm <slot>|remove <slot>|rollback
                                                            a board's slots, through atlas-next's commands (one core)
  atlas last-boot <device> [--json]                          why the board's last boot ended
  atlas rollback <device> [--json]                           restart a running trial the board has not confirmed: it
                                                            comes back in the default slot
  atlas usb-boot <device> [--json]                           restart the running board into USB boot, through the board's
                                                            own way back: no boot button, no port, no SSH
  atlas leds <orion-addr> dark                              keep the board's LED ring dark until stdin closes, then put
                                                            back what it showed (for a board session another program runs)
  atlas image <file> [--sha256 <hex>]                       read an image as flash does before sending, and print its
                                                            board, slot, digest and first-flash record; no board touched
  <device> for slots, last-boot and rollback is the board's Orion address (orion+tcp://host:port); behind a gateway
  use <gateway>/<port> or serial with --gateway <orion-addr>.
  atlas flash --backup-data <new dir> --board <serial | by-id> [--path /data/<dir>] [--data-label <label> | --data-part <n>] [--json]
  atlas doctor usb [--watch <seconds>]                      why a board does not show on USB: each port's state, the
                                                            kernel's view where this user can read it, and what to do
  atlas console --board <serial> slots|watchdog|uptime       read a running board's state on its gadget's serial
                                                            console (read-only: these three queries only)
exit status (ls, flash, doctor): 0 done; 1 the flash or the listing failed; 2 usage; 3 no single board to flash
             (none in USB boot, several with no --device, or the --device is not one of them).
exit status (slots, last-boot, rollback, usb-boot): atlas-next's: 0 done; 1 refused or failed; 2 usage; 3 the pin rule
             refused the board; 4 the outcome is unknown after a reconnect.
options:
  --board        the board's boot ROM serial (it is in USB boot), or its storage gadget: the serial, or the
                 /dev/disk/by-id/ link or name of the gadget's disk. Never /dev/sdX. --device is the same.
  --sha256       the SHA-256 of the decoded image; the read-back must equal it
  --boot-files   with --storage-gadget or --backup-data: a folder of the storage gadget's boot files: the three pinned files as downloaded (boot.img,
                 config.txt, bootfiles.bin; checked by SHA-256) or an unpacked set (default: ATLAS_USBBOOT_DIR,
                 else Raspberry Pi's pinned set, fetched on the first flash into $XDG_CACHE_HOME/atlas/usbboot,
                 ~/.cache/atlas/usbboot when XDG_CACHE_HOME is unset)
  --lemnos-flasher
                 the folder of another Lemnos flasher (boot.img, config.txt, bootfiles.bin) than the one atlas comes
                 with. It writes the whole disk and first checks that the image is for the board
                 (default: ATLAS_LEMNOS_FLASHER_DIR, else atlas's own)
  --storage-gadget
                 for recovery: write the whole disk through Raspberry Pi's storage gadget instead. NO BOARD CHECK IS
                 MADE: it runs none of our code on the board, so an image for another board is written all the same
  --fresh        write the whole disk even to a running board that could take the slot: the board restarts into
                 its boot ROM first; its data partition (/data) and its Orion identity are replaced (said, not asked).
                 A running board of another product than the image's takes the whole disk without it: a slot would
                 keep one product's data under another's
  --keep-data    install the slot on a running board even when it runs another product than the image's, keeping
                 its data partition (/data) under the new product
  --wipe         with --storage-gadget: zero all residual eMMC bytes past the written compact image (default: off)
  --path         with --backup-data: what to copy (default /data: all of it)
  --data-label   with --backup-data: the data filesystem's ext4 label (default lemnos-data)
  --data-part    with --backup-data: the data partition's number, in place of the label
  --timeout      seconds to wait for the storage gadget after the boot (default 90)
  --json         one JSON line with the outcome at the end";

    #[derive(Debug)]
    struct Args {
        options: Options,
        /// The Lemnos flasher named on the command line or in the environment.
        lemnos_flasher: Option<PathBuf>,
        /// The whole disk through the storage gadget instead, which checks nothing about the board (`--storage-gadget`).
        storage_gadget: bool,
        gateways: Vec<String>,
        json: bool,
        fresh: bool,
        keep_data: bool,
    }

    fn parse(args: &[String]) -> Result<Args, String> {
        let mut it = args.iter();
        match it.next().map(String::as_str) {
            Some("flash") => {}
            Some("-h" | "--help") | None => return Err(String::new()),
            Some(other) => return Err(format!("unknown command {other:?}; the command is flash")),
        }
        let (mut image, mut board, mut sha256, mut boot_files, mut lemnos_flasher, mut dest) =
            (None, None, None, None, None, None);
        let (mut path, mut label, mut part, mut timeout) = (None, None, None, None);
        let mut gateways: Vec<String> = Vec::new();
        let (mut restart, mut wipe, mut json, mut fresh) = (true, false, false, false);
        let (mut keep_data, mut storage_gadget) = (false, false);
        while let Some(arg) = it.next() {
            let mut value = || {
                it.next()
                    .cloned()
                    .ok_or_else(|| format!("{arg} needs a value"))
            };
            match arg.as_str() {
                "--image" => image = Some(PathBuf::from(value()?)),
                "--board" | "--device" => board = Some(value()?),
                "--gateway" => gateways.push(value()?),
                "--sha256" => sha256 = Some(value()?),
                "--boot-files" => boot_files = Some(PathBuf::from(value()?)),
                "--lemnos-flasher" => lemnos_flasher = Some(PathBuf::from(value()?)),
                "--backup-data" => dest = Some(PathBuf::from(value()?)),
                "--path" => path = Some(value()?),
                "--data-label" => label = Some(value()?),
                "--data-part" => {
                    part = Some(
                        value()?
                            .parse::<usize>()
                            .map_err(|_| "--data-part takes a partition number".to_string())?,
                    );
                }
                "--timeout" => {
                    timeout = Some(
                        value()?
                            .parse::<u64>()
                            .map_err(|_| "--timeout takes whole seconds".to_string())?,
                    );
                }
                "--no-restart" => restart = false,
                "--wipe" => wipe = true,
                "--storage-gadget" => storage_gadget = true,
                "--fresh" => fresh = true,
                "--keep-data" => keep_data = true,
                "--json" => json = true,
                "-h" | "--help" => return Err(String::new()),
                other => return Err(format!("unknown option {other:?}")),
            }
        }
        if fresh && keep_data {
            return Err("give --fresh (the whole disk, /data replaced) or --keep-data (the slot over /data), not both".into());
        }
        if lemnos_flasher.is_some() && storage_gadget {
            return Err("give --lemnos-flasher or --storage-gadget, not both".into());
        }
        if storage_gadget && dest.is_some() {
            return Err("--backup-data reads only; it takes no --storage-gadget".into());
        }
        if storage_gadget && !gateways.is_empty() {
            return Err(
                "--storage-gadget is for a board on this computer's USB, not behind a --gateway"
                    .into(),
            );
        }
        if boot_files.is_some() && dest.is_none() && !storage_gadget {
            return Err("--boot-files are the storage gadget's, and an image goes through the Lemnos flasher; --storage-gadget writes through the gadget, with no check that the image is for the board".into());
        }
        if lemnos_flasher.is_some() && dest.is_some() {
            return Err("--lemnos-flasher cannot be combined with --backup-data".into());
        }
        let lemnos_flasher = lemnos_flasher.or_else(|| {
            std::env::var_os(atlas_first_flash::FLASHER_DIR_VAR)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        });
        if wipe && dest.is_none() && !storage_gadget {
            return Err(
                "--wipe needs --storage-gadget: the Lemnos flasher cannot wipe past the image yet (system.flash/1 has no such method), and the storage gadget makes no check that the image is for the board"
                    .into(),
            );
        }
        // With --image and no board named, the one board in USB boot is picked (see `main`): an empty board says so.
        let board = match board {
            Some(board) => board,
            None if dest.is_some() => return Err("--backup-data needs --board <serial>".into()),
            None => String::new(),
        };
        if board.starts_with("/dev/sd")
            || board.starts_with("/dev/mmcblk")
            || board.starts_with("/dev/nvme")
        {
            return Err(format!(
                "--board {board}: a /dev/sdX name can be any disk; give the board's serial or its /dev/disk/by-id/ link"
            ));
        }
        if flash::is_by_id(&board) && dest.is_none() && !storage_gadget && gateways.is_empty() {
            return Err(format!(
                "--board {board} is the storage gadget's disk: give the board's serial, or --storage-gadget to write through it with no check that the image is for the board"
            ));
        }
        let backup = match dest {
            Some(dest) => {
                if image.is_some() {
                    return Err("--backup-data reads only; it takes no --image".into());
                }
                if wipe || fresh || keep_data {
                    return Err(
                        "--backup-data reads only; it cannot be combined with --wipe, --fresh or --keep-data"
                            .into(),
                    );
                }
                if label.is_some() && part.is_some() {
                    return Err("give --data-label or --data-part, not both".into());
                }
                Some(Backup {
                    dest,
                    path: path.unwrap_or_else(|| "/data".into()),
                    label: label.unwrap_or_else(|| "lemnos-data".into()),
                    part,
                })
            }
            None => {
                if image.is_none() {
                    return Err(
                        "--image is needed (or --backup-data for the read-only copy)".into(),
                    );
                }
                if path.is_some() || label.is_some() || part.is_some() {
                    return Err("--path, --data-label and --data-part go with --backup-data".into());
                }
                None
            }
        };
        Ok(Args {
            options: Options {
                image,
                board,
                sha256,
                boot_files: match boot_files
                    .or_else(|| std::env::var_os("ATLAS_USBBOOT_DIR").map(PathBuf::from))
                {
                    Some(folder) => Source::Folder(folder),
                    None => Source::pinned_in_user_cache()?,
                },
                restart,
                wipe,
                backup,
                gadget_timeout: Duration::from_secs(timeout.unwrap_or(90)),
            },
            lemnos_flasher,
            storage_gadget,
            gateways,
            json,
            fresh,
            keep_data,
        })
    }

    fn json_line(ok: bool, outcome: &Outcome, error: Option<&str>) -> String {
        serde_json::json!({
            "ok": ok,
            "error": error,
            "disk": outcome.disk,
            "port": outcome.port,
            "gadget_serial": outcome.gadget_serial,
            "bytes": outcome.bytes,
            "wiped_bytes": outcome.wiped_bytes,
            "sha256": outcome.sha256,
            "read_back_sha256": outcome.read_back_sha256,
            "restarted": outcome.restarted,
            "backup_files": outcome.backup_files,
            "backup_manifest": outcome.backup_manifest,
        })
        .to_string()
    }

    /// `atlas ls [--gateway <orion-addr>...] [--json]`: every board this computer sees in USB boot
    /// or running its gadget, plus any boards in USB boot behind listed gateways.
    fn ls_main(args: &[String]) -> ExitCode {
        let mut json = false;
        let mut gateways = Vec::new();
        let mut it = args.iter();
        while let Some(arg) = it.next() {
            match arg.as_str() {
                "--json" => json = true,
                "--gateway" => {
                    let Some(addr) = it.next() else {
                        eprintln!("atlas: --gateway needs an Orion address\n{USAGE}");
                        return ExitCode::from(2);
                    };
                    gateways.push(addr.clone());
                }
                other => {
                    eprintln!("atlas: atlas ls unknown option {other:?}\n{USAGE}");
                    return ExitCode::from(2);
                }
            }
        }
        let runtime = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(error) => {
                eprintln!("atlas: {error}");
                return ExitCode::FAILURE;
            }
        };
        let host = Host::system();
        let ids = Ids::embedded();
        let bus = atlas_usb::NusbBus::new();
        match runtime.block_on(ls::discover(&host, &bus, &ids)) {
            Ok(rows) => {
                let (gw_boards, gw_warnings) = if gateways.is_empty() {
                    (Vec::new(), Vec::new())
                } else {
                    controller::list_gateway_boards(&gateways)
                };
                for warning in &gw_warnings {
                    eprintln!("atlas: gateway warning: {warning}");
                }
                if json {
                    if gateways.is_empty() {
                        println!("{}", ls::json(&rows));
                    } else {
                        println!(
                            "{}",
                            serde_json::json!({ "local": ls::json(&rows), "gateways": gw_boards })
                        );
                    }
                } else {
                    println!("{}", ls::text(&rows));
                    if let Some(rec) = atlas_usb_gateway::discovery::default_discovery_path()
                        .as_deref()
                        .and_then(atlas_usb_gateway::discovery::discover_live)
                    {
                        let serving: Vec<_> =
                            rec.ports.iter().filter(|p| p.state == "serving").collect();
                        if !serving.is_empty() {
                            println!("USB serial boards via local gateway ({}):", rec.url);
                            for port in serving {
                                let dev = port.device.as_deref().unwrap_or("unknown");
                                println!("  {}  {}", port.path, dev);
                            }
                        }
                    }
                    if !gw_boards.is_empty() {
                        println!("boards behind gateways:");
                        for board in &gw_boards {
                            println!(
                                "  {}  serial={}  models={}",
                                board.path(),
                                board.serial.as_deref().unwrap_or("unknown"),
                                if board.models.is_empty() {
                                    "-".to_string()
                                } else {
                                    board.models.join(",")
                                }
                            );
                        }
                    }
                }
                ExitCode::SUCCESS
            }
            Err(message) => {
                eprintln!("atlas: {message}");
                ExitCode::FAILURE
            }
        }
    }

    fn controller_main(args: &[String]) -> ExitCode {
        let runtime = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(error) => {
                eprintln!("atlas: {error}");
                return ExitCode::FAILURE;
            }
        };
        let mut stdout = std::io::stdout().lock();
        let code = runtime.block_on(controller::run(args, &mut stdout));
        let _ = std::io::Write::flush(&mut stdout);
        ExitCode::from(u8::try_from(code.clamp(0, 255)).unwrap_or(1))
    }

    /// atlas-next's environment as `atlas` runs it: the user's state (the pins) and identity.
    fn next_env() -> atlas_next::Env {
        use atlas_next::{Env, default_state_dir, identity::default_path};
        let mut env = Env::new(default_state_dir(
            std::env::var_os("XDG_DATA_HOME"),
            std::env::var_os("HOME"),
        ));
        env.identity_default = default_path(
            std::env::var_os("XDG_CONFIG_HOME"),
            std::env::var_os("HOME"),
            std::env::var_os("APPDATA"),
        );
        env
    }

    /// How long `atlas flash` waits for a named board to answer on Orion before it takes it as not running.
    const SEEN_WAIT: Duration = Duration::from_secs(10);
    /// How long a running board may take to show in its boot ROM after it was asked to restart into it (a Raze took
    /// 22 s, 2026-12-05).
    const ROM_WAIT: Duration = Duration::from_secs(90);

    /// What `atlas flash` does after it chose the way (`flash_choice`).
    enum Next {
        /// The slot install ran, or the choice refused: exit with this status.
        Exit(u8),
        /// The whole-disk write follows, through the ways below.
        WholeDisk,
    }

    fn status(code: i32) -> u8 {
        u8::try_from(code.clamp(0, 255)).unwrap_or(1)
    }

    /// Chooses the way an image goes on the board named by its serial, from the board's state (see `flash_choice`),
    /// and runs the slot install when that is the way. A running board that is to take the whole disk is restarted
    /// into its boot ROM first. A name that is not a board serial (a disk) is left to the whole-disk ways.
    async fn choose_way(
        ids: &Ids,
        options: &Options,
        fresh: bool,
        keep_data: bool,
        no_flasher: Option<&str>,
    ) -> Next {
        use atlas_cli::boot_rom::{in_boot_rom, wait_boot_rom};
        use atlas_cli::flash_choice::{Seen, Way, choose, replaces_line};

        let Some(image) = options.image.clone() else {
            return Next::WholeDisk;
        };
        let scheme = match atlas_first_flash::Scheme::built_in() {
            Ok(scheme) => scheme,
            Err(why) => {
                eprintln!("atlas: {why}");
                return Next::Exit(1);
            }
        };
        let Ok(peer) = scheme.peer(&options.board).map(|peer| peer.to_string()) else {
            return Next::WholeDisk;
        };
        let bus = atlas_usb::NusbBus::new();
        let rom = in_boot_rom(&bus, ids, &options.board).await;
        let gadget = atlas_cli::sysfs::for_board(
            &atlas_cli::sysfs::Host::system(),
            &ids.gadgets,
            None,
            &options.board,
        );
        let usb_boot = match (rom, gadget) {
            (Ok(true), _) => Some("is in its boot ROM"),
            (Ok(false), Ok(Some(_))) => Some("runs its storage gadget"),
            (Ok(false), Ok(None)) => None,
            (Err(why), _) | (_, Err(why)) => {
                eprintln!("atlas: {why}");
                return Next::Exit(1);
            }
        };
        let (path, sha256) = (image.clone(), options.sha256.clone());
        let inspected = match tokio::task::spawn_blocking(move || {
            lemnos_flash::inspect_image(&path, sha256.as_deref())
        })
        .await
        {
            Ok(Ok(inspected)) => inspected,
            Ok(Err(why)) => {
                eprintln!("atlas: {why}");
                return Next::Exit(1);
            }
            Err(error) => {
                eprintln!("atlas: image inspection task failed: {error}");
                return Next::Exit(1);
            }
        };
        let env = next_env();
        let seen = if usb_boot.is_some() {
            Err("not asked: the board is in USB boot".to_owned())
        } else {
            let mut quick = next_env();
            quick.wait = SEEN_WAIT;
            atlas_next::seen(&quick, &peer)
                .await
                .map(|node| Seen::from_node(&node))
        };
        let plan = &inspected.plan;
        let way = match choose(
            fresh,
            usb_boot,
            seen.as_ref().map_err(String::as_str),
            &plan.board,
            &options.board,
            inspected.product.as_deref(),
            keep_data,
        ) {
            Ok(way) => way,
            Err(why) => {
                eprintln!("atlas: {why}");
                return Next::Exit(1);
            }
        };
        // Not locked: the LED holder's lines come from its own task while the slot commands write here.
        let mut out = std::io::stdout();
        let image_text = image.display().to_string();
        match &way {
            Way::Slot { running } => {
                println!(
                    "board: {peer} runs {running}; the image's slot {} goes on through system.slots: its data partition, Orion identity, settings and saved time stay",
                    plan.slot
                );
                if let (Ok(seen), Some(image_product)) = (&seen, inspected.product.as_deref())
                    && let Some(running_product) = seen.product.as_deref()
                    && running_product != image_product
                {
                    println!(
                        "board: --keep-data: {running_product}'s data (/data) stays under {image_product}"
                    );
                }
                // The LED ring is dark while the install and the trial run, and put back after, on every way out
                // (atlas_actions::leds): on the bench it pulls the board's supply down.
                // Held first, then sent: the install waits until the ring is dark or Atlas said why not.
                let dark = match atlas_next::hold_dark(&env, &peer, |line| println!("{line}")) {
                    Ok(mut dark) => {
                        if !dark.settled(LEDS_SETTLE).await {
                            println!(
                                "LEDs: not settled within {} s; the install goes on, and the ring is darkened once the board answers",
                                LEDS_SETTLE.as_secs()
                            );
                        }
                        Some(dark)
                    }
                    Err(why) => {
                        println!("LEDs: not darkened ({why})");
                        None
                    }
                };
                let mut line: Vec<String> = ["slots", &peer, "install", &image_text]
                    .map(str::to_owned)
                    .to_vec();
                // The way chose the slot over another product's data only when asked: the install is told so too.
                if keep_data {
                    line.push("--keep-data".to_owned());
                }
                let mut code = atlas_next::execute(&line, &env, &mut out).await;
                if code == 3 {
                    eprintln!(
                        "atlas: the pin rule refused the board, and nothing was written. To write the whole disk instead (it replaces /data and the Orion identity), give --fresh."
                    );
                }
                if code == 0 && !options.restart {
                    println!(
                        "installed, not booted (--no-restart): atlas slots {peer} trial {} boots it",
                        plan.slot
                    );
                } else if code == 0 {
                    let line: Vec<String> = ["slots", &peer, "trial", &plan.slot]
                        .map(str::to_owned)
                        .to_vec();
                    code = atlas_next::execute(&line, &env, &mut out).await;
                }
                if let Some(dark) = dark {
                    dark.put_back().await;
                }
                Next::Exit(status(code))
            }
            Way::WholeDisk { running, why } => {
                // Before the board is restarted for it.
                if let Some(no_flasher) = no_flasher {
                    eprintln!("atlas: the image goes on as the whole disk ({why}): {no_flasher}");
                    return Next::Exit(1);
                }
                println!("board: {why}: the image goes on as the whole disk");
                if let Some(line) = replaces_line(&way) {
                    println!("{line}");
                }
                if running.is_some() {
                    let line: Vec<String> =
                        ["slots", &peer, "reboot-usb"].map(str::to_owned).to_vec();
                    let code = atlas_next::execute(&line, &env, &mut out).await;
                    if code != 0 {
                        eprintln!(
                            "atlas: the board was not restarted into its boot ROM; nothing was written"
                        );
                        return Next::Exit(status(code));
                    }
                    match wait_boot_rom(&bus, ids, &options.board, ROM_WAIT).await {
                        Ok(true) => println!("board: in its boot ROM"),
                        Ok(false) => {
                            eprintln!(
                                "atlas: the board did not show in its boot ROM within {} s; nothing was written",
                                ROM_WAIT.as_secs()
                            );
                            return Next::Exit(1);
                        }
                        Err(why) => {
                            eprintln!("atlas: {why}");
                            return Next::Exit(1);
                        }
                    }
                }
                Next::WholeDisk
            }
        }
    }

    /// `atlas slots <device> ...`, `atlas last-boot <device>`, `atlas rollback <device>`: atlas-next's commands, with
    /// the same state, identity and pin rule.
    /// `atlas leds <orion address> dark`: keeps the board's LED ring dark until stdin closes, then puts it back
    /// (`atlas_actions::leds`). For a board session run by another program (the board check), which holds this open
    /// for as long as it works. Each step is one line on stdout.
    fn leds_main(args: &[String]) -> ExitCode {
        let [address, verb] = args else {
            eprintln!("atlas: usage: atlas leds <orion address> dark");
            return ExitCode::from(2);
        };
        if verb != "dark" {
            eprintln!("atlas: leds takes only `dark`");
            return ExitCode::from(2);
        }
        let env = next_env();
        let runtime = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(error) => {
                eprintln!("atlas: {error}");
                return ExitCode::FAILURE;
            }
        };
        runtime.block_on(async {
            let dark = match atlas_next::hold_dark(&env, address, |line| println!("{line}")) {
                Ok(dark) => dark,
                Err(why) => {
                    eprintln!("atlas: leds: {why}");
                    return ExitCode::FAILURE;
                }
            };
            // Held until the program that asked closes stdin (or ends, which closes it).
            let _ = tokio::task::spawn_blocking(|| {
                std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink())
            })
            .await;
            dark.put_back().await;
            ExitCode::SUCCESS
        })
    }

    /// `atlas image <file> [--sha256 <hex>]`: reads an image the way `atlas flash` does before it sends anything, and
    /// prints the same line (board, slot, size, digest, stream, first-flash record). Touches no board and no port.
    fn image_main(args: &[String]) -> ExitCode {
        let (path, sha256) = match args {
            [path] => (path, None),
            [path, flag, hex] if flag == "--sha256" => (path, Some(hex.as_str())),
            _ => {
                eprintln!("atlas: usage: atlas image <file> [--sha256 <hex>]");
                return ExitCode::from(2);
            }
        };
        match lemnos_flash::inspect_image(std::path::Path::new(path), sha256) {
            Ok(inspected) => {
                println!("{}", lemnos_flash::image_line(&inspected));
                ExitCode::SUCCESS
            }
            Err(why) => {
                eprintln!("atlas: {why}");
                ExitCode::FAILURE
            }
        }
    }

    fn slots_main(args: &[String]) -> ExitCode {
        use atlas_next::is_trial;
        use std::sync::Arc;
        use tokio::sync::Notify;

        let verb = args[0].as_str();
        let rest: Vec<String> = args[1..].to_vec();
        let mut env = next_env();
        let runtime = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(error) => {
                eprintln!("atlas: {error}");
                return ExitCode::FAILURE;
            }
        };
        // Ctrl-C stops the following of a trial and only a trial, as atlas-next's own command does.
        let line = slots::next_args(verb, &rest).unwrap_or_default();
        let trial = is_trial(&line);
        let code = runtime.block_on(async {
            if trial {
                let stop = Arc::new(Notify::new());
                env.stop = Some(Arc::clone(&stop));
                tokio::spawn(async move {
                    let mut first = true;
                    while tokio::signal::ctrl_c().await.is_ok() {
                        if !first {
                            std::process::exit(130);
                        }
                        first = false;
                        stop.notify_one();
                    }
                });
            }
            let stdout = std::io::stdout();
            let mut out = stdout.lock();
            let code = slots::run(verb, &rest, &env, &mut out).await;
            let _ = std::io::Write::flush(&mut out);
            code
        });
        ExitCode::from(u8::try_from(code).unwrap_or(1))
    }

    /// `atlas console --board <serial> <query>`: one read-only query on the board's gadget console.
    fn console_main(args: &[String]) -> ExitCode {
        use atlas_cli::board_console::{Query, find_tty, read_tty};

        let (mut board, mut query) = (None, None);
        let mut it = args.iter();
        while let Some(arg) = it.next() {
            match arg.as_str() {
                "--board" => board = it.next().cloned(),
                name => match Query::parse(name) {
                    Some(found) if query.is_none() => query = Some(found),
                    _ => {
                        eprintln!(
                            "atlas: console reads slots, watchdog or uptime, once (got {name:?})\n{USAGE}"
                        );
                        return ExitCode::from(2);
                    }
                },
            }
        }
        let (Some(board), Some(query)) = (board, query) else {
            eprintln!(
                "atlas: console needs --board <serial> and one of slots, watchdog, uptime\n{USAGE}"
            );
            return ExitCode::from(2);
        };
        let host = Host::system();
        let result = find_tty(&host.sys, &board).and_then(|tty| {
            println!("console: {tty}, {:?}", query.command());
            read_tty(&host.dev.join(&tty), query)
        });
        match result {
            Ok((text, status)) => {
                println!("{text}");
                println!("console: exit status {status}");
                if status == 0 {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::FAILURE
                }
            }
            Err(message) => {
                eprintln!("atlas: {message}");
                ExitCode::FAILURE
            }
        }
    }

    fn gateway_main(args: &[String]) -> ExitCode {
        let runtime = match tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(error) => {
                eprintln!("atlas: {error}");
                return ExitCode::FAILURE;
            }
        };
        let mut stdout = std::io::stdout().lock();
        let code = runtime.block_on(atlas_cli::gateway::run_gateway(args, &mut stdout));
        let _ = std::io::Write::flush(&mut stdout);
        ExitCode::from(u8::try_from(code.clamp(0, 255)).unwrap_or(1))
    }

    fn tunnel_main(args: &[String]) -> ExitCode {
        let runtime = match tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(error) => {
                eprintln!("atlas: {error}");
                return ExitCode::FAILURE;
            }
        };
        let mut stdout = std::io::stdout().lock();
        let code = runtime.block_on(atlas_cli::gateway::run_tunnel(args, &mut stdout));
        let _ = std::io::Write::flush(&mut stdout);
        ExitCode::from(u8::try_from(code.clamp(0, 255)).unwrap_or(1))
    }

    /// `atlas mcu ...` (and `atlas esp ...`, its earlier name, kept unlisted for scripts that use it): this
    /// computer's ports and espflash; a gateway whose owner is gone is no gateway.
    fn esp_main(args: &[String]) -> ExitCode {
        let parsed = match atlas_cli::esp::parse(args) {
            Ok(parsed) => parsed,
            Err(why) => {
                eprintln!("atlas: {why}");
                return ExitCode::from(2);
            }
        };
        let gateway = atlas_usb_gateway::discovery::default_discovery_path()
            .as_deref()
            .and_then(atlas_usb_gateway::discovery::discover_live);
        let mut stdout = std::io::stdout().lock();
        let code = atlas_cli::esp::run(
            &parsed,
            &atlas_espressif::SysfsPortSource::new(),
            &atlas_espressif::SubprocessRunner::new(),
            gateway.as_ref(),
            &mut stdout,
        );
        let _ = std::io::Write::flush(&mut stdout);
        ExitCode::from(u8::try_from(code.clamp(0, 255)).unwrap_or(1))
    }

    pub fn main() -> ExitCode {
        let args: Vec<String> = std::env::args().skip(1).collect();
        if matches!(args.first().map(String::as_str), Some("-V" | "--version")) {
            println!("atlas {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        if args.first().map(String::as_str) == Some("console") {
            return console_main(&args[1..]);
        }
        if args.first().map(String::as_str) == Some("doctor") {
            return doctor_main(&args[1..]);
        }
        if args.first().map(String::as_str) == Some("controller") {
            return controller_main(&args[1..]);
        }
        if args.first().map(String::as_str) == Some("gateway") {
            return gateway_main(&args[1..]);
        }
        if matches!(args.first().map(String::as_str), Some("mcu" | "esp")) {
            return esp_main(&args[1..]);
        }
        if args.first().map(String::as_str) == Some("tunnel") {
            return tunnel_main(&args[1..]);
        }
        if args.first().map(String::as_str) == Some("ls") {
            return ls_main(&args[1..]);
        }
        if args.first().map(String::as_str) == Some("leds") {
            return leds_main(&args[1..]);
        }
        if args.first().map(String::as_str) == Some("image") {
            return image_main(&args[1..]);
        }
        if matches!(
            args.first().map(String::as_str),
            Some("slots" | "last-boot" | "rollback" | "usb-boot")
        ) {
            return slots_main(&args);
        }
        let Args {
            options,
            lemnos_flasher,
            storage_gadget,
            gateways,
            json,
            fresh,
            keep_data,
        } = match parse(&args) {
            Ok(args) => args,
            Err(message) => {
                if message.is_empty() {
                    println!("{USAGE}");
                    return ExitCode::SUCCESS;
                }
                eprintln!("atlas: {message}\n{USAGE}");
                return ExitCode::from(2);
            }
        };
        if !gateways.is_empty() {
            let Some(image) = options.image.as_deref() else {
                eprintln!("atlas: --gateway requires --image <file>");
                return ExitCode::from(2);
            };
            let selector = (!options.board.is_empty()).then_some(options.board.as_str());
            let mut stdout = std::io::stdout().lock();
            let code = controller::flash_via_gateways(
                &gateways,
                image,
                selector,
                options.gadget_timeout,
                json,
                &mut stdout,
            );
            let _ = std::io::Write::flush(&mut stdout);
            return ExitCode::from(u8::try_from(code.clamp(0, 255)).unwrap_or(1));
        }
        let host = Host::system();
        let ids = Ids::embedded();
        // What writes the whole disk: the Lemnos flasher, or with --storage-gadget (and for the read-only copy) none.
        let flasher = match &options.image {
            Some(_) if !storage_gadget => atlas_first_flash::find_flasher(
                lemnos_flasher.as_deref(),
                &atlas_first_flash::flasher_places(),
            )
            .map(Some)
            .map_err(|why| {
                format!(
                    "{why}, or in --lemnos-flasher. --storage-gadget writes without it and without that check"
                )
            }),
            _ => Ok(None),
        };
        let refuse = |why: &str| {
            eprintln!("atlas: {why}");
            if json {
                println!("{}", json_line(false, &Outcome::default(), Some(why)));
            }
            ExitCode::FAILURE
        };
        // Known to be the whole disk: refused before the board is looked for.
        if fresh && let Err(why) = &flasher {
            return refuse(why);
        }
        let runtime = match if matches!(flasher, Ok(Some(_))) {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
        } else {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
        } {
            Ok(runtime) => runtime,
            Err(error) => {
                eprintln!("atlas: {error}");
                return ExitCode::FAILURE;
            }
        };
        let mut options = options;
        // A board named by its serial: its state chooses the way (flash_choice). A running board of the image's board
        // takes the slot and its /data stays; otherwise the whole disk, with one line before the write saying what
        // it replaces.
        if options.backup.is_none() && !options.board.is_empty() && !flash::is_by_id(&options.board)
        {
            let no_flasher = flasher.as_ref().err().map(String::as_str);
            match runtime.block_on(choose_way(&ids, &options, fresh, keep_data, no_flasher)) {
                Next::Exit(code) => return ExitCode::from(code),
                Next::WholeDisk => {}
            }
        }
        let flasher_may_run = matches!(flasher, Ok(Some(_)))
            && atlas_first_flash::Scheme::built_in()
                .is_ok_and(|scheme| scheme.peer(&options.board).is_ok());
        if options.backup.is_none() && !flasher_may_run {
            // Which board: the one named, or the one board in USB boot. Several with none named, or none, refuse here
            // before a byte is sent (exit 3). A board named by its serial that the flasher writes is not picked here,
            // so a Lemnos flasher already running on it, out of its boot ROM, can be reached over Orion.
            let bus = atlas_usb::NusbBus::new();
            let named = options.board.clone();
            let picked: Result<String, (i32, String)> = runtime.block_on(async {
                if flash::is_by_id(&named) {
                    return Ok(named.clone());
                }
                let rows = ls::discover(&host, &bus, &ids)
                    .await
                    .map_err(|why| (1, why))?;
                ls::pick(&rows, (!named.is_empty()).then_some(named.as_str()))
                    .map_err(|why| (3, why.to_string()))
            });
            match picked {
                Ok(board) => {
                    if options.board.is_empty() {
                        println!("board: {board} is the one board in USB boot; flashing it");
                    }
                    options.board = board;
                }
                Err((code, message)) => {
                    eprintln!("atlas: {message}");
                    if json {
                        println!("{}", json_line(false, &Outcome::default(), Some(&message)));
                    }
                    return ExitCode::from(u8::try_from(code).unwrap_or(1));
                }
            }
        }
        let flasher = match flasher {
            Ok(flasher) => flasher,
            Err(why) => return refuse(&why),
        };
        let mut say = |line: String| println!("{line}");
        let result = runtime.block_on(async {
            let bus = atlas_usb::NusbBus::new();
            if let Some(boot_set) = flasher {
                let image = options
                    .image
                    .clone()
                    .ok_or_else(|| "no image: give --image <file>".to_owned())?;
                let lemnos_options = lemnos_flash::Options {
                    image,
                    board: options.board.clone(),
                    sha256: options.sha256.clone(),
                    boot_set,
                    restart: options.restart,
                    timeout: options.gadget_timeout,
                };
                return lemnos_flash::run(
                    &host,
                    &bus,
                    &ids,
                    &lemnos_options,
                    std::sync::Arc::new(|line: String| println!("{line}")),
                )
                .await;
            }
            match &options.backup {
                Some(backup) => {
                    let disk = flash::gadget(&host, &bus, &ids, &options, &mut say).await?;
                    flash::backup(&disk, backup, &mut say)
                }
                // The write goes through the flash flow, the one engine the app's page runs too.
                None => {
                    flash::flash_through_flow(
                        &host,
                        std::sync::Arc::new(bus),
                        &ids,
                        &options,
                        std::sync::Arc::new(|line: String| println!("{line}")),
                    )
                    .await
                }
            }
        });
        match result {
            Ok(outcome) => {
                if json {
                    println!("{}", json_line(true, &outcome, None));
                }
                ExitCode::SUCCESS
            }
            Err(message) => {
                eprintln!("atlas: {message}");
                if doctor::board_not_seen(&message) {
                    eprintln!("{}", doctor_text(&runtime, DOCTOR_WATCH));
                }
                if json {
                    println!("{}", json_line(false, &Outcome::default(), Some(&message)));
                }
                ExitCode::FAILURE
            }
        }
    }

    /// How long a failed `atlas flash` watches the ports before it reports.
    const DOCTOR_WATCH: Duration = Duration::from_secs(3);

    /// The USB report: the ports watched for `watch`, and the kernel log of the last 10 minutes.
    fn doctor_text(runtime: &tokio::runtime::Runtime, watch: Duration) -> String {
        let samples = runtime.block_on(doctor::watch(
            &Host::system(),
            watch,
            Duration::from_millis(100),
        ));
        doctor::report(&samples, &doctor::kernel_log(10))
    }

    /// `atlas doctor [usb] [--gateway <orion-addr>...] [--watch <seconds>]`: the USB report
    /// (the word `usb` is optional), plus boards in USB boot behind any listed gateways.
    fn doctor_main(args: &[String]) -> ExitCode {
        let mut watch = DOCTOR_WATCH;
        let mut gateways = Vec::new();
        let args = match args.first().map(String::as_str) {
            Some("usb") => &args[1..],
            _ => args,
        };
        let mut it = args.iter();
        while let Some(arg) = it.next() {
            match arg.as_str() {
                "--watch" => match it.next().map(|v| v.parse::<u64>()) {
                    Some(Ok(seconds)) => watch = Duration::from_secs(seconds),
                    _ => {
                        eprintln!("atlas: --watch needs whole seconds\n{USAGE}");
                        return ExitCode::from(2);
                    }
                },
                "--gateway" => match it.next() {
                    Some(addr) => gateways.push(addr.clone()),
                    None => {
                        eprintln!("atlas: --gateway needs an Orion address\n{USAGE}");
                        return ExitCode::from(2);
                    }
                },
                _ => {
                    eprintln!(
                        "atlas: atlas doctor takes only [usb] [--gateway <orion-addr>...] [--watch <seconds>]\n{USAGE}"
                    );
                    return ExitCode::from(2);
                }
            }
        }
        let runtime = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(error) => {
                eprintln!("atlas: {error}");
                return ExitCode::FAILURE;
            }
        };
        println!("{}", doctor_text(&runtime, watch));
        if !gateways.is_empty() {
            let (boards, warnings) = controller::list_gateway_boards(&gateways);
            println!("gateway boards:");
            for warning in &warnings {
                println!("  warning: {warning}");
            }
            if boards.is_empty() {
                println!("  none in USB boot or maskrom behind listed gateways.");
            } else {
                for board in &boards {
                    println!(
                        "  {}  serial={}  models={}",
                        board.path(),
                        board.serial.as_deref().unwrap_or("unknown"),
                        if board.models.is_empty() {
                            "-".to_string()
                        } else {
                            board.models.join(",")
                        }
                    );
                }
            }
        }
        ExitCode::SUCCESS
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn strs(items: &[&str]) -> Vec<String> {
            items.iter().map(|s| (*s).to_owned()).collect()
        }

        #[test]
        fn parse_accepts_lemnos_flasher_and_rejects_conflicts() {
            let parsed = parse(&strs(&[
                "flash",
                "--lemnos-flasher",
                "/tmp/boot-set",
                "--image",
                "/tmp/out.flash",
                "--device",
                "b00a37bc",
            ]))
            .expect("valid lemnos-flasher args");
            assert_eq!(parsed.lemnos_flasher, Some(PathBuf::from("/tmp/boot-set")));
            assert_eq!(parsed.options.board, "b00a37bc");
            assert_eq!(parsed.options.image, Some(PathBuf::from("/tmp/out.flash")));

            let conflict_gadget = parse(&strs(&[
                "flash",
                "--lemnos-flasher",
                "/tmp/boot-set",
                "--storage-gadget",
                "--image",
                "/tmp/out.flash",
            ]));
            assert!(conflict_gadget.is_err());

            let conflict_backup = parse(&strs(&[
                "flash",
                "--lemnos-flasher",
                "/tmp/boot-set",
                "--backup-data",
                "/tmp/backup",
                "--board",
                "b00a37bc",
            ]));
            assert!(conflict_backup.is_err());
        }

        #[test]
        fn parse_wipe_defaults_off_and_rejects_incompatible_modes() {
            let default_args = parse(&strs(&[
                "flash",
                "--image",
                "/tmp/compact.img.xz",
                "--device",
                "b00a37bc",
            ]))
            .expect("default flash args");
            assert!(!default_args.options.wipe);

            let wipe_args = parse(&strs(&[
                "flash",
                "--image",
                "/tmp/compact.img.xz",
                "--device",
                "b00a37bc",
                "--wipe",
                "--storage-gadget",
            ]))
            .expect("opt-in --wipe args");
            assert!(wipe_args.options.wipe);
            assert!(wipe_args.storage_gadget);

            let conflict_backup = parse(&strs(&[
                "flash",
                "--backup-data",
                "/tmp/backup",
                "--board",
                "b00a37bc",
                "--wipe",
            ]));
            assert!(
                conflict_backup
                    .unwrap_err()
                    .contains("cannot be combined with --wipe")
            );
        }

        /// The storage gadget checks nothing about the board, so nothing but its own flag chooses it: not a wipe, its
        /// boot files or its disk's name.
        #[test]
        fn parse_takes_the_storage_gadget_only_by_its_flag() {
            let image = ["flash", "--image", "/tmp/out.flash"];
            let plain = parse(&strs(&image)).expect("an image");
            assert!(!plain.storage_gadget);
            for implied in [
                &["--wipe"][..],
                &["--boot-files", "/tmp/usbboot"],
                &[
                    "--board",
                    "/dev/disk/by-id/usb-Example_0123456789abcdef-0:0",
                ],
            ] {
                let mut line = strs(&image);
                line.extend(strs(implied));
                let why = parse(&line).unwrap_err();
                assert!(
                    why.contains("--storage-gadget") && why.contains("no check"),
                    "{implied:?}: {why}"
                );
                line.push("--storage-gadget".into());
                assert!(parse(&line).expect("by its flag").storage_gadget);
            }
            assert!(
                USAGE.contains("NO BOARD CHECK IS\n                 MADE"),
                "the help says it"
            );
        }
    }
}

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    linux::main()
}

#[cfg(not(target_os = "linux"))]
fn main() -> std::process::ExitCode {
    use std::process::ExitCode;

    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("gateway") => {
            let runtime = match tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(error) => {
                    eprintln!("atlas: could not start runtime: {error}");
                    return ExitCode::FAILURE;
                }
            };
            let mut stdout = std::io::stdout().lock();
            let code = runtime.block_on(atlas_cli::gateway::run_gateway(&args[1..], &mut stdout));
            let _ = std::io::Write::flush(&mut stdout);
            ExitCode::from(u8::try_from(code.clamp(0, 255)).unwrap_or(1))
        }
        Some("tunnel") => {
            let runtime = match tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(error) => {
                    eprintln!("atlas: could not start runtime: {error}");
                    return ExitCode::FAILURE;
                }
            };
            let mut stdout = std::io::stdout().lock();
            let code = runtime.block_on(atlas_cli::gateway::run_tunnel(&args[1..], &mut stdout));
            let _ = std::io::Write::flush(&mut stdout);
            ExitCode::from(u8::try_from(code.clamp(0, 255)).unwrap_or(1))
        }
        Some("controller") => {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(error) => {
                    eprintln!("atlas: could not start runtime: {error}");
                    return ExitCode::FAILURE;
                }
            };
            let mut stdout = std::io::stdout().lock();
            let code = runtime.block_on(atlas_cli::controller::run(&args[1..], &mut stdout));
            let _ = std::io::Write::flush(&mut stdout);
            ExitCode::from(u8::try_from(code.clamp(0, 255)).unwrap_or(1))
        }
        Some(verb @ ("slots" | "last-boot" | "rollback" | "usb-boot")) => {
            let mut env = atlas_next::Env::new(atlas_next::default_state_dir(
                std::env::var_os("XDG_DATA_HOME")
                    .or_else(|| std::env::var_os("LOCALAPPDATA"))
                    .or_else(|| std::env::var_os("APPDATA")),
                std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")),
            ));
            env.identity_default = atlas_next::identity::default_path(
                std::env::var_os("XDG_CONFIG_HOME"),
                std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")),
                std::env::var_os("APPDATA"),
            );
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(error) => {
                    eprintln!("atlas: could not start runtime: {error}");
                    return ExitCode::FAILURE;
                }
            };
            let mut stdout = std::io::stdout().lock();
            let code = runtime.block_on(atlas_cli::slots::run(verb, &args[1..], &env, &mut stdout));
            let _ = std::io::Write::flush(&mut stdout);
            ExitCode::from(u8::try_from(code.clamp(0, 255)).unwrap_or(1))
        }
        Some("-V" | "--version") => {
            println!("atlas {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some("-h" | "--help") | None => {
            println!(
                "usage:\n  \
                 atlas controller status|install|remove|products|boards|flash ...\n  \
                 atlas gateway [--port <9210>] [--lan] [--bind <ip:port>] [--json]\n  \
                 atlas tunnel <remote-orion-addr> [--port <9210>] [--lan] [--listen <ip:port>] [--json]\n  \
                 atlas slots <device> list|install <file> [--keep-data]|trial <slot>|confirm <slot>|remove <slot>|rollback\n  \
                 atlas last-boot <device> [--json]\n  \
                 atlas rollback <device> [--json]\n  \
                 atlas usb-boot <device> [--json]\n  \
                 atlas --version\n\n\
                 <device> is the board's Orion address (orion+tcp://host:port).\n\
                 Local USB boot ROM flashing (`atlas flash`, `ls`, `doctor`) currently requires Linux."
            );
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!(
                "atlas: `{other}` requires Linux (on Windows/macOS, `controller`, `gateway`, `tunnel`, `slots`, `last-boot`, `rollback`, `usb-boot`, and `--version` are supported)"
            );
            ExitCode::from(2)
        }
    }
}
