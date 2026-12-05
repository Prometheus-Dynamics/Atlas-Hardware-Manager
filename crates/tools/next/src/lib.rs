//! `atlas-next slots`: the slot cycle on a board that runs a `next` image, from the computer,
//! with nothing but the board's Orion address.
//!
//! This is the milestone's test tool, not the product CLI. It adds no board logic: every command
//! is a call into the crates that already do the work (`atlas-board-slots` for the slots, the
//! trial follower and the install job; `atlas-session` for the connection).
//!
//! The pin rule lives here, in front of every command except `fingerprint` and `pin`:
//!
//! 1. A board never seen before refuses every command and shows its key fingerprint.
//! 2. `pin` records the fingerprint for that address. Nothing else trusts a board.
//! 3. A board that answers with another key refuses, naming both fingerprints.
//! 4. `repin --reflashed` is the only way to replace a pin.
//!
//! [`execute`] is what the binary runs, and what the tests run. Its output goes to any `Write`.

mod args;
pub mod bench_key;
mod commands;
mod cycle;
pub mod esp;
mod hold;
pub mod identity;
mod link;
mod offers;
mod pins;
mod report;
mod time;
pub mod usb_boot;

use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use atlas_session::{Pause, RealPause};
use orion::Address;
use tokio::sync::Notify;

pub use pins::PINS_FILE;

/// How long a command waits for a node to answer before it says so.
pub const WAIT: Duration = Duration::from_secs(15);

/// The usage text.
pub const USAGE: &str = "usage: atlas-next slots <address> <command> [options]
       atlas-next bench-key <directory> [--json]

  <address>   an Orion address as Orion reads it: orion+tcp://host[:port],
              orion+tcp://[::1]:9200, orion+tcp://[fe80::1%eth0]:9200, or a socket path

  fingerprint                 show the board's key fingerprint (no pin needed)
  pin                         trust the board's key for this address
  repin --reflashed           replace the pin after the board was reflashed
  list                        the board's slots
  install <image file>        install the slot of an OS image (the .img.xz a first flash writes); prints the stages
  trial <slot id>             start a trial and follow it to its outcome (Ctrl-C stops following)
  confirm <slot id>           make the slot the default
  remove <slot id>            remove a slot (never a starred or the default one)
  last-boot                   the board's last boot: its number, slot and how it ended
  rollback                    restart a running trial the board has not confirmed: it comes back in the default slot
  reboot-usb [target]         restart the running board into USB boot through its own way back (target: rpiboot,
                              the board's declared one, by default); the board's boot ROM takes it on the next boot only

  enrol <address>             ask the board to know this PC's identity (no proof: the owner approves it)
  identity                    this PC's client identity: made once, prints its fingerprint and file

  cycle <address> --good <image> --bad <image> --scorecard <file> [--json] [--dry-run]
                              the slot cycle in one run: install, trial, a forced bad trial that falls
                              back by itself, confirm; one scorecard file says each step in plain words
                              (--json also writes <file>.json; --dry-run lists the steps and sends nothing)
  usb-boot (--agent <host:port> | --serve-dir <new dir>) --port <usb path> --image <file>
           --pubkey <file> [--bootfiles <dir>] [--timeout <s>] [--dry-run]
           [--bay-exact] [--control padded --base <file>]
                              USB boot a board through the SystemCore agent with a built image's
                              boot files (never writes the eMMC; refuses before sending on any check).
                              --bay-exact serves the partition image byte for byte as boot.img
                              (boot_ramdisk=1); --control padded --base <A> serves option R's
                              control C: A's partition with only its bay padded back (with
                              --bay-exact; any other difference is refused);
                              --serve-dir writes the checked BAY-EXACT set and the second stage
                              (2712/) for `rpiboot -v -d <dir> -p <usb path>` on this PC

  bench-key <directory>       make the throwaway bench signing key (bench boards only, never a
                              released image): bench.seed, bench.pub, bench.keys in a new directory

  hold <address> <seconds>    hold: bench check only. Takes the session's hold on a pinned board through the same hold the app's terminal and jobs use, sends nothing else, and prints each lease renewal and any lapse. Exit 0 when the lease was kept, 1 on a lapse or no renewal.

  time <address> <seconds>    time: bench check only. The session offers this computer's time to a board it finds; this reads what became of the offer, prints each time the board asks, and the board's clock against this computer's before and after. Exit 0 when the board took the time, asked for it and says its clock is synced; 1 otherwise.

  offers <address> --out <file.json>
                              offers: bench only. Records what the board's node offers (facts, resources and each device's describe, topics) into one JSON file, for the sim's fixture. Reads only; exit 0 when the file was written, 1 otherwise.

  esp ls [--allow-usb <vid:pid:serial>]... [--json]
  esp info [--port <tty> | --serial <mac>] [--chip <chip>] [--baud <n>] [--allow-usb <vid:pid:serial>]... [--json]
  esp verify --manifest <flash-manifest.json> [--require-sha256sums] [--bindings <file.json>] [--bind <serial>=<image>]...
             [--allow-usb <vid:pid:serial>]... [--baud <n>] [--json]
  esp flash (--manifest <flash-manifest.json> [--image <name>] [--require-sha256sums] | --bin <file> --chip <chip> [--offset <hex>])
            [--port <tty> | --serial <mac>] [--baud <n>] [--before <mode>] [--after <mode>]
            [--allow-usb <vid:pid:serial>]... [--dry-run] [--json]
  esp fleet-flash --manifest <flash-manifest.json> [--require-sha256sums] [--bindings <file.json>] [--bind <serial>=<image>]...
                  [--allow-usb <vid:pid:serial>]... [--baud <n>] [--before <mode>] [--after <mode>]
                  [--watch-secs <secs>] [--dry-run] [--json]
  esp watch [--port <tty> | --serial <mac>] [--baud <n>] [--lines <n>] [--timeout <secs>] [--allow-usb <vid:pid:serial>]... [--json]
  esp capture [--port <tty> | --serial <mac>] [--out <file.jsonl>] [--baud <n>] [--lines <n>] [--timeout <secs>]
              [--reattach] [--allow-usb <vid:pid:serial>]... [--json]
  esp fleet-capture --out-dir <dir> [--bindings <file.json>] [--serial <mac>]... [--baud <n>] [--lines <n>]
                    [--timeout <secs>] [--reattach] [--allow-usb <vid:pid:serial>]... [--json]
  esp fleet-health [--bindings <file.json>] [--bind <serial>=<image>]... [--allow-usb <vid:pid:serial>]... [--json]
  esp soak-gate --capture-dir <dir> [--min-duration-secs <secs>] [--max-gap-ms <ms>] [--fail-on-pattern <str>]... [--json]
  esp bench-table --capture-dir <dir> [--format md|json|ascii] [--out <file>] [--json]
  esp bindings-init --manifest <flash-manifest.json> [--allow-usb <vid:pid:serial>]... [--out <bindings.json>] [--json]
  esp proof-bundle --capture-dir <dir> --out-dir <dir> [--manifest <flash-manifest.json>] [--min-duration-secs <secs>]
                   [--max-gap-ms <ms>] [--max-resets <n>] [--min-fps <f>] [--fail-on-pattern <str>]...
                   [--gaia-out <file.json>] [--json]
  esp proof-verify --bundle-dir <dir> [--json]
  esp proof-diff --baseline <bundle-a> --candidate <bundle-b> [--format md|json] [--max-fps-drop-pct <f>]
                 [--max-p99-growth-pct <f>] [--out <file>] [--json]
  esp proof-list --dir <proof-bundles-dir> [--json]
  esp proof-export-gaia --bundle-dir <dir> [--out <file.json>] [--json]
  esp proof-report --bundle-dir <dir> [--out <report.html>] [--json]
  esp proof-archive --bundle-dir <dir> [--out <bundle.tar>] [--include-report] [--include-gaia] [--json]
  esp proof-archive-verify --archive <bundle.tar> [--json]
  esp proof-extract --archive <bundle.tar> --out-dir <dir> [--json]
  esp proof-summary-md --archive <bundle.tar> [--out <summary.md>] [--json]
  esp diagnostics --capture-dir <dir> [--max-die-c <f>] [--max-heap-drop-bytes <n>] [--max-p99-ms <f>] [--json]
  esp ui-proxy ([--port <tty> | --serial <mac>] [--baud <n>] [--allow-usb <vid:pid:serial>]... | --unix <socket>)
               [--bind <127.0.0.1:port>] [--json]
  esp ui-probe ([--port <tty> | --serial <mac>] [--baud <n>] [--allow-usb <vid:pid:serial>]... | --unix <socket>)
               [--timeout-ms <ms>] [--json]
  esp ui-discover [--ip <addr>]... [--cidr <net/prefix>]... [--no-host-scan] [--timeout-ms <ms>] [--json]
  esp ui-metrics --url <http://local-ip[:port]/> [--timeout-ms <ms>] [--json]
  esp ui-report --url <http://local-ip[:port]/> [--url ...] [--out <report.md>] [--timeout-ms <ms>] [--json]
  esp ui-control --url <http://local-ip[:port]/> [--url ...] [--camera <id>] [--pipeline <id>]
                 [--ae true|false] [--exposure-us <n>] [--gain <f>] [--fps <n>]
                 [--dictionary <name>] [--tag-size-mm <n>] [--enabled true|false] [--timeout-ms <ms>] [--json]
  esp ui-calib --url <http://local-ip[:port]/> [--url ...] (--read | --from-dmca <calib.dmca.bin> | --width <px> --height <px> --fx <f> --fy <f> --cx <f> --cy <f>)
               [--camera-id <id>] [--timeout-ms <ms>] [--json]
  esp ui-bench --url <http://local-ip[:port]/> [--url ...] [--samples <n>] [--interval-ms <ms>]
               [--max-ms <f>] [--timeout-ms <ms>] [--out <bench.json>] [--json]
  esp ui-snapshot --url <http://local-ip[:port]/> [--url ...] --out-dir <dir>
                  [--camera-id <id>] [--timeout-ms <ms>] [--json]
  esp ui-smoke --url <http://local-ip[:port]/> [--url ...] [--timeout-ms <ms>] [--json]
  esp ui-watch --url <http://local-ip[:port]/> [--url ...] [--interval-ms <ms>] [--ticks <n>]
               [--max-ms <f>] [--fail-on-fault] [--fail-on-max] [--timeout-ms <ms>] [--json]
  esp ui-record --url <http://local-ip[:port]/> [--url ...] [--frames <n>] [--interval-ms <ms>]
                [--out-dir <dir>] [--max-skew-pct <f>] [--max-jitter-px <f>] [--max-pose-flips <n>]
                [--timeout-ms <ms>] [--json]
  esp ui-doctor ([--url <http://local-ip[:port]/>]... | --discover) [--frames <n>] [--interval-ms <ms>]
                [--max-jitter-px <f>] [--max-skew-pct <f>] [--max-pose-flips <n>] [--camera-id <id>]
                [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-export-gates ([--url <http://local-ip[:port]/>]... | --discover) --out-dir <dir> [--frames <n>]
                      [--interval-ms <ms>] [--transport ethernet|usb_ncm|wifi|usb_uart]
                      [--max-jitter-px <f>] [--max-skew-pct <f>] [--max-pose-flips <n>]
                      [--camera-id <id>] [--timeout-ms <ms>] [--json]
  esp ui-bench-diff --before <path> --after <path> [--max-latency-regression-pct <f>]
                    [--max-fps-drop-pct <f>] [--markdown] [--json]
  esp ui-soak ([--url <http://local-ip[:port]/>]... | --discover) [--duration-s <n>] [--interval-ms <ms>]
              [--max-det-ms <f>] [--max-temp-c <f>] [--max-mem-drop-kb <n>] [--max-faults <n>]
              [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-alerts ([--url <http://local-ip[:port]/>]... | --discover) [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-calib-session --url <http://local-ip[:port]/> [--camera-id <id>] [--action status|start|reset]
                       [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-power-rails ([--url <http://local-ip[:port]/>]... | --discover) [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-stage-profiler ([--url <http://local-ip[:port]/>]... | --discover) [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-frame-pacer ([--url <http://local-ip[:port]/>]... | --discover) [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-memory-headroom ([--url <http://local-ip[:port]/>]... | --discover) [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-exposure ([--url <http://local-ip[:port]/>]... | --discover) [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-max-latency-sla ([--url <http://local-ip[:port]/>]... | --discover) [--budget-us <us>] [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-core-balance ([--url <http://local-ip[:port]/>]... | --discover) [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-health-rollup ([--url <http://local-ip[:port]/>]... | --discover) [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-dma-contention ([--url <http://local-ip[:port]/>]... | --discover) [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-work-scheduler ([--url <http://local-ip[:port]/>]... | --discover) [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-fleet-beacons ([--url <http://local-ip[:port]/>]... | --discover) [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-vision-compliance ([--url <http://local-ip[:port]/>]... | --discover) [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-vision-budget ([--url <http://local-ip[:port]/>]... | --discover) [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-camera-integrity ([--url <http://local-ip[:port]/>]... | --discover) [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-relay-link ([--url <http://local-ip[:port]/>]... | --discover) [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-display-health ([--url <http://local-ip[:port]/>]... | --discover) [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-media-receipt ([--url <http://local-ip[:port]/>]... | --discover) [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-node-executive ([--url <http://local-ip[:port]/>]... | --discover) [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-fleet-executive ([--url <http://local-ip[:port]/>]... | --discover) [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-ops-health ([--url <http://local-ip[:port]/>]... | --discover) [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-reliability ([--url <http://local-ip[:port]/>]... | --discover) [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-peripherals-health ([--url <http://local-ip[:port]/>]... | --discover) [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-full-node-health ([--url <http://local-ip[:port]/>]... | --discover) [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-full-fleet-health ([--url <http://local-ip[:port]/>]... | --discover) [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-vision-pacing ([--url <http://local-ip[:port]/>]... | --discover) [--timeout-ms <ms>] [--markdown] [--json]
  esp ui-compute-efficiency ([--url <http://local-ip[:port]/>]... | --discover) [--timeout-ms <ms>] [--markdown] [--json]
  esp release-verify --seal <release-merkle-seal.json> [--bundle-dir <dir>] [--expected-root <64-hex>] [--json]
  esp release-preflight --seal <release-merkle-seal.json> [--bundle-dir <dir>] [--expected-root <64-hex>] [--json]
  esp recover (--manifest <flash-manifest.json> [--image <name>] [--require-sha256sums] | --bin <file> --chip <chip> [--offset <hex>])
              [--port <tty> | --serial <mac>] [--baud <n>] [--before <mode>] [--after <mode>]
              [--allow-usb <vid:pid:serial>]... [--dry-run] [--json]
                              discover, inspect, verify/plan or flash a fleet manifest, watch serial logs, or recover
                              Espressif USB-serial boards (strict VID 303a by default; opt in USB-UART bridges
                              only with exact --allow-usb or a data-only --bindings JSON file)

options:
  --state <dir>      where pins and the trial's saved watches live
                     (default: $XDG_DATA_HOME/atlas-next, else ~/.local/share/atlas-next)
  --identity <file>  the PC's identity file (default: <config>/atlas/identity.key, mode 0600)
  --json             one JSON document on stdout instead of text

exit status: 0 done; 1 the board refused or the outcome is a failure; 2 usage;
             3 the pin rule refused the board; 4 the outcome is unknown after a reconnect (what was
             checked is said; running it again is your choice)";

/// What a run needs from its surroundings. The binary builds it from the real clock and the
/// real waits; a test builds it with a yielding pause and short polls.
#[derive(Debug)]
pub struct Env {
    /// The state directory when `--state` is not given. `None` means there is none: the command
    /// then refuses, unless `--state` is given.
    pub state_dir: Option<PathBuf>,
    /// The identity file when `--identity` is not given. `None` means there is none: the command
    /// then refuses, unless `--identity` is given. The binary sets the user's default; a test sets
    /// a file under its own scratch directory, never the real config directory.
    pub identity_default: Option<PathBuf>,
    /// The wait between a connection's tries.
    pub pause: Arc<dyn Pause>,
    /// How long a command waits for a node to answer.
    pub wait: Duration,
    /// How often a settling trial's records are read again while the board stays connected.
    pub recheck: Duration,
    /// Set by the binary when Ctrl-C should stop a trial's following. `None` means it never does.
    pub stop: Option<Arc<Notify>>,
    /// Whether the Lemnos this build pins publishes the boot id (`info.last_attempt.boot`). The binary
    /// takes `cycle::INFO_IN_PIN`; a test sets it false for a board without the field.
    pub info_in_pin: bool,
    /// Optional port source override for `atlas-next esp` (defaults to Linux sysfs).
    pub esp_ports: Option<Arc<dyn atlas_espressif::PortSource>>,
    /// Optional `espflash` runner override for `atlas-next esp` (defaults to subprocess `espflash`).
    pub esp_runner: Option<Arc<dyn atlas_espressif::EspflashRunner>>,
    /// Optional serial capture opener override for `atlas-next esp capture` tests.
    pub esp_opener: Option<Arc<dyn atlas_espressif::CaptureOpener>>,
}

impl Env {
    /// The real environment: real waits, the default poll, no Ctrl-C handler (the binary sets one
    /// for a trial only).
    #[must_use]
    pub fn new(state_dir: Option<PathBuf>) -> Self {
        Self {
            state_dir,
            identity_default: None,
            pause: Arc::new(RealPause),
            wait: WAIT,
            recheck: atlas_board_slots::trial::RECHECK,
            stop: None,
            info_in_pin: cycle::INFO_IN_PIN,
            esp_ports: None,
            esp_runner: None,
            esp_opener: None,
        }
    }
}

/// Runs one command line (the arguments after the program name). Returns the exit status.
pub async fn execute<W: Write>(args: &[String], env: &Env, out: &mut W) -> i32 {
    match args::parse(args) {
        args::Parsed::Help => {
            let _ = writeln!(out, "{USAGE}");
            0
        }
        args::Parsed::Usage(why) => {
            let _ = writeln!(out, "atlas-next: {why}\n\n{USAGE}");
            2
        }
        args::Parsed::Run(command) => commands::run(command, env, out).await,
        args::Parsed::BenchKey { directory, json } => bench_key::run(&directory, json, out),
        args::Parsed::Cycle(cycle_args) => cycle::run(&cycle_args, env, out).await,
        args::Parsed::UsbBoot(options) => usb_boot::run(&options, env, out).await,
        args::Parsed::Esp(esp_args) => esp::run(&esp_args, env, out).await,
        args::Parsed::Identity {
            identity: file,
            json,
        } => match file.or_else(|| env.identity_default.clone()) {
            Some(path) => identity::run(&path, json, out),
            None => {
                let _ = writeln!(out, "atlas-next: no identity file: give --identity <file>");
                2
            }
        },
    }
}

/// Whether the command line is a trial, `usb-boot`, or `esp watch`: the commands Ctrl-C stops
/// cleanly (every other command keeps the default Ctrl-C).
#[must_use]
pub fn is_trial(args: &[String]) -> bool {
    match args::parse(args) {
        args::Parsed::UsbBoot(_)
        | args::Parsed::Run(args::Command {
            verb: args::Verb::Trial(_),
            ..
        }) => true,
        args::Parsed::Esp(esp_args) => matches!(
            esp_args.verb,
            esp::EspVerb::Watch
                | esp::EspVerb::Capture
                | esp::EspVerb::FleetCapture
                | esp::EspVerb::FleetFlash
                | esp::EspVerb::UiWatch
        ),
        _ => false,
    }
}

/// An Orion address as Orion reads it. Nothing is added to the text: a bare `127.0.0.1:9200` is
/// refused by Orion, and the refusal is returned as Orion words it.
///
/// # Errors
///
/// Orion's own words when it does not read the address.
pub fn parse_address(text: &str) -> Result<Address, String> {
    text.parse::<Address>()
}

/// What the board at `address` says about itself now, signed by its own key, with no pin and nothing trusted: what
/// `atlas flash` chooses the way an image goes on by. Waits at most `env.wait` for an answer. The session signs
/// with the PC's identity (`env.identity_default`), as every board command does.
///
/// # Errors
///
/// The address cannot be read, there is no identity file or it cannot be loaded, or the board did not answer, in
/// words.
pub async fn seen(env: &Env, address: &str) -> Result<orion::node::Node, String> {
    let address = parse_address(address)?;
    let path = env
        .identity_default
        .clone()
        .ok_or_else(|| "no identity file".to_owned())?;
    let key = identity::load_or_create(&path)?.secret;
    link::probe(env, &address, &key).await
}

/// The board's LED ring kept dark while a board session works ([`atlas_actions::leds`]): from [`hold_dark`] until
/// [`Dark::put_back`]. Dropping it without `put_back` ends its session, and the board puts the ring back by itself.
pub struct Dark {
    // The session's monitor lives as long as this does.
    _sessions: atlas_session::Sessions,
    stop: tokio::sync::watch::Sender<bool>,
    settled: tokio::sync::watch::Receiver<bool>,
    task: tokio::task::JoinHandle<()>,
}

impl std::fmt::Debug for Dark {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Dark")
            .field("stopped", &*self.stop.borrow())
            .finish_non_exhaustive()
    }
}

impl Dark {
    /// Waits until the first try to darken the ring ended (dark, or said why not), at most `wait`. `true` when it did.
    /// A caller holds first and then sends: the dark came about 20 s into the dev.1109 transfer when the install
    /// started beside the holder (coordinator, 2026-12-05).
    pub async fn settled(&mut self, wait: std::time::Duration) -> bool {
        tokio::time::timeout(wait, self.settled.wait_for(|settled| *settled))
            .await
            .is_ok_and(|seen| seen.is_ok())
    }

    /// Puts the ring back as it was, and returns once that was said.
    pub async fn put_back(self) {
        let _ = self.stop.send(true);
        let _ = self.task.await;
    }
}

/// Darkens the LED ring of the board at `address` and keeps it dark, again after the board restarts, until
/// [`Dark::put_back`]. Each step is said through `say`. It needs no pin: it only takes the ring's application layer,
/// which the board gives back when the session ends, and a board session runs it beside its own pinned commands
/// (a repin itself, a slot install that changes nothing of the key). The session signs with the PC's identity.
///
/// # Errors
///
/// The address does not parse, there is no identity, or the address is turned off in Atlas.
pub fn hold_dark(
    env: &Env,
    address: &str,
    say: impl Fn(String) + Send + Sync + 'static,
) -> Result<Dark, String> {
    let address = parse_address(address)?;
    atlas_session::check_address(&address).map_err(|error| error.to_string())?;
    let path = env
        .identity_default
        .clone()
        .ok_or_else(|| "no identity file".to_owned())?;
    let key = identity::load_or_create(&path)?.secret;
    let sessions = atlas_session::Sessions::with_identity(env.pause.clone(), key);
    let handle = sessions
        .handle(&address)
        .ok_or_else(|| "this address is turned off in Atlas".to_owned())?;
    let (stop, stopped) = tokio::sync::watch::channel(false);
    let (settled_tx, settled) = tokio::sync::watch::channel(false);
    let task = tokio::spawn(atlas_actions::leds::hold_dark(
        handle, stopped, settled_tx, say,
    ));
    Ok(Dark {
        _sessions: sessions,
        stop,
        settled,
        task,
    })
}

/// Where the state of the tool goes when `--state` is not given: `$XDG_DATA_HOME/atlas-next`,
/// else `~/.local/share/atlas-next`. `None` when neither variable names a directory.
#[must_use]
pub fn default_state_dir(xdg: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let base = match xdg.filter(|value| !value.is_empty()) {
        Some(xdg) => PathBuf::from(xdg),
        None => PathBuf::from(home.filter(|value| !value.is_empty())?).join(".local/share"),
    };
    Some(base.join("atlas-next"))
}
