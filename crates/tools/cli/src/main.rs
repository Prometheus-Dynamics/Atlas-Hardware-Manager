//! `atlas`: see docs/flash-cli.md.

#[cfg(target_os = "linux")]
mod linux {

    use std::path::PathBuf;
    use std::process::ExitCode;
    use std::time::Duration;

    use atlas_cli::flash::{self, Backup, Options, Outcome};
    use atlas_cli::ids::Ids;
    use atlas_cli::sysfs::Host;

    const USAGE: &str = "usage:
  atlas flash --image <file.img[.xz]> --board <serial | by-id> [--sha256 <hex>] [--no-restart] [--json]
  atlas flash --backup-data <new dir> --board <serial | by-id> [--path /data/<dir>] [--data-label <label> | --data-part <n>] [--json]
options:
  --board        the board's boot ROM serial (it is in USB boot), or its storage gadget: the serial, or the
                 /dev/disk/by-id/ link or name of the gadget's disk. Never /dev/sdX.
  --sha256       the SHA-256 of the decoded image; the read-back must equal it
  --boot-files   the storage gadget's boot files (default: ATLAS_USBBOOT_DIR, else
                 /usr/lib/atlas-hardware-manager/usbboot/mass-storage-gadget64)
  --path         with --backup-data: what to copy (default /data: all of it)
  --data-label   with --backup-data: the data filesystem's ext4 label (default lemnos-data)
  --data-part    with --backup-data: the data partition's number, in place of the label
  --timeout      seconds to wait for the storage gadget after the boot (default 90)
  --json         one JSON line with the outcome at the end";

    const DEFAULT_BOOT_FILES: &str =
        "/usr/lib/atlas-hardware-manager/usbboot/mass-storage-gadget64";

    #[derive(Debug)]
    struct Args {
        options: Options,
        json: bool,
    }

    fn parse(args: &[String]) -> Result<Args, String> {
        let mut it = args.iter();
        match it.next().map(String::as_str) {
            Some("flash") => {}
            Some("-h" | "--help") | None => return Err(String::new()),
            Some(other) => return Err(format!("unknown command {other:?}; the command is flash")),
        }
        let (mut image, mut board, mut sha256, mut boot_files, mut dest) =
            (None, None, None, None, None);
        let (mut path, mut label, mut part, mut timeout) = (None, None, None, None);
        let (mut restart, mut json) = (true, false);
        while let Some(arg) = it.next() {
            let mut value = || {
                it.next()
                    .cloned()
                    .ok_or_else(|| format!("{arg} needs a value"))
            };
            match arg.as_str() {
                "--image" => image = Some(PathBuf::from(value()?)),
                "--board" => board = Some(value()?),
                "--sha256" => sha256 = Some(value()?),
                "--boot-files" => boot_files = Some(PathBuf::from(value()?)),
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
                "--json" => json = true,
                "-h" | "--help" => return Err(String::new()),
                other => return Err(format!("unknown option {other:?}")),
            }
        }
        let board = board.ok_or("--board is needed")?;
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
                boot_files: boot_files
                    .or_else(|| std::env::var_os("ATLAS_USBBOOT_DIR").map(PathBuf::from))
                    .unwrap_or_else(|| PathBuf::from(DEFAULT_BOOT_FILES)),
                restart,
                backup,
                gadget_timeout: Duration::from_secs(timeout.unwrap_or(90)),
            },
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
            "sha256": outcome.sha256,
            "read_back_sha256": outcome.read_back_sha256,
            "restarted": outcome.restarted,
            "backup_files": outcome.backup_files,
            "backup_manifest": outcome.backup_manifest,
        })
        .to_string()
    }

    pub fn main() -> ExitCode {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let Args { options, json } = match parse(&args) {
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
        let host = Host::system();
        let ids = Ids::embedded();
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
        let mut say = |line: String| println!("{line}");
        let result = runtime.block_on(async {
            let bus = atlas_usb::NusbBus::new();
            let disk = flash::gadget(&host, &bus, &ids, &options, &mut say).await?;
            match &options.backup {
                Some(backup) => flash::backup(&disk, backup, &mut say),
                None => flash::write(&host, &ids, &disk, &options, &mut say),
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
                if json {
                    println!("{}", json_line(false, &Outcome::default(), Some(&message)));
                }
                ExitCode::FAILURE
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    linux::main()
}

#[cfg(not(target_os = "linux"))]
fn main() -> std::process::ExitCode {
    eprintln!("atlas: this command line runs on Linux only (docs/flash-cli.md)");
    std::process::ExitCode::FAILURE
}
