//! Subprocess `espflash` wrapper behind an injectable [`EspflashRunner`] trait.
//!
//! Every invocation passes `--port <port>`, `--non-interactive`, and `--skip-update-check` so
//! `espflash` never auto-scans unrelated host ports, never prompts, and never checks the network.

use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::EspError;
use crate::error::MANUAL_BOOT_HINT;
use crate::image_check::PARTITION_TABLE_OFFSET;
use crate::partitions::{self, SettingsPlan, TABLE_BYTES};
use crate::port::SerialPortInfo;

/// RAII temporary directory for reading a board's partition table and staging split image parts
/// without adding a runtime dependency on `tempfile`.
struct ScratchDir(PathBuf);

impl ScratchDir {
    fn new() -> Result<Self, EspError> {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("atlas-esp-{}-{id}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|err| {
            EspError::Io(format!("creating scratch dir {}: {err}", dir.display()))
        })?;
        Ok(Self(dir))
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Default serial baud rate for UART and USB-Serial-JTAG (flashing, recovery and probing).
pub const DEFAULT_BAUD: u32 = 115_200;

/// The baud a board behind a USB-to-UART bridge (a WCH CH343, a Silicon Labs CP210x, an FTDI: any port that is not
/// the chip's own USB, [`crate::port::ESPRESSIF_VID`]) is flashed at when no baud is asked for. espflash connects at
/// [`DEFAULT_BAUD`] and asks the loader to change to this one. At the default, the bench's ESP32-P4 behind a CH343
/// took 52 s to write a 2.3 MB image, its USB-Serial-JTAG boards about 5 s (the first MCU bench run, 2026-12-05).
/// The chip's own USB port is not a UART, so its baud changes nothing and none is asked for.
pub const BRIDGE_BAUD: u32 = 921_600;

/// espflash's name for the command that changes the loader's baud: its error names it when the loader refuses
/// the change or does not answer it ("Error while running ChangeBaudrate command", "Timeout while running
/// ChangeBaudrate command"; espflash 4.7 `CommandType::ChangeBaudrate`).
const CHANGE_BAUD_COMMAND: &str = "ChangeBaudrate";

/// Reset action performed before connecting to the ROM bootloader (`espflash --before`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ResetBefore {
    #[default]
    DefaultReset,
    UsbReset,
    NoReset,
    NoResetNoSync,
}

impl ResetBefore {
    /// CLI token passed to `espflash --before`.
    #[must_use]
    pub const fn as_flag(self) -> &'static str {
        match self {
            Self::DefaultReset => "default-reset",
            Self::UsbReset => "usb-reset",
            Self::NoReset => "no-reset",
            Self::NoResetNoSync => "no-reset-no-sync",
        }
    }

    /// Parses a CLI flag string.
    pub fn parse(text: &str) -> Result<Self, EspError> {
        match text.trim() {
            "default-reset" => Ok(Self::DefaultReset),
            "usb-reset" => Ok(Self::UsbReset),
            "no-reset" => Ok(Self::NoReset),
            "no-reset-no-sync" => Ok(Self::NoResetNoSync),
            other => Err(EspError::InvalidArg(format!(
                "unknown --before value {other:?} (expected default-reset, usb-reset, no-reset, or no-reset-no-sync)"
            ))),
        }
    }
}

/// Reset action performed after flashing or probing (`espflash --after`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ResetAfter {
    #[default]
    HardReset,
    NoReset,
    NoResetNoStub,
    WatchdogReset,
}

impl ResetAfter {
    /// CLI token passed to `espflash --after`.
    #[must_use]
    pub const fn as_flag(self) -> &'static str {
        match self {
            Self::HardReset => "hard-reset",
            Self::NoReset => "no-reset",
            Self::NoResetNoStub => "no-reset-no-stub",
            Self::WatchdogReset => "watchdog-reset",
        }
    }

    /// Parses a CLI flag string.
    pub fn parse(text: &str) -> Result<Self, EspError> {
        match text.trim() {
            "hard-reset" => Ok(Self::HardReset),
            "no-reset" => Ok(Self::NoReset),
            "no-reset-no-stub" => Ok(Self::NoResetNoStub),
            "watchdog-reset" => Ok(Self::WatchdogReset),
            other => Err(EspError::InvalidArg(format!(
                "unknown --after value {other:?} (expected hard-reset, no-reset, no-reset-no-stub, or watchdog-reset)"
            ))),
        }
    }
}

/// Captured output of one `espflash` invocation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandOutput {
    pub status_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl CommandOutput {
    /// Whether the command exited with code 0.
    #[must_use]
    pub const fn success(&self) -> bool {
        matches!(self.status_code, Some(0))
    }

    /// Combined non-empty stdout + stderr for diagnostics and parsing.
    #[must_use]
    pub fn combined(&self) -> String {
        match (self.stdout.trim().is_empty(), self.stderr.trim().is_empty()) {
            (true, true) => String::new(),
            (false, true) => self.stdout.trim().to_owned(),
            (true, false) => self.stderr.trim().to_owned(),
            (false, false) => format!("{}\n{}", self.stdout.trim(), self.stderr.trim()),
        }
    }
}

/// Executes `espflash` commands. Real code uses [`SubprocessRunner`]; tests inject fakes.
pub trait EspflashRunner: Send + Sync + fmt::Debug {
    fn run(&self, args: &[String]) -> Result<CommandOutput, EspError>;
}

/// Runs the external `espflash` binary via [`std::process::Command`].
#[derive(Clone, Debug)]
pub struct SubprocessRunner {
    program: PathBuf,
}

impl Default for SubprocessRunner {
    fn default() -> Self {
        Self::new()
    }
}

impl SubprocessRunner {
    /// Looks up `espflash` on `PATH`, falling back to `$HOME/.cargo/bin/espflash` when launched
    /// from a desktop environment that does not inherit the user's interactive shell `PATH`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            program: resolve_espflash_program(),
        }
    }

    /// Runs a specific `espflash` executable path.
    #[must_use]
    pub fn with_program(program: PathBuf) -> Self {
        Self { program }
    }

    /// Resolved executable path used by this runner.
    #[must_use]
    pub fn program(&self) -> &Path {
        &self.program
    }
}

fn resolve_espflash_program() -> PathBuf {
    let exe = if cfg!(windows) {
        "espflash.exe"
    } else {
        "espflash"
    };
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            let candidate = dir.join(exe);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    if let Some(home) = home {
        let cargo_bin = PathBuf::from(home).join(".cargo").join("bin").join(exe);
        if cargo_bin.is_file() {
            return cargo_bin;
        }
    }
    PathBuf::from(exe)
}

impl EspflashRunner for SubprocessRunner {
    fn run(&self, args: &[String]) -> Result<CommandOutput, EspError> {
        let output = Command::new(&self.program)
            .args(args)
            .output()
            .map_err(|err| {
                if err.kind() == std::io::ErrorKind::NotFound {
                    EspError::ToolMissing {
                        program: self.program.display().to_string(),
                        detail: err.to_string(),
                    }
                } else {
                    EspError::Io(format!("spawning {}: {err}", self.program.display()))
                }
            })?;
        Ok(CommandOutput {
            status_code: output.status.code(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }
}

/// Information reported by the ROM loader via `espflash board-info`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardInfo {
    pub chip: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crystal_freq: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flash_size: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub features: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mac: Option<String>,
}

/// Options for flashing or recovering an image.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FlashOptions {
    pub baud: Option<u32>,
    pub before: ResetBefore,
    pub after: ResetAfter,
}

impl FlashOptions {
    /// These options for `port`: a port behind a USB-to-UART bridge is flashed at [`BRIDGE_BAUD`] unless a baud
    /// was asked for; the chip's own USB keeps what was asked.
    #[must_use]
    pub fn for_port(mut self, port: &SerialPortInfo) -> Self {
        if self.baud.is_none() && port.vid != crate::port::ESPRESSIF_VID {
            self.baud = Some(BRIDGE_BAUD);
        }
        self
    }
}

/// Runs `args`; when they ask a baud above [`DEFAULT_BAUD`] and espflash says the loader refused the change
/// ([`CHANGE_BAUD_COMMAND`]), runs them again at the default. Answers the output and the arguments that gave it,
/// with the refusal said first in the output when there was one.
fn run_with_baud_fallback(
    runner: &dyn EspflashRunner,
    args: Vec<String>,
) -> Result<(CommandOutput, Vec<String>), EspError> {
    let out = runner.run(&args)?;
    let asked = args
        .iter()
        .position(|arg| arg == "--baud")
        .and_then(|at| Some((at, args.get(at + 1)?.parse::<u32>().ok()?)));
    match asked {
        Some((at, baud))
            if !out.success()
                && baud > DEFAULT_BAUD
                && out.combined().contains(CHANGE_BAUD_COMMAND) =>
        {
            let mut again = args;
            again.drain(at..=at + 1);
            let mut retried = runner.run(&again)?;
            retried.stdout = format!(
                "the loader refused {baud} baud ({}); written at {DEFAULT_BAUD} baud\n{}",
                out.combined()
                    .lines()
                    .find(|line| line.contains(CHANGE_BAUD_COMMAND))
                    .unwrap_or("")
                    .trim(),
                retried.stdout
            );
            Ok((retried, again))
        }
        _ => Ok((out, args)),
    }
}

/// Outcome of a completed `write-bin` flash run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlashOutcome {
    pub port: PathBuf,
    pub chip: String,
    pub offset_hex: String,
    pub image: PathBuf,
    pub command_args: Vec<String>,
    pub output: String,
    /// Summary of what the flash did to the board's NVS settings when flashing a merged image.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<String>,
}

/// Outcome of a completed recovery run (`erase-flash` + full `write-bin`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoverOutcome {
    pub port: PathBuf,
    pub chip: String,
    pub offset_hex: String,
    pub image: PathBuf,
    pub erase_output: String,
    pub flash_output: String,
}

/// Checks that `espflash` is runnable and returns its trimmed `--version` string.
pub fn check_espflash_version(runner: &dyn EspflashRunner) -> Result<String, EspError> {
    let args = vec!["--version".to_owned()];
    let out = runner.run(&args)?;
    if !out.success() {
        return Err(EspError::CommandFailed {
            step: "--version".into(),
            code: out.status_code,
            detail: out.combined(),
        });
    }
    let version = out.combined();
    if version.is_empty() {
        return Err(EspError::ParseOutput(
            "espflash --version returned empty output".into(),
        ));
    }
    Ok(version)
}

/// Heuristic detecting download-mode / ROM-sync failures that can be resolved by retrying or
/// manually holding BOOT and tapping RESET.
#[must_use]
pub fn detect_manual_boot_needed(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "failed to connect",
        "wrong boot mode",
        "timed out waiting for packet header",
        "no serial data received",
        "failed to enter download mode",
        "unable to connect",
        "serial port timed out",
        "timeout",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

fn validate_chip_name(chip: &str) -> Result<String, EspError> {
    let trimmed = chip.trim().to_ascii_lowercase();
    if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(EspError::InvalidArg(format!(
            "invalid chip identifier {chip:?}"
        )));
    }
    Ok(trimmed)
}

fn map_command_error(step: &str, out: &CommandOutput) -> EspError {
    let detail = out.combined();
    if detect_manual_boot_needed(&detail) {
        EspError::SyncFailed {
            detail,
            hint: MANUAL_BOOT_HINT,
        }
    } else {
        EspError::CommandFailed {
            step: step.to_owned(),
            code: out.status_code,
            detail,
        }
    }
}

/// Parses key/value lines printed by `espflash board-info`.
pub fn parse_board_info(output: &str) -> Result<BoardInfo, EspError> {
    let mut chip: Option<String> = None;
    let mut revision: Option<String> = None;
    let mut crystal_freq: Option<String> = None;
    let mut flash_size: Option<String> = None;
    let mut features: Option<String> = None;
    let mut mac: Option<String> = None;

    for raw_line in output.lines() {
        let line = raw_line.trim();
        let Some((key, val)) = line.split_once(':') else {
            continue;
        };
        let key_lower = key.trim().to_ascii_lowercase();
        let val = val.trim();
        if val.is_empty() {
            continue;
        }
        match key_lower.as_str() {
            "chip type" => {
                if let Some((c, rev_part)) = val.split_once('(') {
                    chip = Some(c.trim().to_ascii_lowercase());
                    let rev = rev_part
                        .trim_end_matches(')')
                        .trim()
                        .strip_prefix("revision")
                        .map(str::trim)
                        .unwrap_or(rev_part.trim_end_matches(')').trim());
                    if !rev.is_empty() {
                        revision = Some(rev.to_owned());
                    }
                } else {
                    chip = Some(val.to_ascii_lowercase());
                }
            }
            "crystal frequency" => crystal_freq = Some(val.to_owned()),
            "flash size" => flash_size = Some(val.to_owned()),
            "features" => features = Some(val.to_owned()),
            "mac address" => mac = Some(val.to_ascii_lowercase()),
            _ => {}
        }
    }

    let chip = chip.ok_or_else(|| {
        EspError::ParseOutput(format!(
            "missing `Chip type:` line in espflash board-info output: {output:?}"
        ))
    })?;
    Ok(BoardInfo {
        chip,
        revision,
        crystal_freq,
        flash_size,
        features,
        mac,
    })
}

/// Queries the ROM bootloader via `espflash board-info` on an already-allowlisted port.
pub fn probe_board(
    runner: &dyn EspflashRunner,
    port: &SerialPortInfo,
    chip_hint: Option<&str>,
    opts: &FlashOptions,
) -> Result<BoardInfo, EspError> {
    let mut args = vec![
        "board-info".to_owned(),
        "--port".to_owned(),
        port.path.display().to_string(),
        "--before".to_owned(),
        opts.before.as_flag().to_owned(),
        "--after".to_owned(),
        opts.after.as_flag().to_owned(),
        "--non-interactive".to_owned(),
        "--skip-update-check".to_owned(),
    ];
    if let Some(chip) = chip_hint {
        args.push("--chip".to_owned());
        args.push(validate_chip_name(chip)?);
    }
    if let Some(baud) = opts.baud {
        args.push("--baud".to_owned());
        args.push(baud.to_string());
    }
    let out = runner.run(&args)?;
    if !out.success() {
        // TinyUSB CDC-NCM / USB-OTG ports (`0x303a:0x4001`) can refuse DTR/RTS `default-reset`
        // with an I/O error; fall back to `usb-reset` automatically before failing.
        let combined_lo = out.combined().to_ascii_lowercase();
        if opts.before == ResetBefore::DefaultReset
            && port.vid == crate::port::ESPRESSIF_VID
            && (port.pid == 0x4001 || combined_lo.contains("i/o error"))
        {
            let mut retry_args = args.clone();
            if let Some(pos) = retry_args.iter().position(|a| a == "--before")
                && let Some(val) = retry_args.get_mut(pos + 1)
            {
                *val = ResetBefore::UsbReset.as_flag().to_owned();
                if let Ok(retry_out) = runner.run(&retry_args)
                    && retry_out.success()
                {
                    return parse_board_info(&retry_out.combined());
                }
            }
        }
        return Err(map_command_error("board-info", &out));
    }
    parse_board_info(&out.combined())
}

/// Builds the exact `espflash read-flash` argv for reading a flash region (such as the partition
/// table at `0x8000`) into `out_path`.
pub fn build_read_flash_args(
    port: &SerialPortInfo,
    chip: &str,
    offset: u32,
    size: u32,
    out_path: &Path,
    opts: &FlashOptions,
) -> Result<Vec<String>, EspError> {
    let chip = validate_chip_name(chip)?;
    let mut args = vec![
        "read-flash".to_owned(),
        "--port".to_owned(),
        port.path.display().to_string(),
        "--chip".to_owned(),
        chip,
        "--before".to_owned(),
        opts.before.as_flag().to_owned(),
        "--after".to_owned(),
        opts.after.as_flag().to_owned(),
        "--non-interactive".to_owned(),
        "--skip-update-check".to_owned(),
    ];
    if let Some(baud) = opts.baud {
        args.push("--baud".to_owned());
        args.push(baud.to_string());
    }
    args.push(format!("0x{offset:x}"));
    args.push(format!("0x{size:x}"));
    args.push(out_path.display().to_string());
    Ok(args)
}

/// Builds the exact `espflash write-bin` argv (used for both execution and `--dry-run` preview).
pub fn build_write_bin_args(
    port: &SerialPortInfo,
    image_path: &Path,
    chip: &str,
    offset: u32,
    opts: &FlashOptions,
) -> Result<Vec<String>, EspError> {
    let chip = validate_chip_name(chip)?;
    let mut args = vec![
        "write-bin".to_owned(),
        "--port".to_owned(),
        port.path.display().to_string(),
        "--chip".to_owned(),
        chip,
        "--before".to_owned(),
        opts.before.as_flag().to_owned(),
        "--after".to_owned(),
        opts.after.as_flag().to_owned(),
        "--non-interactive".to_owned(),
        "--skip-update-check".to_owned(),
    ];
    if let Some(baud) = opts.baud {
        args.push("--baud".to_owned());
        args.push(baud.to_string());
    }
    args.push(format!("0x{offset:x}"));
    args.push(image_path.display().to_string());
    Ok(args)
}

fn write_bin_whole(
    runner: &dyn EspflashRunner,
    port: &SerialPortInfo,
    image_path: &Path,
    norm_chip: &str,
    offset: u32,
    opts: &FlashOptions,
) -> Result<FlashOutcome, EspError> {
    let args = build_write_bin_args(port, image_path, norm_chip, offset, opts)?;
    let (out, args) = run_with_baud_fallback(runner, args)?;
    if !out.success() {
        return Err(map_command_error("write-bin", &out));
    }
    Ok(FlashOutcome {
        port: port.path.clone(),
        chip: norm_chip.to_owned(),
        offset_hex: format!("0x{offset:x}"),
        image: image_path.to_path_buf(),
        command_args: args,
        output: out.combined(),
        settings: None,
    })
}

fn prepend_line(line: &str, body: &str) -> String {
    if body.is_empty() {
        line.to_owned()
    } else {
        format!("{line}\n{body}")
    }
}

/// Flashes a verified binary image at `offset` on an already-allowlisted port.
///
/// When `offset == 0` and the merged image's partition table names a single `nvs` partition, reads
/// the board's current partition table (`0x8000`, `0xc00` bytes) first: if both tables place `nvs`
/// at the same sector-aligned span, writes the image in parts around `nvs` so the board's settings
/// stay intact; otherwise writes the whole image and records why settings were erased.
pub fn flash_bin(
    runner: &dyn EspflashRunner,
    port: &SerialPortInfo,
    image_path: &Path,
    chip: &str,
    offset: u32,
    opts: &FlashOptions,
) -> Result<FlashOutcome, EspError> {
    if !image_path.is_file() {
        return Err(EspError::Io(format!(
            "image file {} does not exist or is not a regular file",
            image_path.display()
        )));
    }
    let norm_chip = validate_chip_name(chip)?;
    if offset != 0 {
        return write_bin_whole(runner, port, image_path, &norm_chip, offset, opts);
    }
    crate::image_check::validate_esp_merged_file(image_path, Some(&norm_chip))?;
    let image_bytes = std::fs::read(image_path)
        .map_err(|err| EspError::Io(format!("reading {}: {err}", image_path.display())))?;
    if partitions::nvs(partitions::image_table(&image_bytes)).is_none() {
        return write_bin_whole(runner, port, image_path, &norm_chip, offset, opts);
    }

    let scratch = ScratchDir::new()?;
    let table_path = scratch.path("board-partitions.bin");
    let read_opts = FlashOptions {
        baud: opts.baud,
        before: opts.before,
        after: ResetAfter::NoReset,
    };
    let table_offset = u32::try_from(PARTITION_TABLE_OFFSET)
        .map_err(|_| EspError::InvalidArg("partition table offset exceeds u32".into()))?;
    let table_len = u32::try_from(TABLE_BYTES)
        .map_err(|_| EspError::InvalidArg("partition table size exceeds u32".into()))?;
    let read_args = build_read_flash_args(
        port,
        &norm_chip,
        table_offset,
        table_len,
        &table_path,
        &read_opts,
    )?;
    let (read_out, read_args) = run_with_baud_fallback(runner, read_args)?;
    let mut active_baud = if read_args.iter().any(|a| a == "--baud") {
        opts.baud
    } else {
        None
    };

    let (board_table, in_bootloader) = if read_out.success() {
        (std::fs::read(&table_path).ok(), true)
    } else if detect_manual_boot_needed(&read_out.combined()) {
        return Err(map_command_error("read-flash", &read_out));
    } else {
        (None, false)
    };

    let plan = partitions::settings_plan(&image_bytes, board_table.as_deref());
    let said = plan.said();
    let follow = follow_on_before(port, opts.before);
    let first_before = if in_bootloader { follow } else { opts.before };

    match plan {
        SettingsPlan::Keep { nvs } => {
            let parts = partitions::parts_around(&image_bytes, nvs);
            let mut outputs = vec![said.clone()];
            let mut last_args = Vec::new();
            for (idx, (part_offset, slice)) in parts.iter().enumerate() {
                let part_path = scratch.path(&format!("part-{idx}.bin"));
                std::fs::write(&part_path, slice).map_err(|err| {
                    EspError::Io(format!("writing {}: {err}", part_path.display()))
                })?;
                let part_opts = FlashOptions {
                    baud: active_baud,
                    before: if idx == 0 { first_before } else { follow },
                    after: if idx + 1 == parts.len() {
                        opts.after
                    } else {
                        ResetAfter::NoReset
                    },
                };
                let args =
                    build_write_bin_args(port, &part_path, &norm_chip, *part_offset, &part_opts)?;
                let (out, args) = run_with_baud_fallback(runner, args)?;
                if !out.success() {
                    return Err(map_command_error("write-bin", &out));
                }
                if !args.iter().any(|a| a == "--baud") {
                    active_baud = None;
                }
                let combined = out.combined();
                if !combined.is_empty() {
                    outputs.push(combined);
                }
                last_args = args;
            }
            Ok(FlashOutcome {
                port: port.path.clone(),
                chip: norm_chip,
                offset_hex: format!("0x{offset:x}"),
                image: image_path.to_path_buf(),
                command_args: last_args,
                output: outputs.join("\n"),
                settings: Some(said),
            })
        }
        SettingsPlan::Erase { .. } => {
            let write_opts = FlashOptions {
                baud: active_baud,
                before: first_before,
                after: opts.after,
            };
            let mut outcome =
                write_bin_whole(runner, port, image_path, &norm_chip, offset, &write_opts)?;
            outcome.output = prepend_line(&said, &outcome.output);
            outcome.settings = Some(said);
            Ok(outcome)
        }
    }
}

/// How a step after the first connects, the chip having been left in its loader (`--after no-reset`) by the one
/// before. On the chip's own USB ([`crate::port::ESPRESSIF_VID`]) it is still there when the port is opened
/// again: `no-reset`. Behind a USB-to-UART bridge, closing and opening the port moves DTR/RTS, which resets the
/// chip out of its loader into its app; so each step is put back in the loader the way the first was (`asked`,
/// normally `default-reset`). Seen on a chip behind a CH343 (1a86:55d3) on 2026-12-09: "could not sync
/// with ROM bootloader … 'NoReset' was selected".
fn follow_on_before(port: &SerialPortInfo, asked: ResetBefore) -> ResetBefore {
    if port.vid == crate::port::ESPRESSIF_VID {
        ResetBefore::NoReset
    } else {
        asked
    }
}

/// Recovers a board by erasing its flash (`--after no-reset`) and writing a full image at `offset`
/// (`--before` as [`follow_on_before`] says: `no-reset` on the chip's own USB, `--after hard-reset`).
pub fn recover_board(
    runner: &dyn EspflashRunner,
    port: &SerialPortInfo,
    image_path: &Path,
    chip: &str,
    offset: u32,
    opts: &FlashOptions,
) -> Result<RecoverOutcome, EspError> {
    if !image_path.is_file() {
        return Err(EspError::Io(format!(
            "image file {} does not exist or is not a regular file",
            image_path.display()
        )));
    }
    let norm_chip = validate_chip_name(chip)?;
    if offset == 0 {
        crate::image_check::validate_esp_merged_file(image_path, Some(&norm_chip))?;
    }
    let mut erase_args = vec![
        "erase-flash".to_owned(),
        "--port".to_owned(),
        port.path.display().to_string(),
        "--chip".to_owned(),
        norm_chip.clone(),
        "--before".to_owned(),
        opts.before.as_flag().to_owned(),
        "--after".to_owned(),
        ResetAfter::NoReset.as_flag().to_owned(),
        "--non-interactive".to_owned(),
        "--skip-update-check".to_owned(),
    ];
    if let Some(baud) = opts.baud {
        erase_args.push("--baud".to_owned());
        erase_args.push(baud.to_string());
    }
    let (erase_out, erase_args) = run_with_baud_fallback(runner, erase_args)?;
    if !erase_out.success() {
        return Err(map_command_error("erase-flash", &erase_out));
    }
    // A loader that refused the baud for the erase is written at the default too.
    let refused = !erase_args.iter().any(|arg| arg == "--baud");

    let write_opts = FlashOptions {
        baud: if refused { None } else { opts.baud },
        before: follow_on_before(port, opts.before),
        after: opts.after,
    };
    let flashed = write_bin_whole(runner, port, image_path, &norm_chip, offset, &write_opts)?;
    Ok(RecoverOutcome {
        port: port.path.clone(),
        chip: norm_chip,
        offset_hex: flashed.offset_hex,
        image: image_path.to_path_buf(),
        erase_output: erase_out.combined(),
        flash_output: flashed.output,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::port::ESPRESSIF_VID;

    #[derive(Debug)]
    struct FakeRunner {
        calls: Mutex<Vec<Vec<String>>>,
        responses: Mutex<Vec<Result<CommandOutput, EspError>>>,
    }

    impl FakeRunner {
        fn with_responses(responses: Vec<Result<CommandOutput, EspError>>) -> Self {
            Self {
                calls: Mutex::new(Vec::new()),
                responses: Mutex::new(responses),
            }
        }

        fn calls(&self) -> Vec<Vec<String>> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl EspflashRunner for FakeRunner {
        fn run(&self, args: &[String]) -> Result<CommandOutput, EspError> {
            self.calls.lock().unwrap().push(args.to_vec());
            self.responses.lock().unwrap().remove(0)
        }
    }

    fn fake_port() -> SerialPortInfo {
        SerialPortInfo {
            path: PathBuf::from("/dev/ttyACM4"),
            vid: ESPRESSIF_VID,
            pid: 0x1001,
            serial: Some("cc:68:c7:15:57:30".into()),
            product: Some("USB JTAG/serial debug unit".into()),
            usb_port: Some("1-3.1".into()),
        }
    }

    #[test]
    fn parses_board_info_lines() {
        let sample = "\
[2026-11-27T00:00:00Z INFO ] Serial port: '/dev/ttyACM4'
[2026-11-27T00:00:00Z INFO ] Connecting...
Chip type:         esp32c5 (revision v1.2)
Crystal frequency: 48 MHz
Flash size:        4MB
Features:          WiFi 6, BT 5, IEEE802.15.4
MAC address:       CC:68:C7:15:57:30
";
        let info = parse_board_info(sample).unwrap();
        assert_eq!(info.chip, "esp32c5");
        assert_eq!(info.revision.as_deref(), Some("v1.2"));
        assert_eq!(info.crystal_freq.as_deref(), Some("48 MHz"));
        assert_eq!(info.flash_size.as_deref(), Some("4MB"));
        assert_eq!(info.mac.as_deref(), Some("cc:68:c7:15:57:30"));
    }

    #[test]
    fn sync_failure_returns_retryable_manual_boot_error() {
        let runner = FakeRunner::with_responses(vec![Ok(CommandOutput {
            status_code: Some(1),
            stdout: String::new(),
            stderr: "Error: Failed to connect to the device: timed out waiting for packet header"
                .into(),
        })]);
        let err = probe_board(&runner, &fake_port(), None, &FlashOptions::default()).unwrap_err();
        assert!(err.is_retryable());
        assert!(err.needs_manual_boot());
        assert!(err.to_string().contains("Hold BOOT"));
    }

    #[test]
    fn recover_runs_erase_no_reset_then_write_bin() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(
            tmp.path(),
            crate::image_check::synthetic_esp_merged("esp32c5", b"fake-merged-image"),
        )
        .unwrap();
        let runner = FakeRunner::with_responses(vec![
            Ok(CommandOutput {
                status_code: Some(0),
                stdout: "Flash erased".into(),
                stderr: String::new(),
            }),
            Ok(CommandOutput {
                status_code: Some(0),
                stdout: "Flashing has completed!".into(),
                stderr: String::new(),
            }),
        ]);
        let outcome = recover_board(
            &runner,
            &fake_port(),
            tmp.path(),
            "esp32c5",
            0x0,
            &FlashOptions {
                baud: Some(460_800),
                before: ResetBefore::UsbReset,
                after: ResetAfter::HardReset,
            },
        )
        .unwrap();
        assert_eq!(outcome.chip, "esp32c5");
        assert_eq!(outcome.offset_hex, "0x0");
        let calls = runner.calls();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0][0], "erase-flash");
        assert!(calls[0].windows(2).any(|w| w == ["--after", "no-reset"]));
        assert!(calls[0].contains(&"--non-interactive".to_owned()));
        assert_eq!(calls[1][0], "write-bin");
        assert!(calls[1].windows(2).any(|w| w == ["--before", "no-reset"]));
        assert!(calls[1].windows(2).any(|w| w == ["--after", "hard-reset"]));
    }

    fn bridge_port() -> SerialPortInfo {
        SerialPortInfo {
            path: PathBuf::from("/dev/ttyACM4"),
            vid: 0x1a86,
            pid: 0x55d3,
            serial: Some("5CF7193675".into()),
            product: Some("USB Single Serial".into()),
            usb_port: Some("1-3.4".into()),
        }
    }

    fn said(code: i32, text: &str) -> Result<CommandOutput, EspError> {
        Ok(CommandOutput {
            status_code: Some(code),
            stdout: String::new(),
            stderr: text.to_owned(),
        })
    }

    fn baud_of(args: &[String]) -> Option<&str> {
        args.windows(2)
            .find(|w| w[0] == "--baud")
            .map(|w| w[1].as_str())
    }

    fn image() -> tempfile::NamedTempFile {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(
            tmp.path(),
            crate::image_check::synthetic_esp_merged("esp32p4", b"fake-merged-image"),
        )
        .unwrap();
        tmp
    }

    /// A port behind a USB-to-UART bridge is flashed at the bridge baud unless a baud was asked; the chip's own
    /// USB is left as asked.
    #[test]
    fn a_bridge_port_is_flashed_at_the_bridge_baud() {
        let none = FlashOptions::default();
        assert_eq!(
            none.clone().for_port(&bridge_port()).baud,
            Some(BRIDGE_BAUD)
        );
        assert_eq!(none.for_port(&fake_port()).baud, None);
        let asked = FlashOptions {
            baud: Some(DEFAULT_BAUD),
            ..FlashOptions::default()
        };
        assert_eq!(asked.for_port(&bridge_port()).baud, Some(DEFAULT_BAUD));
    }

    /// A loader that refuses the faster baud is written at the default, and the output says so first.
    #[test]
    fn a_refused_baud_is_written_again_at_the_default() {
        let tmp = image();
        let runner = FakeRunner::with_responses(vec![
            said(1, "Error:   × Error while running ChangeBaudrate command"),
            said(0, "Flashing has completed!"),
        ]);
        let opts = FlashOptions::default().for_port(&bridge_port());
        let outcome = flash_bin(&runner, &bridge_port(), tmp.path(), "esp32p4", 0, &opts).unwrap();
        let calls = runner.calls();
        assert_eq!(calls.len(), 2);
        assert_eq!(baud_of(&calls[0]), Some("921600"));
        assert_eq!(baud_of(&calls[1]), None);
        assert_eq!(outcome.command_args, calls[1]);
        assert!(
            outcome
                .output
                .starts_with("the loader refused 921600 baud (Error:   × Error while running ChangeBaudrate command); written at 115200 baud"),
            "{}",
            outcome.output
        );
    }

    /// Any other failure at the faster baud is the failure: not run again.
    #[test]
    fn another_failure_at_the_bridge_baud_is_not_run_again() {
        let tmp = image();
        let runner = FakeRunner::with_responses(vec![said(
            1,
            "Error:   × Timeout while running FlashDeflBegin command",
        )]);
        let opts = FlashOptions::default().for_port(&bridge_port());
        let err = flash_bin(&runner, &bridge_port(), tmp.path(), "esp32p4", 0, &opts).unwrap_err();
        assert_eq!(runner.calls().len(), 1);
        assert!(err.to_string().contains("FlashDeflBegin"), "{err}");
        // At the default no baud is asked, so a refusal has nothing to fall back to.
        let runner =
            FakeRunner::with_responses(vec![said(1, "Error while running ChangeBaudrate command")]);
        assert!(
            flash_bin(
                &runner,
                &fake_port(),
                tmp.path(),
                "esp32p4",
                0,
                &FlashOptions::default()
            )
            .is_err()
        );
        assert_eq!(runner.calls().len(), 1);
    }

    /// A recovery whose erase was refused the faster baud writes at the default too.
    #[test]
    fn a_recovery_refused_the_baud_writes_at_the_default() {
        let tmp = image();
        let runner = FakeRunner::with_responses(vec![
            said(1, "Timeout while running ChangeBaudrate command"),
            said(0, "Flash erased"),
            said(0, "Flashing has completed!"),
        ]);
        let opts = FlashOptions::default().for_port(&bridge_port());
        recover_board(&runner, &bridge_port(), tmp.path(), "esp32p4", 0, &opts).unwrap();
        let calls = runner.calls();
        assert_eq!(calls.len(), 3);
        assert_eq!(
            (calls[0][0].as_str(), baud_of(&calls[0])),
            ("erase-flash", Some("921600"))
        );
        assert_eq!(
            (calls[1][0].as_str(), baud_of(&calls[1])),
            ("erase-flash", None)
        );
        assert_eq!(
            (calls[2][0].as_str(), baud_of(&calls[2])),
            ("write-bin", None)
        );
    }

    /// Fake runner that also handles `read-flash` (writing a board partition table to the output
    /// file) and captures the bytes passed to each `write-bin` call before scratch dirs drop.
    #[derive(Debug)]
    struct NvsRunner {
        board_table: Option<Vec<u8>>,
        calls: Mutex<Vec<Vec<String>>>,
        written: Mutex<Vec<(String, Vec<u8>)>>,
        responses: Mutex<Vec<Result<CommandOutput, EspError>>>,
    }

    impl NvsRunner {
        fn new(
            board_table: Option<Vec<u8>>,
            responses: Vec<Result<CommandOutput, EspError>>,
        ) -> Self {
            Self {
                board_table,
                calls: Mutex::new(Vec::new()),
                written: Mutex::new(Vec::new()),
                responses: Mutex::new(responses),
            }
        }
    }

    impl EspflashRunner for NvsRunner {
        fn run(&self, args: &[String]) -> Result<CommandOutput, EspError> {
            self.calls.lock().unwrap().push(args.to_vec());
            let resp = self.responses.lock().unwrap().remove(0)?;
            if args.first().map(String::as_str) == Some("read-flash")
                && resp.success()
                && let (Some(table), Some(out_file)) = (&self.board_table, args.last())
            {
                std::fs::write(out_file, table).unwrap();
            }
            if args.first().map(String::as_str) == Some("write-bin")
                && resp.success()
                && args.len() >= 2
            {
                let offset = args[args.len() - 2].clone();
                let bytes = std::fs::read(&args[args.len() - 1]).unwrap();
                self.written.lock().unwrap().push((offset, bytes));
            }
            Ok(resp)
        }
    }

    fn merged_with_nvs(chip: &str, table: &[u8]) -> (tempfile::NamedTempFile, Vec<u8>) {
        let mut bytes = crate::image_check::synthetic_esp_merged(chip, b"app");
        bytes.resize(0x30000, 0x5A);
        // Mark the NVS region with 0xFF and the app region past 0xf000 with distinct payload.
        bytes[PARTITION_TABLE_OFFSET..PARTITION_TABLE_OFFSET + TABLE_BYTES].copy_from_slice(table);
        bytes[0x9000..0xf000].fill(0xFF);
        bytes[0xf000..0x30000].fill(0xA5);
        let tmp = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(tmp.path(), &bytes).unwrap();
        (tmp, bytes)
    }

    #[test]
    fn nvs_preserving_flash_reads_board_table_and_writes_parts_around_nvs() {
        let ab = partitions::table(&[
            (1, 2, 0x9000, 0x6000),
            (1, 0, 0xf000, 0x2000),
            (0, 0x10, 0x20000, 0x1e0000),
        ]);
        let (tmp, bytes) = merged_with_nvs("esp32s3", &ab);
        let runner = NvsRunner::new(
            Some(ab),
            vec![
                said(0, "Read flash"),
                said(0, "Part 0 written"),
                said(0, "Part 1 written"),
            ],
        );
        let outcome = flash_bin(
            &runner,
            &fake_port(),
            tmp.path(),
            "esp32s3",
            0,
            &FlashOptions::default(),
        )
        .unwrap();

        let calls = runner.calls.lock().unwrap();
        assert_eq!(calls.len(), 3);
        assert_eq!(calls[0][0], "read-flash");
        assert!(calls[0].windows(2).any(|w| w == ["--after", "no-reset"]));
        assert!(calls[0].windows(2).any(|w| w == ["0x8000", "0xc00"]));
        assert_eq!(calls[1][0], "write-bin");
        assert!(calls[1].windows(2).any(|w| w == ["--before", "no-reset"]));
        assert!(calls[1].windows(2).any(|w| w == ["--after", "no-reset"]));
        assert_eq!(calls[2][0], "write-bin");
        assert!(calls[2].windows(2).any(|w| w == ["--before", "no-reset"]));
        assert!(calls[2].windows(2).any(|w| w == ["--after", "hard-reset"]));

        let written = runner.written.lock().unwrap();
        assert_eq!(written.len(), 2);
        assert_eq!(written[0].0, "0x0");
        assert_eq!(written[0].1, bytes[..0x9000]);
        assert_eq!(written[1].0, "0xf000");
        assert_eq!(written[1].1, bytes[0xf000..]);
        assert_eq!(
            outcome.settings.as_deref(),
            Some("settings kept: the board's nvs (0x9000+0x6000) was not written")
        );
        assert!(outcome.output.starts_with("settings kept:"));
    }

    #[test]
    fn moved_nvs_writes_whole_image_and_reports_settings_erased() {
        let img_table = partitions::table(&[(1, 2, 0x9000, 0x6000), (0, 0x10, 0x20000, 0x1e0000)]);
        let old_board_table =
            partitions::table(&[(1, 2, 0x9000, 0x5000), (0, 0x10, 0x10000, 0x100000)]);
        let (tmp, bytes) = merged_with_nvs("esp32s3", &img_table);
        let runner = NvsRunner::new(
            Some(old_board_table),
            vec![said(0, "Read flash"), said(0, "Whole written")],
        );
        let outcome = flash_bin(
            &runner,
            &fake_port(),
            tmp.path(),
            "esp32s3",
            0,
            &FlashOptions::default(),
        )
        .unwrap();

        let calls = runner.calls.lock().unwrap();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0][0], "read-flash");
        assert_eq!(calls[1][0], "write-bin");
        assert!(calls[1].windows(2).any(|w| w == ["--before", "no-reset"]));
        let written = runner.written.lock().unwrap();
        assert_eq!(written.len(), 1);
        assert_eq!(written[0].0, "0x0");
        assert_eq!(written[0].1.len(), bytes.len());
        assert!(
            outcome
                .settings
                .as_deref()
                .is_some_and(|s| s.starts_with("settings erased:") && s.contains("moves it")),
            "{:?}",
            outcome.settings
        );
    }

    #[test]
    fn read_flash_non_sync_failure_falls_back_to_whole_image_and_sync_failure_stops() {
        let ab = partitions::table(&[(1, 2, 0x9000, 0x6000), (0, 0x10, 0x20000, 0x1e0000)]);
        let (tmp, bytes) = merged_with_nvs("esp32p4", &ab);

        // Non-sync failure on read-flash falls back to whole write with original `--before`.
        let runner = NvsRunner::new(
            None,
            vec![said(1, "Error: unsupported stub read"), said(0, "Written")],
        );
        let outcome = flash_bin(
            &runner,
            &fake_port(),
            tmp.path(),
            "esp32p4",
            0,
            &FlashOptions {
                baud: None,
                before: ResetBefore::UsbReset,
                after: ResetAfter::HardReset,
            },
        )
        .unwrap();
        let calls = runner.calls.lock().unwrap();
        assert_eq!(calls.len(), 2);
        assert!(calls[1].windows(2).any(|w| w == ["--before", "usb-reset"]));
        assert_eq!(runner.written.lock().unwrap()[0].1.len(), bytes.len());
        assert!(
            outcome
                .settings
                .as_deref()
                .is_some_and(|s| s.contains("could not be read")),
            "{:?}",
            outcome.settings
        );

        // Sync failure on read-flash returns SyncFailed immediately without writing.
        let sync_runner = NvsRunner::new(
            None,
            vec![said(
                1,
                "Error: Failed to connect: timed out waiting for packet header",
            )],
        );
        let err = flash_bin(
            &sync_runner,
            &fake_port(),
            tmp.path(),
            "esp32p4",
            0,
            &FlashOptions::default(),
        )
        .unwrap_err();
        assert!(err.needs_manual_boot());
        assert_eq!(sync_runner.calls.lock().unwrap().len(), 1);
    }

    #[test]
    fn read_flash_baud_refusal_propagates_to_split_writes() {
        let ab = partitions::table(&[(1, 2, 0x9000, 0x6000), (0, 0x10, 0x20000, 0x1e0000)]);
        let (tmp, _) = merged_with_nvs("esp32p4", &ab);
        let runner = NvsRunner::new(
            Some(ab),
            vec![
                said(1, "Error: Timeout while running ChangeBaudrate command"),
                said(0, "Read flash"),
                said(0, "Part 0 written"),
                said(0, "Part 1 written"),
            ],
        );
        let opts = FlashOptions::default().for_port(&bridge_port());
        flash_bin(&runner, &bridge_port(), tmp.path(), "esp32p4", 0, &opts).unwrap();
        let calls = runner.calls.lock().unwrap();
        assert_eq!(calls.len(), 4);
        assert_eq!(
            (calls[0][0].as_str(), baud_of(&calls[0])),
            ("read-flash", Some("921600"))
        );
        assert_eq!(
            (calls[1][0].as_str(), baud_of(&calls[1])),
            ("read-flash", None)
        );
        assert_eq!(
            (calls[2][0].as_str(), baud_of(&calls[2])),
            ("write-bin", None)
        );
        assert_eq!(
            (calls[3][0].as_str(), baud_of(&calls[3])),
            ("write-bin", None)
        );
    }
    /// A chip behind a CH343 (1a86:55d3): closing and opening the bridge's port resets the chip out of its loader,
    /// so every step after the table read goes back in with the asked reset, never `no-reset` (a bridged chip,
    /// 2026-12-09: "could not sync with ROM bootloader … 'NoReset' was selected").
    #[test]
    fn behind_a_usb_uart_bridge_every_step_resets_into_the_loader() {
        let ab = partitions::table(&[
            (1, 2, 0x9000, 0x6000),
            (1, 0, 0xf000, 0x2000),
            (0, 0x10, 0x20000, 0x1e0000),
        ]);
        let (tmp, _) = merged_with_nvs("esp32p4", &ab);
        let runner = NvsRunner::new(
            Some(ab),
            vec![
                said(0, "Read flash"),
                said(0, "Part 0 written"),
                said(0, "Part 1 written"),
            ],
        );
        let port = bridge_port();
        let outcome = flash_bin(
            &runner,
            &port,
            tmp.path(),
            "esp32p4",
            0,
            &FlashOptions::default().for_port(&port),
        )
        .unwrap();
        let calls = runner.calls.lock().unwrap();
        assert_eq!(calls.len(), 3);
        for call in calls.iter() {
            assert!(
                call.windows(2).any(|w| w == ["--before", "default-reset"]),
                "{call:?}"
            );
        }
        assert!(calls[2].windows(2).any(|w| w == ["--after", "hard-reset"]));
        assert_eq!(
            outcome.settings.as_deref(),
            Some("settings kept: the board's nvs (0x9000+0x6000) was not written")
        );

        // Recovery's write after its erase, the same.
        let tmp = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(
            tmp.path(),
            crate::image_check::synthetic_esp_merged("esp32p4", b"app"),
        )
        .unwrap();
        let runner = FakeRunner::with_responses(vec![
            said(0, "Flash erased"),
            said(0, "Flashing has completed!"),
        ]);
        recover_board(
            &runner,
            &port,
            tmp.path(),
            "esp32p4",
            0,
            &FlashOptions::default().for_port(&port),
        )
        .unwrap();
        let calls = runner.calls();
        assert!(
            calls[1]
                .windows(2)
                .any(|w| w == ["--before", "default-reset"]),
            "{:?}",
            calls[1]
        );
    }
}
