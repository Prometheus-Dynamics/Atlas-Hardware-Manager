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

    const USAGE: &str = "usage:
  atlas ls [--gateway <orion-addr>...] [--json]              every board in USB boot or running its storage gadget
                                                            on this computer or behind listed gateways
  atlas flash --image <file.img[.xz]> [--device <serial | path | by-id>] [--gateway <orion-addr>...] [--sha256 <hex>] [--wipe] [--no-restart] [--json]
                                                            with no --device: the one board in USB boot flashes; with
                                                            several, name one with --device; --wipe zeroes residual
                                                            eMMC past the compact image (off by default)
  atlas doctor [usb] [--gateway <orion-addr>...] [--watch <seconds>]
                                                            why a board does not show: local ports and gateway boards
  atlas controller status|install|remove|products|boards|flash ...
                                                            manage a SystemCore controller and boards behind its gateway
  atlas slots <device> list|install <file>|trial <slot>|confirm <slot>|remove <slot>|rollback
                                                            a board's slots, through atlas-next's commands (one core)
  atlas last-boot <device> [--json]                          why the board's last boot ended
  atlas rollback <device> [--json]                           restart a running trial the board has not confirmed: it
                                                            comes back in the default slot
  atlas usb-boot <device> [--json]                           restart the running board into USB boot, through the board's
                                                            own way back: no boot button, no port, no SSH
  <device> for slots, last-boot and rollback is the board's Orion address (orion+tcp://host:port); behind a gateway
  use <gateway>/<port> or serial with --gateway <orion-addr>.
  atlas flash --backup-data <new dir> --board <serial | by-id> [--path /data/<dir>] [--data-label <label> | --data-part <n>] [--json]
  atlas flash --backup-data <new dir> --board <serial | by-id> [--path /data/<dir>] [--data-label <label> | --data-part <n>] [--json]
  atlas flasher status --board <serial> [--boot-set <dir>]   boot into the flasher if needed; hello, info, partitions
  atlas flasher backup --board <serial> --dest <new dir> [--data-label <label> | --data-part <n>] [--whole-disk]
  atlas flasher read   --board <serial> --offset <bytes> --length <bytes> --out <new file>
  atlas flasher write  --board <serial> --image <raw .img>     write, then verify against the image's sha256
  atlas flasher reboot --board <serial> --into emmc|usb-boot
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
  --boot-files   a folder of the storage gadget's boot files: the three pinned files as downloaded (boot.img,
                 config.txt, bootfiles.bin; checked by SHA-256) or an unpacked set (default: ATLAS_USBBOOT_DIR,
                 else Raspberry Pi's pinned set, fetched on the first flash into ~/.cache/atlas/usbboot)
  --lemnos-flasher
                 a folder holding the Lemnos RAM flasher boot set (bootfiles.bin, boot.img, config.txt); flashes
                 end-to-end over Orion through system.flash/1 (or set ATLAS_LEMNOS_FLASHER_DIR)
  --wipe         opt-in full-disk wipe: zero all residual eMMC bytes past the written compact image (default: off)
  --path         with --backup-data: what to copy (default /data: all of it)
  --data-label   with --backup-data: the data filesystem's ext4 label (default lemnos-data)
  --data-part    with --backup-data: the data partition's number, in place of the label
  --timeout      seconds to wait for the storage gadget after the boot (default 90)
  --json         one JSON line with the outcome at the end
  --whole-disk   with flasher backup: also the whole disk raw (emmc.img); without it, only the partition table, p1
                 and the data partition are read (no backup happens unless asked for)
  --boot-set     with flasher: the flasher's boot set, served when the board is in its boot ROM (default:
                 ATLAS_FLASHER_DIR, else /usr/lib/atlas-hardware-manager/usbboot/flasher)";

    const DEFAULT_FLASHER: &str = "/usr/lib/atlas-hardware-manager/usbboot/flasher";

    #[derive(Debug)]
    struct Args {
        options: Options,
        lemnos_flasher: Option<PathBuf>,
        gateways: Vec<String>,
        json: bool,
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
        let (mut restart, mut wipe, mut json) = (true, false, false);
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
                "--json" => json = true,
                "-h" | "--help" => return Err(String::new()),
                other => return Err(format!("unknown option {other:?}")),
            }
        }
        if lemnos_flasher.is_some() && boot_files.is_some() {
            return Err("give --lemnos-flasher or --boot-files, not both".into());
        }
        if lemnos_flasher.is_some() && dest.is_some() {
            return Err("--lemnos-flasher cannot be combined with --backup-data".into());
        }
        let lemnos_flasher = if dest.is_none() && boot_files.is_none() {
            lemnos_flasher
                .or_else(|| std::env::var_os("ATLAS_LEMNOS_FLASHER_DIR").map(PathBuf::from))
        } else {
            None
        };
        if wipe && lemnos_flasher.is_some() {
            return Err(
                "--wipe is not supported with --lemnos-flasher yet (Lemnos system.flash/1 has no whole-disk wipe method); omit --lemnos-flasher to wipe through the storage gadget"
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
        let backup = match dest {
            Some(dest) => {
                if image.is_some() {
                    return Err("--backup-data reads only; it takes no --image".into());
                }
                if wipe {
                    return Err(
                        "--backup-data reads only; it cannot be combined with --wipe".into(),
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
            gateways,
            json,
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

    /// `atlas slots <device> ...`, `atlas last-boot <device>`, `atlas rollback <device>`: atlas-next's commands, with
    /// the same state, identity and pin rule.
    fn slots_main(args: &[String]) -> ExitCode {
        use atlas_next::{Env, default_state_dir, identity::default_path, is_trial};
        use std::sync::Arc;
        use tokio::sync::Notify;

        let verb = args[0].as_str();
        let rest: Vec<String> = args[1..].to_vec();
        let mut env = Env::new(default_state_dir(
            std::env::var_os("XDG_DATA_HOME"),
            std::env::var_os("HOME"),
        ));
        env.identity_default = default_path(
            std::env::var_os("XDG_CONFIG_HOME"),
            std::env::var_os("HOME"),
            std::env::var_os("APPDATA"),
        );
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

    pub fn main() -> ExitCode {
        let args: Vec<String> = std::env::args().skip(1).collect();
        if args.first().map(String::as_str) == Some("flasher") {
            return flasher_main(&args[1..]);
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
        if args.first().map(String::as_str) == Some("ls") {
            return ls_main(&args[1..]);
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
            gateways,
            json,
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
        let runtime = match if lemnos_flasher.is_some() {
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
        if options.backup.is_none() && (lemnos_flasher.is_none() || options.board.is_empty()) {
            // Which board: the one named, or the one board in USB boot. Several with none named, or none, refuse here
            // before a byte is sent (exit 3). With --lemnos-flasher and an explicit --device, skip ls::pick so an
            // already-running Lemnos flasher on Orion can be reached even after leaving USB boot ROM.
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
        let mut say = |line: String| println!("{line}");
        let result = runtime.block_on(async {
            let bus = atlas_usb::NusbBus::new();
            if let Some(boot_set) = lemnos_flasher {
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
    /// `atlas flasher <step>`: each step boots the board into the flasher when it is in its boot ROM, connects
    /// (`hello` refuses another board), and does that step.
    fn flasher_main(args: &[String]) -> ExitCode {
        use atlas_cli::flasher;
        use atlas_flasher_proto::RebootInto;

        let mut it = args.iter();
        let step = it.next().cloned().unwrap_or_default();
        let mut board = None;
        let mut boot_set = None;
        let mut dest = None;
        let mut label = "lemnos-data".to_string();
        let mut part = None;
        let mut offset = None;
        let mut length = None;
        let mut out = None;
        let mut image = None;
        let mut into = None;
        let mut timeout = Duration::from_secs(90);
        let mut whole_disk = false;
        let mut problem = None;
        while let Some(arg) = it.next() {
            if arg == "--whole-disk" {
                whole_disk = true;
                continue;
            }
            let Some(value) = it.next().cloned() else {
                problem = Some(format!("{arg} needs a value"));
                break;
            };
            match arg.as_str() {
                "--board" => board = Some(value),
                "--boot-set" => boot_set = Some(PathBuf::from(value)),
                "--dest" => dest = Some(PathBuf::from(value)),
                "--data-label" => label = value,
                "--data-part" => part = value.parse::<usize>().ok(),
                "--offset" => offset = value.parse::<u64>().ok(),
                "--length" => length = value.parse::<u64>().ok(),
                "--out" => out = Some(PathBuf::from(value)),
                "--image" => image = Some(PathBuf::from(value)),
                "--into" => {
                    into = match value.as_str() {
                        "emmc" => Some(RebootInto::Emmc),
                        "usb-boot" => Some(RebootInto::UsbBoot),
                        _ => None,
                    }
                }
                "--timeout" => timeout = Duration::from_secs(value.parse::<u64>().unwrap_or(90)),
                other => problem = Some(format!("unknown option {other}")),
            }
        }
        let Some(board) = board.filter(|_| problem.is_none()) else {
            eprintln!(
                "atlas: {}\n{USAGE}",
                problem.unwrap_or_else(|| "--board is needed".into())
            );
            return ExitCode::from(2);
        };
        let boot_set = boot_set
            .or_else(|| std::env::var_os("ATLAS_FLASHER_DIR").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from(DEFAULT_FLASHER));
        let runtime = match tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(error) => {
                eprintln!("atlas: {error}");
                return ExitCode::FAILURE;
            }
        };
        let mut say = |line: String| println!("{line}");
        let result: Result<(), String> = runtime.block_on(async {
            let bus = atlas_usb::NusbBus::new();
            let ids = Ids::embedded();
            if flasher::boot_rom(&Host::system(), &bus, &ids, &board, &boot_set, &mut say).await? {
                say(format!(
                    "boot: served; waiting up to {} s for the flasher",
                    timeout.as_secs()
                ));
            }
            let (mut link, _hello) = flasher::connect(&board, timeout, &mut say).await?;
            let emmc = link.info().await.map_err(|error| error.to_string())?;
            say(format!(
                "info: eMMC {} bytes, name {}, manfid {}, life_time {}, pre_eol_info {}",
                emmc.size,
                emmc.name.as_deref().unwrap_or("?"),
                emmc.manfid.as_deref().unwrap_or("?"),
                emmc.life_time.as_deref().unwrap_or("?"),
                emmc.pre_eol_info.as_deref().unwrap_or("?")
            ));
            match step.as_str() {
                "status" => {
                    for part in flasher::table(&mut link).await? {
                        let head = flasher::read_bytes(&mut link, part.offset, 4096).await?;
                        say(format!(
                            "part: p{} at {} B, {} B, {}",
                            part.index,
                            part.offset,
                            part.length,
                            flasher::filesystem(&head)
                        ));
                    }
                    Ok(())
                }
                "backup" => {
                    let dest = dest.ok_or("--dest is needed")?;
                    let outcome = flasher::backup(
                        &mut link, emmc.size, &dest, &label, part, whole_disk, &mut say,
                    )
                    .await?;
                    say(format!(
                        "backup: done: {} bytes read{}, {} files with sha256s in {}",
                        outcome.bytes,
                        if whole_disk {
                            format!(", emmc.img sha256 {}", outcome.sha256)
                        } else {
                            String::new()
                        },
                        outcome.backup_files,
                        outcome
                            .backup_manifest
                            .map(|path| path.display().to_string())
                            .unwrap_or_default()
                    ));
                    Ok(())
                }
                "read" => {
                    let (Some(offset), Some(length), Some(out)) = (offset, length, out) else {
                        return Err("read needs --offset, --length and --out".into());
                    };
                    let sha = flasher::copy_raw(&mut link, offset, length, &out, &mut say).await?;
                    say(format!("read: {} sha256 {sha}", out.display()));
                    Ok(())
                }
                "write" => {
                    let image =
                        image.ok_or("--image is needed (a raw .img; decode an .xz first)")?;
                    flasher::write(&mut link, &image, &mut say)
                        .await
                        .map(|_| ())
                }
                "reboot" => {
                    let into = into.ok_or("--into emmc|usb-boot is needed")?;
                    flasher::reboot(&mut link, into).await?;
                    say(format!("reboot: the board is restarting into {into:?}"));
                    Ok(())
                }
                other => Err(format!("unknown flasher step {other:?}")),
            }
        });
        match result {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("atlas: {message}");
                if doctor::board_not_seen(&message) {
                    eprintln!("{}", doctor_text(&runtime, DOCTOR_WATCH));
                }
                ExitCode::FAILURE
            }
        }
    }

    /// How long a failed `atlas flash` / `atlas flasher` watches the ports before it reports.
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

            let conflict_boot = parse(&strs(&[
                "flash",
                "--lemnos-flasher",
                "/tmp/boot-set",
                "--boot-files",
                "/tmp/usbboot",
                "--image",
                "/tmp/out.flash",
            ]));
            assert!(conflict_boot.is_err());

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
            ]))
            .expect("opt-in --wipe args");
            assert!(wipe_args.options.wipe);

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

            let conflict_lemnos = parse(&strs(&[
                "flash",
                "--lemnos-flasher",
                "/tmp/boot-set",
                "--image",
                "/tmp/compact.img.xz",
                "--device",
                "b00a37bc",
                "--wipe",
            ]));
            assert!(
                conflict_lemnos
                    .unwrap_err()
                    .contains("--wipe is not supported with --lemnos-flasher")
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
        Some("-h" | "--help") | None => {
            println!(
                "usage:\n  \
                 atlas controller status|install|remove|products|boards|flash ...\n  \
                 atlas slots <device> list|install <file>|trial <slot>|confirm <slot>|remove <slot>|rollback\n  \
                 atlas last-boot <device> [--json]\n  \
                 atlas rollback <device> [--json]\n  \
                 atlas usb-boot <device> [--json]\n\n\
                 <device> is the board's Orion address (orion+tcp://host:port).\n\
                 Local USB boot ROM flashing (`atlas flash`, `ls`, `doctor`) currently requires Linux."
            );
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!(
                "atlas: `{other}` requires Linux (on Windows/macOS, `controller`, `slots`, `last-boot`, `rollback`, and `usb-boot` are supported)"
            );
            ExitCode::from(2)
        }
    }
}
