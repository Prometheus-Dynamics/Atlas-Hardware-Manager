//! The command line, read by hand: the command set is small and a parser crate would be a
//! dependency for a test tool.

use std::path::PathBuf;

/// What the command does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verb {
    Fingerprint,
    Pin,
    Repin,
    Enrol,
    List,
    Install(PathBuf),
    Trial(String),
    Confirm(String),
    Remove(String),
    /// `hold <address> <seconds>`: the bench's hold check, for this many seconds.
    Hold(u64),
    /// `time <address> <seconds>`: the bench's check that the board takes this computer's time.
    Time(u64),
    /// `last-boot <address>`: the board's boot history, its last boot in plain words.
    LastBoot,
    /// `rollback <address>`: restarts a running, unconfirmed trial back to the default slot.
    Rollback,
    /// `reboot-usb <address> [target]`: restarts the running board into USB boot, through the board's own way back
    /// (`system.reboot`'s `reboot_to`). The target is the board file's, `rpiboot` unless given.
    RebootUsb(String),
    /// `offers <address> --out <file>`: bench only. Records what the board's node offers (facts, resources and
    /// each device's describe, topics) into one JSON file, for the sim's fixture.
    Offers(PathBuf),
}

/// One parsed command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    /// The address text, as given.
    pub address: String,
    pub verb: Verb,
    pub json: bool,
    pub state: Option<PathBuf>,
    /// `--reflashed`: only for `repin`.
    pub reflashed: bool,
    /// `--identity <file>`: the identity file, instead of the default one.
    pub identity: Option<PathBuf>,
}

/// What the arguments say.
#[derive(Debug, PartialEq, Eq)]
pub enum Parsed {
    Run(Command),
    /// `bench-key <directory>`: a command that needs no board.
    BenchKey {
        directory: PathBuf,
        json: bool,
    },
    /// `identity`: the PC's client identity (made if absent), with `--identity` and `--json`.
    Identity {
        identity: Option<PathBuf>,
        json: bool,
    },
    /// `cycle`: the milestone's slot cycle in one run, with a scorecard.
    Cycle(CycleArgs),
    /// `usb-boot`: USB boot a board through an agent with a built image's boot files.
    UsbBoot(UsbBootOptions),
    /// `esp`: discover, inspect, flash, watch, or recover Espressif USB-serial boards.
    Esp(Box<crate::esp::EspArgs>),
    Help,
    Usage(String),
}

/// The operands of `cycle`: see [`parse_cycle`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CycleArgs {
    pub address: String,
    /// `--good <image>`: an OS image whose slot boots.
    pub good: PathBuf,
    /// `--bad <image>`: an OS image whose slot does not come up (its trial must fall back by itself).
    pub bad: PathBuf,
    /// `--scorecard <file>`: where the scorecard is written (text; `--json` also writes JSON beside it).
    pub scorecard: PathBuf,
    pub state: Option<PathBuf>,
    pub identity: Option<PathBuf>,
    pub json: bool,
    /// `--dry-run`: prints the steps and their return paths; sends nothing to any board.
    pub dry_run: bool,
}

/// What `usb-boot` was asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsbBootOptions {
    /// The agent's `host:port` (plain http). `None` with `--serve-dir`, which serves from this PC.
    pub agent: Option<String>,
    /// The board's USB port on the agent's host, sysfs form (`3-1.1.4.1`).
    pub port: String,
    /// `--image <file>`: the product's OS image (`.img.xz` or `.img`). The slot's signed manifest and
    /// boot list, and the boot partition, are both read from it.
    pub image: PathBuf,
    pub pubkey: PathBuf,
    /// The directory holding `bootcode5.bin` (default: the repository's Pi flasher files).
    pub bootfiles: Option<PathBuf>,
    pub timeout_s: Option<u64>,
    pub dry_run: bool,
    /// `--bay-exact`: serve the partition image byte for byte as `boot.img` (boot_ramdisk=1).
    pub bay_exact: bool,
    /// `--control padded --base <image>`: a control run (needs `--bay-exact`).
    pub control: Option<crate::usb_boot::Control>,
    /// `--serve-dir <dir>`: write the checked BAY-EXACT set and the Pi's second stage into a new
    /// directory for Raspberry Pi's `rpiboot -d` on this PC, instead of sending it to an agent.
    pub serve_dir: Option<PathBuf>,
}

/// Reads the arguments after the program name.
#[must_use]
pub fn parse(args: &[String]) -> Parsed {
    match args.first().map(String::as_str) {
        None | Some("-h" | "--help" | "help") => return Parsed::Help,
        Some("slots" | "enrol") => {}
        Some("identity") => return parse_identity(&args[1..]),
        Some("bench-key") => return parse_bench_key(&args[1..]),
        Some("cycle") => return parse_cycle(&args[1..]),
        Some("usb-boot") => return parse_usb_boot(&args[1..]),
        Some("hold") => return parse_seconds("hold", Verb::Hold, &args[1..]),
        Some("time") => return parse_seconds("time", Verb::Time, &args[1..]),
        Some("offers") => return parse_offers(&args[1..]),
        Some("esp") => return parse_esp(&args[1..]),
        Some(other) => {
            return Parsed::Usage(format!(
                "unknown command {other:?}; the commands are slots, enrol, identity, bench-key, cycle, usb-boot, hold, time, offers and esp"
            ));
        }
    }
    let enrol = args[0] == "enrol";
    let mut positional: Vec<&str> = Vec::new();
    let mut json = false;
    let mut reflashed = false;
    let mut state = None;
    let mut identity = None;
    let mut rest = args[1..].iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "-h" | "--help" => return Parsed::Help,
            "--json" => json = true,
            "--reflashed" => reflashed = true,
            "--state" => match rest.next() {
                Some(dir) => state = Some(PathBuf::from(dir)),
                None => return Parsed::Usage("--state needs a directory".into()),
            },
            "--identity" => match rest.next() {
                Some(file) => identity = Some(PathBuf::from(file)),
                None => return Parsed::Usage("--identity needs a file".into()),
            },
            flag if flag.starts_with("--") => {
                return Parsed::Usage(format!("unknown option {flag}"));
            }
            _ => positional.push(arg),
        }
    }
    if enrol {
        if reflashed {
            return Parsed::Usage("--reflashed is only for repin".into());
        }
        return match positional.as_slice() {
            [address] => Parsed::Run(Command {
                address: (*address).to_owned(),
                verb: Verb::Enrol,
                json,
                state,
                reflashed: false,
                identity,
            }),
            _ => Parsed::Usage("enrol takes one address: enrol <address>".into()),
        };
    }
    let [address, verb, operands @ ..] = positional.as_slice() else {
        return Parsed::Usage("a command needs an address and a command".into());
    };
    let verb = match (*verb, operands) {
        ("fingerprint", []) => Verb::Fingerprint,
        ("pin", []) => Verb::Pin,
        ("repin", []) => Verb::Repin,
        ("list", []) => Verb::List,
        ("install", [path]) => Verb::Install(PathBuf::from(path)),
        ("trial", [id]) => Verb::Trial((*id).to_owned()),
        ("confirm", [id]) => Verb::Confirm((*id).to_owned()),
        ("remove", [id]) => Verb::Remove((*id).to_owned()),
        ("last-boot", []) => Verb::LastBoot,
        ("rollback", []) => Verb::Rollback,
        ("reboot-usb", []) => Verb::RebootUsb("rpiboot".to_owned()),
        ("reboot-usb", [target]) => Verb::RebootUsb((*target).to_owned()),
        (other, _) => {
            return Parsed::Usage(format!(
                "{other:?} is not a command, or has the wrong operands"
            ));
        }
    };
    if reflashed && verb != Verb::Repin {
        return Parsed::Usage("--reflashed is only for repin".into());
    }
    Parsed::Run(Command {
        address: (*address).to_owned(),
        verb,
        json,
        state,
        reflashed,
        identity,
    })
}

/// Reads the options of `usb-boot`. Every value option takes one operand; `--dry-run` takes none.
fn parse_usb_boot(args: &[String]) -> Parsed {
    let mut agent = None;
    let mut port = None;
    let mut image = None;
    let mut pubkey = None;
    let mut bootfiles = None;
    let mut timeout_s = None;
    let mut dry_run = false;
    let mut bay_exact = false;
    let mut serve_dir = None;
    let mut control_kind = None;
    let mut base = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let slot = match arg.as_str() {
            "-h" | "--help" => return Parsed::Help,
            "--dry-run" => {
                dry_run = true;
                continue;
            }
            "--bay-exact" => {
                bay_exact = true;
                continue;
            }
            "--control" => &mut control_kind,
            "--base" => &mut base,
            "--agent" => &mut agent,
            "--port" => &mut port,
            "--image" => &mut image,
            "--pubkey" => &mut pubkey,
            "--bootfiles" => &mut bootfiles,
            "--timeout" => &mut timeout_s,
            "--serve-dir" => &mut serve_dir,
            other => return Parsed::Usage(format!("usb-boot: unknown option {other:?}")),
        };
        match rest.next() {
            Some(value) => *slot = Some(value.clone()),
            None => return Parsed::Usage(format!("{arg} needs a value")),
        }
    }
    let timeout_s = match timeout_s.map(|text| text.parse::<u64>()) {
        None => None,
        Some(Ok(seconds)) => Some(seconds),
        Some(Err(_)) => return Parsed::Usage("--timeout takes whole seconds".into()),
    };
    let control = match (control_kind.as_deref(), base) {
        (None, None) => None,
        (Some("padded"), Some(base)) => Some(crate::usb_boot::Control::Padded {
            base: PathBuf::from(base),
        }),
        (Some("padded"), None) => {
            return Parsed::Usage("--control padded needs --base <A's image>".into());
        }
        (Some(other), _) => {
            return Parsed::Usage(format!("--control takes padded (got {other:?})"));
        }
        (None, Some(_)) => return Parsed::Usage("--base is for --control padded".into()),
    };
    match (agent.is_some() || serve_dir.is_some(), port, image, pubkey) {
        (true, Some(port), Some(image), Some(pubkey)) => {
            if agent.is_some() && serve_dir.is_some() {
                return Parsed::Usage(
                    "usb-boot takes --agent (serve through the agent) or --serve-dir (serve from this PC with rpiboot), not both".into(),
                );
            }
            Parsed::UsbBoot(UsbBootOptions {
                agent,
                port,
                image: PathBuf::from(image),
                pubkey: PathBuf::from(pubkey),
                bootfiles: bootfiles.map(PathBuf::from),
                timeout_s,
                dry_run,
                bay_exact,
                control,
                serve_dir: serve_dir.map(PathBuf::from),
            })
        }
        _ => Parsed::Usage(
            "usb-boot needs --agent or --serve-dir, and --port, --image and --pubkey".into(),
        ),
    }
}

/// Reads the operands of `identity`: no operand, `--identity <file>`, `--json`, `--help`.
fn parse_identity(args: &[String]) -> Parsed {
    let mut identity = None;
    let mut json = false;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "-h" | "--help" => return Parsed::Help,
            "--json" => json = true,
            "--identity" => match rest.next() {
                Some(file) => identity = Some(PathBuf::from(file)),
                None => return Parsed::Usage("--identity needs a file".into()),
            },
            other => return Parsed::Usage(format!("identity takes no operand: {other:?}")),
        }
    }
    Parsed::Identity { identity, json }
}

/// Reads the operands of `cycle`: `<address>`, `--good <image>`, `--bad <image>`,
/// `--scorecard <file>`, and optionally `--state`, `--identity`, `--json`, `--dry-run`, `--help`.
fn parse_cycle(args: &[String]) -> Parsed {
    let mut positional: Vec<&str> = Vec::new();
    let mut good = None;
    let mut bad = None;
    let mut scorecard = None;
    let mut state = None;
    let mut identity = None;
    let mut json = false;
    let mut dry_run = false;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let mut value = |flag: &str| match rest.next() {
            Some(text) => Ok(PathBuf::from(text)),
            None => Err(format!("{flag} needs a value")),
        };
        match arg.as_str() {
            "-h" | "--help" => return Parsed::Help,
            "--json" => json = true,
            "--dry-run" => dry_run = true,
            "--good" => match value("--good") {
                Ok(path) => good = Some(path),
                Err(why) => return Parsed::Usage(why),
            },
            "--bad" => match value("--bad") {
                Ok(path) => bad = Some(path),
                Err(why) => return Parsed::Usage(why),
            },
            "--scorecard" => match value("--scorecard") {
                Ok(path) => scorecard = Some(path),
                Err(why) => return Parsed::Usage(why),
            },
            "--state" => match value("--state") {
                Ok(path) => state = Some(path),
                Err(why) => return Parsed::Usage(why),
            },
            "--identity" => match value("--identity") {
                Ok(path) => identity = Some(path),
                Err(why) => return Parsed::Usage(why),
            },
            flag if flag.starts_with("--") => {
                return Parsed::Usage(format!("unknown option {flag}"));
            }
            _ => positional.push(arg),
        }
    }
    let [address] = positional.as_slice() else {
        return Parsed::Usage("cycle takes one address: cycle <address> --good <image> --bad <image> --scorecard <file>".into());
    };
    let (Some(good), Some(bad), Some(scorecard)) = (good, bad, scorecard) else {
        return Parsed::Usage(
            "cycle needs --good <image>, --bad <image> and --scorecard <file>".into(),
        );
    };
    Parsed::Cycle(CycleArgs {
        address: (*address).to_owned(),
        good,
        bad,
        scorecard,
        state,
        identity,
        json,
        dry_run,
    })
}

/// Reads the operands of `offers`: `<address>`, `--out <file>` (required), and optionally `--state`,
/// `--identity`, `--json`, `--help`.
fn parse_offers(args: &[String]) -> Parsed {
    let mut positional: Vec<&str> = Vec::new();
    let mut out = None;
    let mut state = None;
    let mut identity = None;
    let mut json = false;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "-h" | "--help" => return Parsed::Help,
            "--json" => json = true,
            "--out" => match rest.next() {
                Some(file) => out = Some(PathBuf::from(file)),
                None => return Parsed::Usage("--out needs a file".into()),
            },
            "--state" => match rest.next() {
                Some(dir) => state = Some(PathBuf::from(dir)),
                None => return Parsed::Usage("--state needs a directory".into()),
            },
            "--identity" => match rest.next() {
                Some(file) => identity = Some(PathBuf::from(file)),
                None => return Parsed::Usage("--identity needs a file".into()),
            },
            flag if flag.starts_with("--") => {
                return Parsed::Usage(format!("unknown option {flag}"));
            }
            _ => positional.push(arg),
        }
    }
    let ([address], Some(out)) = (positional.as_slice(), out) else {
        return Parsed::Usage(
            "offers takes an address and --out <file>: offers <address> --out <file.json>".into(),
        );
    };
    Parsed::Run(Command {
        address: (*address).to_owned(),
        verb: Verb::Offers(out),
        json,
        state,
        reflashed: false,
        identity,
    })
}

/// Reads the operands of `hold` and of `time`: `<address>`, `<seconds>`, and optionally `--state`,
/// `--identity`, `--json`, `--help`.
fn parse_seconds(name: &str, verb: fn(u64) -> Verb, args: &[String]) -> Parsed {
    let mut positional: Vec<&str> = Vec::new();
    let mut state = None;
    let mut identity = None;
    let mut json = false;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "-h" | "--help" => return Parsed::Help,
            "--json" => json = true,
            "--state" => match rest.next() {
                Some(dir) => state = Some(PathBuf::from(dir)),
                None => return Parsed::Usage("--state needs a directory".into()),
            },
            "--identity" => match rest.next() {
                Some(file) => identity = Some(PathBuf::from(file)),
                None => return Parsed::Usage("--identity needs a file".into()),
            },
            flag if flag.starts_with("--") => {
                return Parsed::Usage(format!("unknown option {flag}"));
            }
            _ => positional.push(arg),
        }
    }
    let [address, seconds] = positional.as_slice() else {
        return Parsed::Usage(format!(
            "{name} takes an address and a number of seconds: {name} <address> <seconds>"
        ));
    };
    let seconds = match seconds.parse::<u64>() {
        Ok(0) | Err(_) => {
            return Parsed::Usage(format!(
                "{name} takes whole seconds, at least 1 (got {seconds:?})"
            ));
        }
        Ok(seconds) => seconds,
    };
    Parsed::Run(Command {
        address: (*address).to_owned(),
        verb: verb(seconds),
        json,
        state,
        reflashed: false,
        identity,
    })
}

/// Reads the operands of `bench-key`: one directory, `--json`, `--help`.
fn parse_bench_key(args: &[String]) -> Parsed {
    let mut positional: Vec<&str> = Vec::new();
    let mut json = false;
    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => return Parsed::Help,
            "--json" => json = true,
            flag if flag.starts_with("--") => {
                return Parsed::Usage(format!("unknown option {flag}"));
            }
            _ => positional.push(arg),
        }
    }
    match positional.as_slice() {
        [directory] => Parsed::BenchKey {
            directory: PathBuf::from(directory),
            json,
        },
        _ => Parsed::Usage("bench-key needs one directory: bench-key <directory>".into()),
    }
}

/// Reads the operands of `esp <ls|info|flash|watch|recover> [options]`.
fn parse_esp(args: &[String]) -> Parsed {
    use crate::esp::{EspArgs, EspVerb};

    let verb = match args.first().map(String::as_str) {
        None | Some("-h" | "--help" | "help") => return Parsed::Help,
        Some("ls") => EspVerb::Ls,
        Some("info") => EspVerb::Info,
        Some("verify") => EspVerb::Verify,
        Some("flash") => EspVerb::Flash,
        Some("fleet-flash") => EspVerb::FleetFlash,
        Some("watch") => EspVerb::Watch,
        Some("capture") => EspVerb::Capture,
        Some("fleet-capture") => EspVerb::FleetCapture,
        Some("fleet-health") => EspVerb::FleetHealth,
        Some("soak-gate") => EspVerb::SoakGate,
        Some("bench-table") => EspVerb::BenchTable,
        Some("bindings-init") => EspVerb::BindingsInit,
        Some("proof-bundle") => EspVerb::ProofBundle,
        Some("proof-verify") => EspVerb::ProofVerify,
        Some("proof-diff") => EspVerb::ProofDiff,
        Some("proof-list") => EspVerb::ProofList,
        Some("proof-export-gaia") => EspVerb::ProofExportGaia,
        Some("proof-report") => EspVerb::ProofReport,
        Some("proof-archive") => EspVerb::ProofArchive,
        Some("proof-archive-verify") => EspVerb::ProofArchiveVerify,
        Some("proof-extract") => EspVerb::ProofExtract,
        Some("proof-summary-md") => EspVerb::ProofSummaryMd,
        Some("diagnostics") => EspVerb::Diagnostics,
        Some("ui-proxy") => EspVerb::UiProxy,
        Some("ui-probe") => EspVerb::UiProbe,
        Some("ui-discover") => EspVerb::UiDiscover,
        Some("ui-metrics") => EspVerb::UiMetrics,
        Some("ui-report") => EspVerb::UiReport,
        Some("ui-control") => EspVerb::UiControl,
        Some("ui-calib") => EspVerb::UiCalib,
        Some("ui-bench") => EspVerb::UiBench,
        Some("ui-snapshot") => EspVerb::UiSnapshot,
        Some("ui-smoke") => EspVerb::UiSmoke,
        Some("ui-watch") => EspVerb::UiWatch,
        Some("ui-record") => EspVerb::UiRecord,
        Some("ui-doctor") => EspVerb::UiDoctor,
        Some("ui-export-gates") => EspVerb::UiExportGates,
        Some("ui-bench-diff") => EspVerb::UiBenchDiff,
        Some("ui-soak") => EspVerb::UiSoak,
        Some("ui-alerts") => EspVerb::UiAlerts,
        Some("ui-calib-session") => EspVerb::UiCalibSession,
        Some("ui-power-rails") => EspVerb::UiPowerRails,
        Some("ui-stage-profiler") => EspVerb::UiStageProfiler,
        Some("ui-frame-pacer") => EspVerb::UiFramePacer,
        Some("ui-memory-headroom") => EspVerb::UiMemoryHeadroom,
        Some("ui-exposure") => EspVerb::UiExposure,
        Some("ui-max-latency-sla") => EspVerb::UiMaxLatencySla,
        Some("ui-core-balance") => EspVerb::UiCoreBalance,
        Some("ui-health-rollup") => EspVerb::UiHealthRollup,
        Some("ui-dma-contention") => EspVerb::UiDmaContention,
        Some("ui-work-scheduler") => EspVerb::UiWorkScheduler,
        Some("ui-fleet-beacons") => EspVerb::UiFleetBeacons,
        Some("ui-vision-compliance") => EspVerb::UiVisionCompliance,
        Some("ui-vision-budget") => EspVerb::UiVisionBudget,
        Some("ui-camera-integrity") => EspVerb::UiCameraIntegrity,
        Some("ui-relay-link") => EspVerb::UiRelayLink,
        Some("ui-display-health") => EspVerb::UiDisplayHealth,
        Some("ui-media-receipt") => EspVerb::UiMediaReceipt,
        Some("ui-node-executive") => EspVerb::UiNodeExecutive,
        Some("ui-fleet-executive") => EspVerb::UiFleetExecutive,
        Some("ui-ops-health") => EspVerb::UiOpsHealth,
        Some("ui-reliability") => EspVerb::UiReliability,
        Some("ui-peripherals-health") => EspVerb::UiPeripheralsHealth,
        Some("ui-full-node-health") => EspVerb::UiFullNodeHealth,
        Some("ui-full-fleet-health") => EspVerb::UiFullFleetHealth,
        Some("ui-vision-pacing") => EspVerb::UiVisionPacing,
        Some("ui-compute-efficiency") => EspVerb::UiComputeEfficiency,
        Some("release-verify") => EspVerb::ReleaseVerify,
        Some("release-preflight") => EspVerb::ReleasePreflight,
        Some("recover") => EspVerb::Recover,
        Some(other) => {
            return Parsed::Usage(format!(
                "unknown esp subcommand {other:?}; use ls, info, verify, flash, fleet-flash, watch, capture, fleet-capture, fleet-health, soak-gate, bench-table, bindings-init, proof-bundle, proof-verify, proof-diff, proof-list, proof-export-gaia, proof-report, proof-archive, proof-archive-verify, proof-extract, proof-summary-md, diagnostics, ui-proxy, ui-probe, ui-discover, ui-metrics, ui-report, ui-control, ui-calib, ui-bench, ui-snapshot, ui-smoke, ui-watch, ui-record, ui-doctor, ui-export-gates, ui-bench-diff, ui-soak, ui-alerts, ui-calib-session, ui-power-rails, ui-stage-profiler, ui-frame-pacer, ui-memory-headroom, ui-exposure, ui-max-latency-sla, ui-core-balance, ui-health-rollup, ui-dma-contention, ui-work-scheduler, ui-fleet-beacons, ui-vision-compliance, ui-vision-budget, ui-camera-integrity, ui-relay-link, ui-display-health, ui-media-receipt, ui-node-executive, ui-fleet-executive, ui-ops-health, ui-reliability, ui-peripherals-health, ui-full-node-health, ui-full-fleet-health, ui-vision-pacing, ui-compute-efficiency, release-verify, release-preflight or recover"
            ));
        }
    };

    let mut parsed = EspArgs {
        verb: verb.clone(),
        port: None,
        serials: Vec::new(),
        allow_usb: Vec::new(),
        bindings_file: None,
        bind: Vec::new(),
        require_sha256sums: false,
        manifest: None,
        image: None,
        bin: None,
        chip: None,
        offset: None,
        baud: None,
        before: None,
        after: None,
        lines: None,
        timeout_s: None,
        watch_secs: None,
        out_file: None,
        out_dir: None,
        gaia_out: None,
        capture_dir: None,
        bundle_dir: None,
        bundles_dir: None,
        archive: None,
        baseline: None,
        candidate: None,
        format: None,
        min_duration_secs: None,
        max_gap_ms: None,
        max_resets: None,
        min_fps: None,
        max_fps_drop_pct: None,
        max_p99_growth_pct: None,
        max_die_c: None,
        max_heap_drop_bytes: None,
        max_p99_ms: None,
        unix_socket: None,
        bind_addr: None,
        timeout_ms: None,
        ips: Vec::new(),
        cidrs: Vec::new(),
        no_host_scan: false,
        urls: Vec::new(),
        camera_id: None,
        pipeline_id: None,
        ae: None,
        exposure_us: None,
        gain: None,
        target_fps: None,
        dictionary: None,
        tag_size_mm: None,
        pipeline_enabled: None,
        calib_width: None,
        calib_height: None,
        calib_fx: None,
        calib_fy: None,
        calib_cx: None,
        calib_cy: None,
        calib_read: false,
        calib_from_dmca: None,
        calib_action: None,
        bench_samples: None,
        bench_interval_ms: None,
        bench_max_ms: None,
        watch_ticks: None,
        fail_on_fault: false,
        fail_on_max: false,
        record_frames: None,
        max_skew_pct: None,
        max_jitter_px: None,
        max_pose_flips: None,
        seal_file: None,
        expected_root: None,
        discover: false,
        markdown: false,
        transport: None,
        max_latency_regression_pct: None,
        soak_duration_s: None,
        max_det_ms: None,
        max_temp_c: None,
        max_mem_drop_kb: None,
        max_faults: None,
        loop_max_budget_us: None,
        fail_on_pattern: Vec::new(),
        include_report: false,
        include_gaia: false,
        reattach: false,
        dry_run: false,
        json: false,
    };

    let mut rest = args[1..].iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "-h" | "--help" => return Parsed::Help,
            "--json" => parsed.json = true,
            "--dry-run" => {
                if !matches!(
                    verb,
                    EspVerb::Flash | EspVerb::FleetFlash | EspVerb::Recover
                ) {
                    return Parsed::Usage(
                        "--dry-run is only for esp flash, fleet-flash and recover".into(),
                    );
                }
                parsed.dry_run = true;
            }
            "--allow-usb" => {
                if matches!(
                    verb,
                    EspVerb::SoakGate
                        | EspVerb::BenchTable
                        | EspVerb::ProofBundle
                        | EspVerb::ProofVerify
                        | EspVerb::ProofDiff
                        | EspVerb::ProofList
                        | EspVerb::ProofExportGaia
                        | EspVerb::ProofReport
                        | EspVerb::ProofArchive
                        | EspVerb::ProofArchiveVerify
                        | EspVerb::ProofExtract
                        | EspVerb::ProofSummaryMd
                        | EspVerb::Diagnostics
                        | EspVerb::ReleaseVerify
                        | EspVerb::ReleasePreflight
                ) {
                    return Parsed::Usage(
                        "--allow-usb is not used with esp soak-gate, bench-table, diagnostics, release-* or proof-*"
                            .into(),
                    );
                }
                match rest.next() {
                    Some(spec) => parsed.allow_usb.push(spec.clone()),
                    None => return Parsed::Usage("--allow-usb needs <vid:pid:serial>".into()),
                }
            }
            "--bindings" => {
                if !matches!(
                    verb,
                    EspVerb::Verify
                        | EspVerb::FleetFlash
                        | EspVerb::FleetCapture
                        | EspVerb::FleetHealth
                ) {
                    return Parsed::Usage(
                        "--bindings is only for esp verify, fleet-flash, fleet-capture and fleet-health"
                            .into(),
                    );
                }
                match rest.next() {
                    Some(path) => parsed.bindings_file = Some(PathBuf::from(path)),
                    None => return Parsed::Usage("--bindings needs a JSON file path".into()),
                }
            }
            "--bind" => {
                if verb == EspVerb::UiProxy {
                    match rest.next() {
                        Some(v) if !v.trim().is_empty() => parsed.bind_addr = Some(v.clone()),
                        _ => {
                            return Parsed::Usage("--bind needs 127.0.0.1:<port> or <port>".into());
                        }
                    }
                } else if matches!(
                    verb,
                    EspVerb::Verify | EspVerb::FleetFlash | EspVerb::FleetHealth
                ) {
                    match rest.next() {
                        Some(spec) => parsed.bind.push(spec.clone()),
                        None => return Parsed::Usage("--bind needs <serial>=<image>".into()),
                    }
                } else {
                    return Parsed::Usage(
                        "--bind is only for esp verify, fleet-flash, fleet-health and ui-proxy"
                            .into(),
                    );
                }
            }
            "--require-sha256sums" => {
                if !matches!(
                    verb,
                    EspVerb::Verify | EspVerb::Flash | EspVerb::FleetFlash | EspVerb::Recover
                ) {
                    return Parsed::Usage(
                        "--require-sha256sums is only for esp verify, flash, fleet-flash and recover"
                            .into(),
                    );
                }
                parsed.require_sha256sums = true;
            }
            "--port" => {
                if matches!(
                    verb,
                    EspVerb::Ls
                        | EspVerb::Verify
                        | EspVerb::FleetFlash
                        | EspVerb::FleetCapture
                        | EspVerb::FleetHealth
                        | EspVerb::SoakGate
                        | EspVerb::BenchTable
                        | EspVerb::BindingsInit
                        | EspVerb::ProofBundle
                        | EspVerb::ProofVerify
                        | EspVerb::ProofDiff
                        | EspVerb::ProofList
                        | EspVerb::ProofExportGaia
                        | EspVerb::ProofReport
                        | EspVerb::ProofArchive
                        | EspVerb::ProofArchiveVerify
                        | EspVerb::ProofExtract
                        | EspVerb::ProofSummaryMd
                        | EspVerb::Diagnostics
                        | EspVerb::ReleaseVerify
                        | EspVerb::ReleasePreflight
                ) {
                    return Parsed::Usage(
                        "--port is not used with ls, verify, soak-gate, bench-table, bindings-init, diagnostics, release-*, proof-*, or fleet-* subcommands"
                            .into(),
                    );
                }
                match rest.next() {
                    Some(p) => parsed.port = Some(PathBuf::from(p)),
                    None => return Parsed::Usage("--port needs a device path".into()),
                }
            }
            "--serial" => {
                if matches!(
                    verb,
                    EspVerb::Ls
                        | EspVerb::Verify
                        | EspVerb::FleetFlash
                        | EspVerb::FleetHealth
                        | EspVerb::SoakGate
                        | EspVerb::BenchTable
                        | EspVerb::BindingsInit
                        | EspVerb::ProofBundle
                        | EspVerb::ProofVerify
                        | EspVerb::ProofDiff
                        | EspVerb::ProofList
                        | EspVerb::ProofExportGaia
                        | EspVerb::ProofReport
                        | EspVerb::ProofArchive
                        | EspVerb::ProofArchiveVerify
                        | EspVerb::ProofExtract
                        | EspVerb::ProofSummaryMd
                        | EspVerb::Diagnostics
                        | EspVerb::ReleaseVerify
                        | EspVerb::ReleasePreflight
                ) {
                    return Parsed::Usage(
                        "--serial is not used with esp ls, verify, fleet-flash, fleet-health, soak-gate, bench-table, bindings-init, diagnostics, release-* or proof-*"
                            .into(),
                    );
                }
                match rest.next() {
                    Some(s) => parsed.serials.push(s.clone()),
                    None => return Parsed::Usage("--serial needs a USB serial or MAC".into()),
                }
            }
            "--manifest" => {
                if !matches!(
                    verb,
                    EspVerb::Verify
                        | EspVerb::Flash
                        | EspVerb::FleetFlash
                        | EspVerb::BindingsInit
                        | EspVerb::ProofBundle
                        | EspVerb::Recover
                ) {
                    return Parsed::Usage(
                        "--manifest is only for esp verify, flash, fleet-flash, bindings-init, proof-bundle and recover"
                            .into(),
                    );
                }
                match rest.next() {
                    Some(p) => parsed.manifest = Some(PathBuf::from(p)),
                    None => {
                        return Parsed::Usage("--manifest needs a flash-manifest.json path".into());
                    }
                }
            }
            "--image" => {
                if !matches!(verb, EspVerb::Flash | EspVerb::Recover) {
                    return Parsed::Usage("--image is only for esp flash and esp recover".into());
                }
                match rest.next() {
                    Some(name) => parsed.image = Some(name.clone()),
                    None => return Parsed::Usage("--image needs an image name".into()),
                }
            }
            "--bin" => {
                if !matches!(verb, EspVerb::Flash | EspVerb::Recover) {
                    return Parsed::Usage("--bin is only for esp flash and esp recover".into());
                }
                match rest.next() {
                    Some(p) => parsed.bin = Some(PathBuf::from(p)),
                    None => return Parsed::Usage("--bin needs a binary file path".into()),
                }
            }
            "--chip" => {
                if !matches!(verb, EspVerb::Info | EspVerb::Flash | EspVerb::Recover) {
                    return Parsed::Usage("--chip is only for esp info, flash and recover".into());
                }
                match rest.next() {
                    Some(c) => parsed.chip = Some(c.clone()),
                    None => return Parsed::Usage("--chip needs a chip name".into()),
                }
            }
            "--offset" => {
                if !matches!(verb, EspVerb::Flash | EspVerb::Recover) {
                    return Parsed::Usage("--offset is only for esp flash and esp recover".into());
                }
                match rest.next() {
                    Some(o) => parsed.offset = Some(o.clone()),
                    None => return Parsed::Usage("--offset needs a hex address like 0x0".into()),
                }
            }
            "--baud" => {
                if matches!(
                    verb,
                    EspVerb::Ls
                        | EspVerb::SoakGate
                        | EspVerb::BenchTable
                        | EspVerb::BindingsInit
                        | EspVerb::ProofBundle
                        | EspVerb::ProofVerify
                        | EspVerb::ProofDiff
                        | EspVerb::ProofList
                        | EspVerb::ProofExportGaia
                        | EspVerb::ProofReport
                        | EspVerb::ProofArchive
                        | EspVerb::ProofArchiveVerify
                        | EspVerb::ProofExtract
                        | EspVerb::ProofSummaryMd
                        | EspVerb::Diagnostics
                ) {
                    return Parsed::Usage(
                        "--baud is not used with esp ls, soak-gate, bench-table, bindings-init, diagnostics or proof-*"
                            .into(),
                    );
                }
                match rest.next().and_then(|v| v.parse::<u32>().ok()) {
                    Some(b) if b > 0 => parsed.baud = Some(b),
                    _ => return Parsed::Usage("--baud needs a positive integer".into()),
                }
            }
            "--before" => {
                if !matches!(
                    verb,
                    EspVerb::Info
                        | EspVerb::Verify
                        | EspVerb::Flash
                        | EspVerb::FleetFlash
                        | EspVerb::Recover
                        | EspVerb::UiBenchDiff
                ) {
                    return Parsed::Usage(
                        "--before is only for esp info, verify, flash, fleet-flash, recover and ui-bench-diff"
                            .into(),
                    );
                }
                match rest.next() {
                    Some(v) if !v.trim().is_empty() => parsed.before = Some(v.clone()),
                    _ => {
                        return Parsed::Usage(if verb == EspVerb::UiBenchDiff {
                            "--before needs a JSON file or ui-export-gates directory path".into()
                        } else {
                            "--before needs a reset mode".into()
                        });
                    }
                }
            }
            "--after" => {
                if !matches!(
                    verb,
                    EspVerb::Info
                        | EspVerb::Verify
                        | EspVerb::Flash
                        | EspVerb::FleetFlash
                        | EspVerb::Recover
                        | EspVerb::UiBenchDiff
                ) {
                    return Parsed::Usage(
                        "--after is only for esp info, verify, flash, fleet-flash, recover and ui-bench-diff"
                            .into(),
                    );
                }
                match rest.next() {
                    Some(v) if !v.trim().is_empty() => parsed.after = Some(v.clone()),
                    _ => {
                        return Parsed::Usage(if verb == EspVerb::UiBenchDiff {
                            "--after needs a JSON file or ui-export-gates directory path".into()
                        } else {
                            "--after needs a reset mode".into()
                        });
                    }
                }
            }
            "--lines" => {
                if !matches!(
                    verb,
                    EspVerb::Watch | EspVerb::Capture | EspVerb::FleetCapture
                ) {
                    return Parsed::Usage(
                        "--lines is only for esp watch, capture and fleet-capture".into(),
                    );
                }
                match rest.next().and_then(|v| v.parse::<usize>().ok()) {
                    Some(n) => parsed.lines = Some(n),
                    None => return Parsed::Usage("--lines needs a non-negative integer".into()),
                }
            }
            "--timeout" => {
                if !matches!(
                    verb,
                    EspVerb::Watch | EspVerb::Capture | EspVerb::FleetCapture
                ) {
                    return Parsed::Usage(
                        "--timeout is only for esp watch, capture and fleet-capture".into(),
                    );
                }
                match rest.next().and_then(|v| v.parse::<u64>().ok()) {
                    Some(n) if n > 0 => parsed.timeout_s = Some(n),
                    _ => {
                        return Parsed::Usage(
                            "--timeout needs a positive integer (seconds)".into(),
                        );
                    }
                }
            }
            "--out" => {
                if !matches!(
                    verb,
                    EspVerb::Capture
                        | EspVerb::BenchTable
                        | EspVerb::BindingsInit
                        | EspVerb::ProofDiff
                        | EspVerb::ProofExportGaia
                        | EspVerb::ProofReport
                        | EspVerb::ProofArchive
                        | EspVerb::ProofSummaryMd
                        | EspVerb::UiReport
                        | EspVerb::UiBench
                ) {
                    return Parsed::Usage(
                        "--out is only for esp capture, bench-table, bindings-init, proof-diff, proof-export-gaia, proof-report, proof-archive, proof-summary-md, ui-report and ui-bench"
                            .into(),
                    );
                }
                match rest.next() {
                    Some(p) => parsed.out_file = Some(PathBuf::from(p)),
                    None => return Parsed::Usage("--out needs an output file path".into()),
                }
            }
            "--gaia-out" => {
                if verb != EspVerb::ProofBundle {
                    return Parsed::Usage("--gaia-out is only for esp proof-bundle".into());
                }
                match rest.next() {
                    Some(p) => parsed.gaia_out = Some(PathBuf::from(p)),
                    None => {
                        return Parsed::Usage("--gaia-out needs an output JSON file path".into());
                    }
                }
            }
            "--dir" => {
                if verb != EspVerb::ProofList {
                    return Parsed::Usage("--dir is only for esp proof-list".into());
                }
                match rest.next() {
                    Some(p) => parsed.bundles_dir = Some(PathBuf::from(p)),
                    None => {
                        return Parsed::Usage("--dir needs a proof-bundles directory path".into());
                    }
                }
            }
            "--out-dir" => {
                if !matches!(
                    verb,
                    EspVerb::FleetCapture
                        | EspVerb::ProofBundle
                        | EspVerb::ProofExtract
                        | EspVerb::UiSnapshot
                        | EspVerb::UiRecord
                        | EspVerb::UiExportGates
                ) {
                    return Parsed::Usage(
                        "--out-dir is only for esp fleet-capture, proof-bundle, proof-extract, ui-snapshot, ui-record and ui-export-gates"
                            .into(),
                    );
                }
                match rest.next() {
                    Some(p) => parsed.out_dir = Some(PathBuf::from(p)),
                    None => return Parsed::Usage("--out-dir needs a directory path".into()),
                }
            }
            "--archive" => {
                if !matches!(
                    verb,
                    EspVerb::ProofArchiveVerify | EspVerb::ProofExtract | EspVerb::ProofSummaryMd
                ) {
                    return Parsed::Usage(
                        "--archive is only for esp proof-archive-verify, proof-extract and proof-summary-md"
                            .into(),
                    );
                }
                match rest.next() {
                    Some(p) => parsed.archive = Some(PathBuf::from(p)),
                    None => {
                        return Parsed::Usage("--archive needs a .tar archive file path".into());
                    }
                }
            }
            "--reattach" => {
                if !matches!(verb, EspVerb::Capture | EspVerb::FleetCapture) {
                    return Parsed::Usage(
                        "--reattach is only for esp capture and esp fleet-capture".into(),
                    );
                }
                parsed.reattach = true;
            }
            "--watch-secs" => {
                if verb != EspVerb::FleetFlash {
                    return Parsed::Usage("--watch-secs is only for esp fleet-flash".into());
                }
                match rest.next().and_then(|v| v.parse::<u64>().ok()) {
                    Some(n) if n > 0 => parsed.watch_secs = Some(n),
                    _ => {
                        return Parsed::Usage(
                            "--watch-secs needs a positive integer (seconds)".into(),
                        );
                    }
                }
            }
            "--capture-dir" => {
                if !matches!(
                    verb,
                    EspVerb::SoakGate
                        | EspVerb::BenchTable
                        | EspVerb::ProofBundle
                        | EspVerb::Diagnostics
                ) {
                    return Parsed::Usage(
                        "--capture-dir is only for esp soak-gate, bench-table, proof-bundle and diagnostics"
                            .into(),
                    );
                }
                match rest.next() {
                    Some(p) => parsed.capture_dir = Some(PathBuf::from(p)),
                    None => return Parsed::Usage("--capture-dir needs a directory path".into()),
                }
            }
            "--format" => {
                if !matches!(verb, EspVerb::BenchTable | EspVerb::ProofDiff) {
                    return Parsed::Usage(
                        "--format is only for esp bench-table and esp proof-diff".into(),
                    );
                }
                match rest.next() {
                    Some(f) => parsed.format = Some(f.clone()),
                    None => return Parsed::Usage("--format needs a format name".into()),
                }
            }
            "--bundle-dir" => {
                if !matches!(
                    verb,
                    EspVerb::ProofVerify
                        | EspVerb::ProofExportGaia
                        | EspVerb::ProofReport
                        | EspVerb::ProofArchive
                        | EspVerb::ReleaseVerify
                        | EspVerb::ReleasePreflight
                ) {
                    return Parsed::Usage(
                        "--bundle-dir is only for esp proof-verify, proof-export-gaia, proof-report, proof-archive, release-verify and release-preflight"
                            .into(),
                    );
                }
                match rest.next() {
                    Some(p) => parsed.bundle_dir = Some(PathBuf::from(p)),
                    None => return Parsed::Usage("--bundle-dir needs a directory path".into()),
                }
            }
            "--seal" => {
                if !matches!(verb, EspVerb::ReleaseVerify | EspVerb::ReleasePreflight) {
                    return Parsed::Usage(
                        "--seal is only for esp release-verify and esp release-preflight".into(),
                    );
                }
                match rest.next() {
                    Some(p) if !p.trim().is_empty() => parsed.seal_file = Some(PathBuf::from(p)),
                    _ => {
                        return Parsed::Usage(
                            "--seal needs a release-merkle-seal.json path".into(),
                        );
                    }
                }
            }
            "--expected-root" => {
                if !matches!(verb, EspVerb::ReleaseVerify | EspVerb::ReleasePreflight) {
                    return Parsed::Usage(
                        "--expected-root is only for esp release-verify and esp release-preflight"
                            .into(),
                    );
                }
                match rest.next() {
                    Some(root) if !root.trim().is_empty() => {
                        parsed.expected_root = Some(root.clone());
                    }
                    _ => {
                        return Parsed::Usage(
                            "--expected-root needs a 64-char hex SHA-256 Merkle root".into(),
                        );
                    }
                }
            }
            "--include-report" => {
                if verb != EspVerb::ProofArchive {
                    return Parsed::Usage("--include-report is only for esp proof-archive".into());
                }
                parsed.include_report = true;
            }
            "--include-gaia" => {
                if verb != EspVerb::ProofArchive {
                    return Parsed::Usage("--include-gaia is only for esp proof-archive".into());
                }
                parsed.include_gaia = true;
            }
            "--baseline" => {
                if verb != EspVerb::ProofDiff {
                    return Parsed::Usage("--baseline is only for esp proof-diff".into());
                }
                match rest.next() {
                    Some(p) => parsed.baseline = Some(PathBuf::from(p)),
                    None => {
                        return Parsed::Usage(
                            "--baseline needs a proof bundle directory path".into(),
                        );
                    }
                }
            }
            "--candidate" => {
                if verb != EspVerb::ProofDiff {
                    return Parsed::Usage("--candidate is only for esp proof-diff".into());
                }
                match rest.next() {
                    Some(p) => parsed.candidate = Some(PathBuf::from(p)),
                    None => {
                        return Parsed::Usage(
                            "--candidate needs a proof bundle directory path".into(),
                        );
                    }
                }
            }
            "--max-fps-drop-pct" => {
                if !matches!(verb, EspVerb::ProofDiff | EspVerb::UiBenchDiff) {
                    return Parsed::Usage(
                        "--max-fps-drop-pct is only for esp proof-diff and esp ui-bench-diff"
                            .into(),
                    );
                }
                match rest.next() {
                    Some(v) if v.parse::<f64>().is_ok_and(|f| f.is_finite() && f >= 0.0) => {
                        parsed.max_fps_drop_pct = Some(v.clone());
                    }
                    _ => {
                        return Parsed::Usage(
                            "--max-fps-drop-pct needs a non-negative number".into(),
                        );
                    }
                }
            }
            "--max-latency-regression-pct" => {
                if verb != EspVerb::UiBenchDiff {
                    return Parsed::Usage(
                        "--max-latency-regression-pct is only for esp ui-bench-diff".into(),
                    );
                }
                match rest.next() {
                    Some(v) if v.parse::<f64>().is_ok_and(|f| f.is_finite() && f >= 0.0) => {
                        parsed.max_latency_regression_pct = Some(v.clone());
                    }
                    _ => {
                        return Parsed::Usage(
                            "--max-latency-regression-pct needs a non-negative number".into(),
                        );
                    }
                }
            }
            "--max-p99-growth-pct" => {
                if verb != EspVerb::ProofDiff {
                    return Parsed::Usage("--max-p99-growth-pct is only for esp proof-diff".into());
                }
                match rest.next() {
                    Some(v) if v.parse::<f64>().is_ok_and(|f| f.is_finite() && f >= 0.0) => {
                        parsed.max_p99_growth_pct = Some(v.clone());
                    }
                    _ => {
                        return Parsed::Usage(
                            "--max-p99-growth-pct needs a non-negative number".into(),
                        );
                    }
                }
            }
            "--max-die-c" => {
                if verb != EspVerb::Diagnostics {
                    return Parsed::Usage("--max-die-c is only for esp diagnostics".into());
                }
                match rest.next() {
                    Some(v) if v.parse::<f64>().is_ok_and(|f| f.is_finite() && f > 0.0) => {
                        parsed.max_die_c = Some(v.clone());
                    }
                    _ => {
                        return Parsed::Usage("--max-die-c needs a positive number (°C)".into());
                    }
                }
            }
            "--max-heap-drop-bytes" => {
                if verb != EspVerb::Diagnostics {
                    return Parsed::Usage(
                        "--max-heap-drop-bytes is only for esp diagnostics".into(),
                    );
                }
                match rest.next().and_then(|v| v.parse::<u64>().ok()) {
                    Some(n) => parsed.max_heap_drop_bytes = Some(n),
                    None => {
                        return Parsed::Usage(
                            "--max-heap-drop-bytes needs a non-negative integer".into(),
                        );
                    }
                }
            }
            "--max-p99-ms" => {
                if verb != EspVerb::Diagnostics {
                    return Parsed::Usage("--max-p99-ms is only for esp diagnostics".into());
                }
                match rest.next() {
                    Some(v) if v.parse::<f64>().is_ok_and(|f| f.is_finite() && f > 0.0) => {
                        parsed.max_p99_ms = Some(v.clone());
                    }
                    _ => {
                        return Parsed::Usage("--max-p99-ms needs a positive number (ms)".into());
                    }
                }
            }
            "--min-duration-secs" => {
                if !matches!(verb, EspVerb::SoakGate | EspVerb::ProofBundle) {
                    return Parsed::Usage(
                        "--min-duration-secs is only for esp soak-gate and esp proof-bundle".into(),
                    );
                }
                match rest.next().and_then(|v| v.parse::<u64>().ok()) {
                    Some(n) => parsed.min_duration_secs = Some(n),
                    None => {
                        return Parsed::Usage(
                            "--min-duration-secs needs a non-negative integer (seconds)".into(),
                        );
                    }
                }
            }
            "--max-gap-ms" => {
                if !matches!(verb, EspVerb::SoakGate | EspVerb::ProofBundle) {
                    return Parsed::Usage(
                        "--max-gap-ms is only for esp soak-gate and esp proof-bundle".into(),
                    );
                }
                match rest.next().and_then(|v| v.parse::<u64>().ok()) {
                    Some(n) if n > 0 => parsed.max_gap_ms = Some(n),
                    _ => {
                        return Parsed::Usage(
                            "--max-gap-ms needs a positive integer (milliseconds)".into(),
                        );
                    }
                }
            }
            "--max-resets" => {
                if verb != EspVerb::ProofBundle {
                    return Parsed::Usage("--max-resets is only for esp proof-bundle".into());
                }
                match rest.next().and_then(|v| v.parse::<u32>().ok()) {
                    Some(n) => parsed.max_resets = Some(n),
                    None => {
                        return Parsed::Usage("--max-resets needs a non-negative integer".into());
                    }
                }
            }
            "--min-fps" => {
                if verb != EspVerb::ProofBundle {
                    return Parsed::Usage("--min-fps is only for esp proof-bundle".into());
                }
                match rest.next() {
                    Some(v) if v.parse::<f64>().is_ok_and(|f| f.is_finite() && f >= 0.0) => {
                        parsed.min_fps = Some(v.clone());
                    }
                    _ => {
                        return Parsed::Usage("--min-fps needs a non-negative number".into());
                    }
                }
            }
            "--unix" => {
                if !matches!(verb, EspVerb::UiProxy | EspVerb::UiProbe) {
                    return Parsed::Usage(
                        "--unix is only for esp ui-proxy and esp ui-probe".into(),
                    );
                }
                match rest.next() {
                    Some(v) if !v.trim().is_empty() => parsed.unix_socket = Some(v.clone()),
                    _ => return Parsed::Usage("--unix needs a socket path".into()),
                }
            }
            "--timeout-ms" => {
                if !matches!(
                    verb,
                    EspVerb::UiProbe
                        | EspVerb::UiDiscover
                        | EspVerb::UiMetrics
                        | EspVerb::UiReport
                        | EspVerb::UiControl
                        | EspVerb::UiCalib
                        | EspVerb::UiBench
                        | EspVerb::UiSnapshot
                        | EspVerb::UiSmoke
                        | EspVerb::UiWatch
                        | EspVerb::UiRecord
                        | EspVerb::UiDoctor
                        | EspVerb::UiExportGates
                        | EspVerb::UiSoak
                        | EspVerb::UiAlerts
                        | EspVerb::UiCalibSession
                        | EspVerb::UiPowerRails
                        | EspVerb::UiStageProfiler
                        | EspVerb::UiFramePacer
                        | EspVerb::UiMemoryHeadroom
                        | EspVerb::UiExposure
                        | EspVerb::UiMaxLatencySla
                        | EspVerb::UiCoreBalance
                        | EspVerb::UiHealthRollup
                        | EspVerb::UiDmaContention
                        | EspVerb::UiWorkScheduler
                        | EspVerb::UiFleetBeacons
                        | EspVerb::UiVisionCompliance
                        | EspVerb::UiVisionBudget
                        | EspVerb::UiCameraIntegrity
                        | EspVerb::UiRelayLink
                        | EspVerb::UiDisplayHealth
                        | EspVerb::UiMediaReceipt
                        | EspVerb::UiNodeExecutive
                        | EspVerb::UiFleetExecutive
                        | EspVerb::UiOpsHealth
                        | EspVerb::UiReliability
                        | EspVerb::UiPeripheralsHealth
                        | EspVerb::UiFullNodeHealth
                        | EspVerb::UiFullFleetHealth
                        | EspVerb::UiVisionPacing
                        | EspVerb::UiComputeEfficiency
                ) {
                    return Parsed::Usage(
                        "--timeout-ms is only for esp ui-probe, ui-discover, ui-metrics, ui-report, ui-control, ui-calib, ui-bench, ui-snapshot, ui-smoke, ui-watch, ui-record, ui-doctor, ui-export-gates, ui-soak, ui-alerts, ui-calib-session, ui-power-rails, ui-stage-profiler, ui-frame-pacer, ui-memory-headroom, ui-exposure, ui-max-latency-sla, ui-core-balance, ui-health-rollup, ui-dma-contention, ui-work-scheduler, ui-fleet-beacons, ui-vision-compliance, ui-vision-budget, ui-camera-integrity, ui-relay-link, ui-display-health, ui-media-receipt, ui-node-executive, ui-fleet-executive, ui-ops-health, ui-reliability, ui-peripherals-health, ui-full-node-health, ui-full-fleet-health, ui-vision-pacing and ui-compute-efficiency"
                            .into(),
                    );
                }
                match rest.next().and_then(|v| v.parse::<u64>().ok()) {
                    Some(ms) if ms > 0 => parsed.timeout_ms = Some(ms),
                    _ => return Parsed::Usage("--timeout-ms needs a positive integer (ms)".into()),
                }
            }
            "--budget-us" | "--loop-max-budget-us" => {
                if verb != EspVerb::UiMaxLatencySla {
                    return Parsed::Usage(
                        "--budget-us / --loop-max-budget-us is only for esp ui-max-latency-sla"
                            .into(),
                    );
                }
                match rest.next().and_then(|v| v.parse::<u64>().ok()) {
                    Some(us) if us > 0 => parsed.loop_max_budget_us = Some(us),
                    _ => {
                        return Parsed::Usage(
                            "--budget-us needs a positive integer (microseconds)".into(),
                        );
                    }
                }
            }
            "--url" => {
                if !matches!(
                    verb,
                    EspVerb::UiMetrics
                        | EspVerb::UiReport
                        | EspVerb::UiControl
                        | EspVerb::UiCalib
                        | EspVerb::UiBench
                        | EspVerb::UiSnapshot
                        | EspVerb::UiSmoke
                        | EspVerb::UiWatch
                        | EspVerb::UiRecord
                        | EspVerb::UiDoctor
                        | EspVerb::UiExportGates
                        | EspVerb::UiSoak
                        | EspVerb::UiAlerts
                        | EspVerb::UiCalibSession
                        | EspVerb::UiPowerRails
                        | EspVerb::UiStageProfiler
                        | EspVerb::UiFramePacer
                        | EspVerb::UiMemoryHeadroom
                        | EspVerb::UiExposure
                        | EspVerb::UiMaxLatencySla
                        | EspVerb::UiCoreBalance
                        | EspVerb::UiHealthRollup
                        | EspVerb::UiDmaContention
                        | EspVerb::UiWorkScheduler
                        | EspVerb::UiFleetBeacons
                        | EspVerb::UiVisionCompliance
                        | EspVerb::UiVisionBudget
                        | EspVerb::UiCameraIntegrity
                        | EspVerb::UiRelayLink
                        | EspVerb::UiDisplayHealth
                        | EspVerb::UiMediaReceipt
                        | EspVerb::UiNodeExecutive
                        | EspVerb::UiFleetExecutive
                        | EspVerb::UiOpsHealth
                        | EspVerb::UiReliability
                        | EspVerb::UiPeripheralsHealth
                        | EspVerb::UiFullNodeHealth
                        | EspVerb::UiFullFleetHealth
                        | EspVerb::UiVisionPacing
                        | EspVerb::UiComputeEfficiency
                ) {
                    return Parsed::Usage(
                        "--url is only for esp ui-metrics, esp ui-report, esp ui-control, esp ui-calib, esp ui-bench, esp ui-snapshot, esp ui-smoke, esp ui-watch, esp ui-record, esp ui-doctor, esp ui-export-gates, esp ui-soak, esp ui-alerts, esp ui-calib-session, esp ui-power-rails, esp ui-stage-profiler, esp ui-frame-pacer, esp ui-memory-headroom, esp ui-exposure, esp ui-max-latency-sla, esp ui-core-balance, esp ui-health-rollup, esp ui-dma-contention, esp ui-work-scheduler, esp ui-fleet-beacons, esp ui-vision-compliance, esp ui-vision-budget, esp ui-camera-integrity, esp ui-relay-link, esp ui-display-health, esp ui-media-receipt, esp ui-node-executive, esp ui-fleet-executive, esp ui-ops-health, esp ui-reliability, esp ui-peripherals-health, esp ui-full-node-health, esp ui-full-fleet-health, esp ui-vision-pacing and esp ui-compute-efficiency"
                            .into(),
                    );
                }
                match rest.next() {
                    Some(v) if !v.trim().is_empty() => parsed.urls.push(v.clone()),
                    _ => return Parsed::Usage("--url needs http://<local-ip>[:port]/".into()),
                }
            }
            "--discover" => {
                if !matches!(
                    verb,
                    EspVerb::UiDoctor
                        | EspVerb::UiExportGates
                        | EspVerb::UiSoak
                        | EspVerb::UiAlerts
                        | EspVerb::UiPowerRails
                        | EspVerb::UiStageProfiler
                        | EspVerb::UiFramePacer
                        | EspVerb::UiMemoryHeadroom
                        | EspVerb::UiExposure
                        | EspVerb::UiMaxLatencySla
                        | EspVerb::UiCoreBalance
                        | EspVerb::UiHealthRollup
                        | EspVerb::UiDmaContention
                        | EspVerb::UiWorkScheduler
                        | EspVerb::UiFleetBeacons
                        | EspVerb::UiVisionCompliance
                        | EspVerb::UiVisionBudget
                        | EspVerb::UiCameraIntegrity
                        | EspVerb::UiRelayLink
                        | EspVerb::UiDisplayHealth
                        | EspVerb::UiMediaReceipt
                        | EspVerb::UiNodeExecutive
                        | EspVerb::UiFleetExecutive
                        | EspVerb::UiOpsHealth
                        | EspVerb::UiReliability
                        | EspVerb::UiPeripheralsHealth
                        | EspVerb::UiFullNodeHealth
                        | EspVerb::UiFullFleetHealth
                        | EspVerb::UiVisionPacing
                        | EspVerb::UiComputeEfficiency
                ) {
                    return Parsed::Usage(
                        "--discover is only for esp ui-doctor, esp ui-export-gates, esp ui-soak, esp ui-alerts, esp ui-power-rails, esp ui-stage-profiler, esp ui-frame-pacer, esp ui-memory-headroom, esp ui-exposure, esp ui-max-latency-sla, esp ui-core-balance, esp ui-health-rollup, esp ui-dma-contention, esp ui-work-scheduler, esp ui-fleet-beacons, esp ui-vision-compliance, esp ui-vision-budget, esp ui-camera-integrity, esp ui-relay-link, esp ui-display-health, esp ui-media-receipt, esp ui-node-executive, esp ui-fleet-executive, esp ui-ops-health, esp ui-reliability, esp ui-peripherals-health, esp ui-full-node-health, esp ui-full-fleet-health, esp ui-vision-pacing and esp ui-compute-efficiency"
                            .into(),
                    );
                }
                parsed.discover = true;
            }
            "--transport" => {
                if verb != EspVerb::UiExportGates {
                    return Parsed::Usage("--transport is only for esp ui-export-gates".into());
                }
                match rest.next() {
                    Some(v) if !v.trim().is_empty() => parsed.transport = Some(v.clone()),
                    _ => {
                        return Parsed::Usage(
                            "--transport needs ethernet, usb_ncm, wifi or usb_uart".into(),
                        );
                    }
                }
            }
            "--markdown" => {
                if !matches!(
                    verb,
                    EspVerb::UiDoctor
                        | EspVerb::UiBenchDiff
                        | EspVerb::UiSoak
                        | EspVerb::UiAlerts
                        | EspVerb::UiCalibSession
                        | EspVerb::UiPowerRails
                        | EspVerb::UiStageProfiler
                        | EspVerb::UiFramePacer
                        | EspVerb::UiMemoryHeadroom
                        | EspVerb::UiExposure
                        | EspVerb::UiMaxLatencySla
                        | EspVerb::UiCoreBalance
                        | EspVerb::UiHealthRollup
                        | EspVerb::UiDmaContention
                        | EspVerb::UiWorkScheduler
                        | EspVerb::UiFleetBeacons
                        | EspVerb::UiVisionCompliance
                        | EspVerb::UiVisionBudget
                        | EspVerb::UiCameraIntegrity
                        | EspVerb::UiRelayLink
                        | EspVerb::UiDisplayHealth
                        | EspVerb::UiMediaReceipt
                        | EspVerb::UiNodeExecutive
                        | EspVerb::UiFleetExecutive
                        | EspVerb::UiOpsHealth
                        | EspVerb::UiReliability
                        | EspVerb::UiPeripheralsHealth
                        | EspVerb::UiFullNodeHealth
                        | EspVerb::UiFullFleetHealth
                        | EspVerb::UiVisionPacing
                        | EspVerb::UiComputeEfficiency
                ) {
                    return Parsed::Usage(
                        "--markdown is only for esp ui-doctor, esp ui-bench-diff, esp ui-soak, esp ui-alerts, esp ui-calib-session, esp ui-power-rails, esp ui-stage-profiler, esp ui-frame-pacer, esp ui-memory-headroom, esp ui-exposure, esp ui-max-latency-sla, esp ui-core-balance, esp ui-health-rollup, esp ui-dma-contention, esp ui-work-scheduler, esp ui-fleet-beacons, esp ui-vision-compliance, esp ui-vision-budget, esp ui-camera-integrity, esp ui-relay-link, esp ui-display-health, esp ui-media-receipt, esp ui-node-executive, esp ui-fleet-executive, esp ui-ops-health, esp ui-reliability, esp ui-peripherals-health, esp ui-full-node-health, esp ui-full-fleet-health, esp ui-vision-pacing and esp ui-compute-efficiency"
                            .into(),
                    );
                }
                parsed.markdown = true;
            }
            "--action" => {
                if verb != EspVerb::UiCalibSession {
                    return Parsed::Usage("--action is only for esp ui-calib-session".into());
                }
                match rest.next() {
                    Some(v) if !v.trim().is_empty() => parsed.calib_action = Some(v.clone()),
                    _ => return Parsed::Usage("--action needs status, start or reset".into()),
                }
            }
            "--duration-s" => {
                if verb != EspVerb::UiSoak {
                    return Parsed::Usage("--duration-s is only for esp ui-soak".into());
                }
                match rest.next() {
                    Some(v) if v.parse::<f64>().is_ok_and(|f| f.is_finite() && f > 0.0) => {
                        parsed.soak_duration_s = Some(v.clone());
                    }
                    _ => return Parsed::Usage("--duration-s needs a positive number (s)".into()),
                }
            }
            "--max-det-ms" => {
                if verb != EspVerb::UiSoak {
                    return Parsed::Usage("--max-det-ms is only for esp ui-soak".into());
                }
                match rest.next() {
                    Some(v) if v.parse::<f64>().is_ok_and(|f| f.is_finite() && f > 0.0) => {
                        parsed.max_det_ms = Some(v.clone());
                    }
                    _ => return Parsed::Usage("--max-det-ms needs a positive number (ms)".into()),
                }
            }
            "--max-temp-c" => {
                if verb != EspVerb::UiSoak {
                    return Parsed::Usage("--max-temp-c is only for esp ui-soak".into());
                }
                match rest.next() {
                    Some(v) if v.parse::<f64>().is_ok_and(|f| f.is_finite() && f > 0.0) => {
                        parsed.max_temp_c = Some(v.clone());
                    }
                    _ => return Parsed::Usage("--max-temp-c needs a positive number (°C)".into()),
                }
            }
            "--max-mem-drop-kb" => {
                if verb != EspVerb::UiSoak {
                    return Parsed::Usage("--max-mem-drop-kb is only for esp ui-soak".into());
                }
                match rest.next().and_then(|v| v.parse::<u64>().ok()) {
                    Some(kb) => parsed.max_mem_drop_kb = Some(kb),
                    None => {
                        return Parsed::Usage(
                            "--max-mem-drop-kb needs a non-negative integer (KB)".into(),
                        );
                    }
                }
            }
            "--max-faults" => {
                if verb != EspVerb::UiSoak {
                    return Parsed::Usage("--max-faults is only for esp ui-soak".into());
                }
                match rest.next().and_then(|v| v.parse::<usize>().ok()) {
                    Some(n) => parsed.max_faults = Some(n),
                    None => {
                        return Parsed::Usage("--max-faults needs a non-negative integer".into());
                    }
                }
            }
            "--samples" => {
                if verb != EspVerb::UiBench {
                    return Parsed::Usage("--samples is only for esp ui-bench".into());
                }
                match rest.next().and_then(|v| v.parse::<usize>().ok()) {
                    Some(n) => parsed.bench_samples = Some(n),
                    None => return Parsed::Usage("--samples needs an integer (1..=500)".into()),
                }
            }
            "--interval-ms" => {
                if !matches!(
                    verb,
                    EspVerb::UiBench
                        | EspVerb::UiWatch
                        | EspVerb::UiRecord
                        | EspVerb::UiDoctor
                        | EspVerb::UiExportGates
                        | EspVerb::UiSoak
                ) {
                    return Parsed::Usage(
                        "--interval-ms is only for esp ui-bench, esp ui-watch, esp ui-record, esp ui-doctor, esp ui-export-gates and esp ui-soak"
                            .into(),
                    );
                }
                match rest.next().and_then(|v| v.parse::<u64>().ok()) {
                    Some(ms) => parsed.bench_interval_ms = Some(ms),
                    None => {
                        return Parsed::Usage("--interval-ms needs a non-negative integer".into());
                    }
                }
            }
            "--frames" => {
                if !matches!(
                    verb,
                    EspVerb::UiRecord | EspVerb::UiDoctor | EspVerb::UiExportGates
                ) {
                    return Parsed::Usage(
                        "--frames is only for esp ui-record, esp ui-doctor and esp ui-export-gates"
                            .into(),
                    );
                }
                match rest.next().and_then(|v| v.parse::<usize>().ok()) {
                    Some(n) => parsed.record_frames = Some(n),
                    None => return Parsed::Usage("--frames needs an integer (1..=200)".into()),
                }
            }
            "--max-skew-pct" => {
                if !matches!(
                    verb,
                    EspVerb::UiRecord | EspVerb::UiDoctor | EspVerb::UiExportGates
                ) {
                    return Parsed::Usage(
                        "--max-skew-pct is only for esp ui-record, esp ui-doctor and esp ui-export-gates"
                            .into(),
                    );
                }
                match rest.next() {
                    Some(v) if !v.trim().is_empty() => parsed.max_skew_pct = Some(v.clone()),
                    _ => return Parsed::Usage("--max-skew-pct needs a non-negative number".into()),
                }
            }
            "--max-jitter-px" => {
                if !matches!(
                    verb,
                    EspVerb::UiRecord | EspVerb::UiDoctor | EspVerb::UiExportGates
                ) {
                    return Parsed::Usage(
                        "--max-jitter-px is only for esp ui-record, esp ui-doctor and esp ui-export-gates"
                            .into(),
                    );
                }
                match rest.next() {
                    Some(v) if !v.trim().is_empty() => parsed.max_jitter_px = Some(v.clone()),
                    _ => {
                        return Parsed::Usage("--max-jitter-px needs a non-negative number".into());
                    }
                }
            }
            "--max-pose-flips" => {
                if !matches!(
                    verb,
                    EspVerb::UiRecord | EspVerb::UiDoctor | EspVerb::UiExportGates
                ) {
                    return Parsed::Usage(
                        "--max-pose-flips is only for esp ui-record, esp ui-doctor and esp ui-export-gates"
                            .into(),
                    );
                }
                match rest.next().and_then(|v| v.parse::<usize>().ok()) {
                    Some(n) => parsed.max_pose_flips = Some(n),
                    None => {
                        return Parsed::Usage(
                            "--max-pose-flips needs a non-negative integer".into(),
                        );
                    }
                }
            }
            "--max-ms" => {
                if !matches!(verb, EspVerb::UiBench | EspVerb::UiWatch) {
                    return Parsed::Usage(
                        "--max-ms is only for esp ui-bench and esp ui-watch".into(),
                    );
                }
                match rest.next() {
                    Some(v) if !v.trim().is_empty() => parsed.bench_max_ms = Some(v.clone()),
                    _ => {
                        return Parsed::Usage(
                            "--max-ms needs a positive latency ceiling (ms)".into(),
                        );
                    }
                }
            }
            "--ticks" => {
                if verb != EspVerb::UiWatch {
                    return Parsed::Usage("--ticks is only for esp ui-watch".into());
                }
                match rest.next().and_then(|v| v.parse::<usize>().ok()) {
                    Some(n) => parsed.watch_ticks = Some(n),
                    None => return Parsed::Usage("--ticks needs a non-negative integer".into()),
                }
            }
            "--fail-on-fault" => {
                if verb != EspVerb::UiWatch {
                    return Parsed::Usage("--fail-on-fault is only for esp ui-watch".into());
                }
                parsed.fail_on_fault = true;
            }
            "--fail-on-max" => {
                if verb != EspVerb::UiWatch {
                    return Parsed::Usage("--fail-on-max is only for esp ui-watch".into());
                }
                parsed.fail_on_max = true;
            }
            "--camera" | "--camera-id" => {
                if !matches!(
                    verb,
                    EspVerb::UiControl
                        | EspVerb::UiCalib
                        | EspVerb::UiSnapshot
                        | EspVerb::UiDoctor
                        | EspVerb::UiExportGates
                        | EspVerb::UiCalibSession
                ) {
                    return Parsed::Usage(
                        "--camera / --camera-id is only for esp ui-control, esp ui-calib, esp ui-snapshot, esp ui-doctor, esp ui-export-gates and esp ui-calib-session"
                            .into(),
                    );
                }
                match rest.next() {
                    Some(v) if !v.trim().is_empty() => parsed.camera_id = Some(v.clone()),
                    _ => return Parsed::Usage("--camera-id needs a camera id".into()),
                }
            }
            "--width" => {
                if verb != EspVerb::UiCalib {
                    return Parsed::Usage("--width is only for esp ui-calib".into());
                }
                match rest.next().and_then(|v| v.parse::<u16>().ok()) {
                    Some(w) => parsed.calib_width = Some(w),
                    None => return Parsed::Usage("--width needs an integer (pixels)".into()),
                }
            }
            "--height" => {
                if verb != EspVerb::UiCalib {
                    return Parsed::Usage("--height is only for esp ui-calib".into());
                }
                match rest.next().and_then(|v| v.parse::<u16>().ok()) {
                    Some(h) => parsed.calib_height = Some(h),
                    None => return Parsed::Usage("--height needs an integer (pixels)".into()),
                }
            }
            "--fx" => {
                if verb != EspVerb::UiCalib {
                    return Parsed::Usage("--fx is only for esp ui-calib".into());
                }
                match rest.next() {
                    Some(v) if !v.trim().is_empty() => parsed.calib_fx = Some(v.clone()),
                    _ => return Parsed::Usage("--fx needs a positive number".into()),
                }
            }
            "--fy" => {
                if verb != EspVerb::UiCalib {
                    return Parsed::Usage("--fy is only for esp ui-calib".into());
                }
                match rest.next() {
                    Some(v) if !v.trim().is_empty() => parsed.calib_fy = Some(v.clone()),
                    _ => return Parsed::Usage("--fy needs a positive number".into()),
                }
            }
            "--cx" => {
                if verb != EspVerb::UiCalib {
                    return Parsed::Usage("--cx is only for esp ui-calib".into());
                }
                match rest.next() {
                    Some(v) if !v.trim().is_empty() => parsed.calib_cx = Some(v.clone()),
                    _ => return Parsed::Usage("--cx needs a positive number".into()),
                }
            }
            "--cy" => {
                if verb != EspVerb::UiCalib {
                    return Parsed::Usage("--cy is only for esp ui-calib".into());
                }
                match rest.next() {
                    Some(v) if !v.trim().is_empty() => parsed.calib_cy = Some(v.clone()),
                    _ => return Parsed::Usage("--cy needs a positive number".into()),
                }
            }
            "--read" => {
                if verb != EspVerb::UiCalib {
                    return Parsed::Usage("--read is only for esp ui-calib".into());
                }
                parsed.calib_read = true;
            }
            "--from-dmca" => {
                if verb != EspVerb::UiCalib {
                    return Parsed::Usage("--from-dmca is only for esp ui-calib".into());
                }
                match rest.next() {
                    Some(p) if !p.trim().is_empty() => {
                        parsed.calib_from_dmca = Some(PathBuf::from(p))
                    }
                    _ => {
                        return Parsed::Usage(
                            "--from-dmca needs a 128-byte DMCA calibration file".into(),
                        );
                    }
                }
            }
            "--pipeline" => {
                if verb != EspVerb::UiControl {
                    return Parsed::Usage("--pipeline is only for esp ui-control".into());
                }
                match rest.next() {
                    Some(v) if !v.trim().is_empty() => parsed.pipeline_id = Some(v.clone()),
                    _ => return Parsed::Usage("--pipeline needs a pipeline id".into()),
                }
            }
            "--ae" => {
                if verb != EspVerb::UiControl {
                    return Parsed::Usage("--ae is only for esp ui-control".into());
                }
                match rest.next().map(String::as_str) {
                    Some("true" | "1" | "on") => parsed.ae = Some(true),
                    Some("false" | "0" | "off") => parsed.ae = Some(false),
                    _ => return Parsed::Usage("--ae needs true or false".into()),
                }
            }
            "--exposure-us" => {
                if verb != EspVerb::UiControl {
                    return Parsed::Usage("--exposure-us is only for esp ui-control".into());
                }
                match rest.next().and_then(|v| v.parse::<u32>().ok()) {
                    Some(us) => parsed.exposure_us = Some(us),
                    None => {
                        return Parsed::Usage(
                            "--exposure-us needs an integer (microseconds)".into(),
                        );
                    }
                }
            }
            "--gain" => {
                if verb != EspVerb::UiControl {
                    return Parsed::Usage("--gain is only for esp ui-control".into());
                }
                match rest.next() {
                    Some(v) if v.parse::<f64>().is_ok_and(|f| f.is_finite() && f >= 0.0) => {
                        parsed.gain = Some(v.clone());
                    }
                    _ => return Parsed::Usage("--gain needs a non-negative number".into()),
                }
            }
            "--fps" => {
                if verb != EspVerb::UiControl {
                    return Parsed::Usage("--fps is only for esp ui-control".into());
                }
                match rest.next().and_then(|v| v.parse::<u16>().ok()) {
                    Some(fps) if fps > 0 => parsed.target_fps = Some(fps),
                    _ => return Parsed::Usage("--fps needs a positive integer".into()),
                }
            }
            "--dictionary" => {
                if verb != EspVerb::UiControl {
                    return Parsed::Usage("--dictionary is only for esp ui-control".into());
                }
                match rest.next() {
                    Some(v) if !v.trim().is_empty() => parsed.dictionary = Some(v.clone()),
                    _ => return Parsed::Usage("--dictionary needs a dictionary name".into()),
                }
            }
            "--tag-size-mm" => {
                if verb != EspVerb::UiControl {
                    return Parsed::Usage("--tag-size-mm is only for esp ui-control".into());
                }
                match rest.next().and_then(|v| v.parse::<u16>().ok()) {
                    Some(mm) if mm > 0 => parsed.tag_size_mm = Some(mm),
                    _ => {
                        return Parsed::Usage("--tag-size-mm needs a positive integer (mm)".into());
                    }
                }
            }
            "--enabled" => {
                if verb != EspVerb::UiControl {
                    return Parsed::Usage("--enabled is only for esp ui-control".into());
                }
                match rest.next().map(String::as_str) {
                    Some("true" | "1" | "on") => parsed.pipeline_enabled = Some(true),
                    Some("false" | "0" | "off") => parsed.pipeline_enabled = Some(false),
                    _ => return Parsed::Usage("--enabled needs true or false".into()),
                }
            }
            "--ip" => {
                if verb != EspVerb::UiDiscover {
                    return Parsed::Usage("--ip is only for esp ui-discover".into());
                }
                match rest.next() {
                    Some(v) if !v.trim().is_empty() => parsed.ips.push(v.clone()),
                    _ => {
                        return Parsed::Usage("--ip needs a local IP or http://<ip>[:port]".into());
                    }
                }
            }
            "--cidr" => {
                if verb != EspVerb::UiDiscover {
                    return Parsed::Usage("--cidr is only for esp ui-discover".into());
                }
                match rest.next() {
                    Some(v) if !v.trim().is_empty() => parsed.cidrs.push(v.clone()),
                    _ => {
                        return Parsed::Usage(
                            "--cidr needs a local IPv4 CIDR (e.g. 10.42.0.0/29)".into(),
                        );
                    }
                }
            }
            "--no-host-scan" => {
                if verb != EspVerb::UiDiscover {
                    return Parsed::Usage("--no-host-scan is only for esp ui-discover".into());
                }
                parsed.no_host_scan = true;
            }
            "--fail-on-pattern" => {
                if !matches!(verb, EspVerb::SoakGate | EspVerb::ProofBundle) {
                    return Parsed::Usage(
                        "--fail-on-pattern is only for esp soak-gate and esp proof-bundle".into(),
                    );
                }
                match rest.next() {
                    Some(pat) if !pat.trim().is_empty() => parsed.fail_on_pattern.push(pat.clone()),
                    _ => {
                        return Parsed::Usage(
                            "--fail-on-pattern needs a non-empty substring".into(),
                        );
                    }
                }
            }
            flag if flag.starts_with("--") => {
                return Parsed::Usage(format!("unknown option {flag}"));
            }
            other => {
                return Parsed::Usage(format!("unexpected positional argument {other:?} for esp"));
            }
        }
    }

    Parsed::Esp(Box::new(parsed))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn a_command_reads_its_address_verb_and_options_in_any_order() {
        let parsed = parse(&words(
            "slots --json orion+tcp://[::1]:9200 trial slot-2 --state /x",
        ));
        assert_eq!(
            parsed,
            Parsed::Run(Command {
                address: "orion+tcp://[::1]:9200".into(),
                verb: Verb::Trial("slot-2".into()),
                json: true,
                state: Some(PathBuf::from("/x")),
                reflashed: false,
                identity: None,
            })
        );
    }

    #[test]
    fn operands_and_flags_are_checked() {
        assert!(matches!(
            parse(&words("slots a list extra")),
            Parsed::Usage(_)
        ));
        assert!(matches!(parse(&words("slots a install")), Parsed::Usage(_)));
        assert!(matches!(
            parse(&words("slots a list --reflashed")),
            Parsed::Usage(_)
        ));
        assert!(matches!(
            parse(&words("slots a list --nope")),
            Parsed::Usage(_)
        ));
        assert!(matches!(parse(&words("slots a")), Parsed::Usage(_)));
        assert!(matches!(parse(&words("boards a list")), Parsed::Usage(_)));
        assert_eq!(parse(&words("")), Parsed::Help);
    }

    #[test]
    fn cycle_takes_an_address_two_images_and_a_scorecard() {
        assert_eq!(
            parse(&words(
                "cycle orion+tcp://[::1]:9200 --good g.tar --bad b.tar --scorecard /x/card.txt --dry-run"
            )),
            Parsed::Cycle(CycleArgs {
                address: "orion+tcp://[::1]:9200".into(),
                good: PathBuf::from("g.tar"),
                bad: PathBuf::from("b.tar"),
                scorecard: PathBuf::from("/x/card.txt"),
                state: None,
                identity: None,
                json: false,
                dry_run: true,
            })
        );
        assert!(matches!(
            parse(&words("cycle a --good g.tar --bad b.tar")),
            Parsed::Usage(_)
        ));
        assert!(matches!(
            parse(&words("cycle --good g --bad b --scorecard s")),
            Parsed::Usage(_)
        ));
        assert!(matches!(
            parse(&words("cycle a --good g --bad b --scorecard s --reflashed")),
            Parsed::Usage(_)
        ));
    }

    #[test]
    fn hold_takes_an_address_and_whole_seconds() {
        assert_eq!(
            parse(&words("hold orion+tcp://[::1]:9200 90 --json --state /x")),
            Parsed::Run(Command {
                address: "orion+tcp://[::1]:9200".into(),
                verb: Verb::Hold(90),
                json: true,
                state: Some(PathBuf::from("/x")),
                reflashed: false,
                identity: None,
            })
        );
        assert!(matches!(parse(&words("hold a")), Parsed::Usage(_)));
        assert!(matches!(parse(&words("hold a 0")), Parsed::Usage(_)));
        assert!(matches!(parse(&words("hold a soon")), Parsed::Usage(_)));
        assert!(matches!(parse(&words("hold a 9 extra")), Parsed::Usage(_)));
        assert!(matches!(parse(&words("hold a 9 --nope")), Parsed::Usage(_)));
        assert!(matches!(
            parse(&words("time orion+tcp://[::1]:9200 90")),
            Parsed::Run(Command {
                verb: Verb::Time(90),
                ..
            })
        ));
        assert!(matches!(parse(&words("time a 0")), Parsed::Usage(_)));
    }

    #[test]
    fn bench_key_takes_one_directory_and_json() {
        assert_eq!(
            parse(&words("bench-key /x/keys --json")),
            Parsed::BenchKey {
                directory: PathBuf::from("/x/keys"),
                json: true,
            }
        );
        assert!(matches!(parse(&words("bench-key")), Parsed::Usage(_)));
        assert!(matches!(parse(&words("bench-key a b")), Parsed::Usage(_)));
        assert!(matches!(
            parse(&words("bench-key a --state s")),
            Parsed::Usage(_)
        ));
    }
}
