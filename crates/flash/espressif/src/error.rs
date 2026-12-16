use thiserror::Error;

/// The standard guidance shown when automatic USB-Serial-JTAG/UART download-mode sync fails.
pub const MANUAL_BOOT_HINT: &str =
    "Hold BOOT, tap RESET, release BOOT, then retry (or stop retrying manually).";

/// Errors returned by [`crate`] operations.
#[derive(Debug, Error)]
pub enum EspError {
    /// No matching serial port was found.
    #[error("no allowed USB-serial device found: {0}")]
    NoPort(String),

    /// More than one matching serial port was found and no selector disambiguated them.
    #[error("multiple allowed USB-serial devices found ({0}); pass --port or --serial")]
    AmbiguousPort(String),

    /// The requested port is not allowed by the active USB filter.
    #[error("refused serial port {port}: {reason}")]
    PortNotAllowed { port: String, reason: String },

    /// An allowlist specification or CLI argument could not be parsed.
    #[error("invalid argument: {0}")]
    InvalidArg(String),

    /// A `gaia.flash-manifest` file or referenced image failed validation.
    #[error("invalid flash manifest: {0}")]
    Manifest(String),

    /// The image's declared chip does not match the target chip.
    #[error("chip mismatch: image is built for {image_chip}, target is {target_chip}")]
    ChipMismatch {
        image_chip: String,
        target_chip: String,
    },

    /// `espflash` could not be found on `PATH`.
    #[error("espflash binary `{program}` not found: {detail}")]
    ToolMissing { program: String, detail: String },

    /// Failed to enter download mode / sync with the ROM bootloader (retryable; may need BOOT+RESET).
    #[error("could not sync with ROM bootloader: {detail}. {hint}")]
    SyncFailed { detail: String, hint: &'static str },

    /// `espflash` exited with a non-zero status.
    #[error("espflash {step} failed (exit {code:?}): {detail}")]
    CommandFailed {
        step: String,
        code: Option<i32>,
        detail: String,
    },

    /// Could not parse expected fields from `espflash` output.
    #[error("could not parse espflash output: {0}")]
    ParseOutput(String),

    /// Host I/O error (sysfs, file read, or serial port read).
    #[error("I/O error: {0}")]
    Io(String),

    /// Operation is not supported on this platform.
    #[error("unsupported on this platform: {0}")]
    Unsupported(String),
}

impl EspError {
    /// Whether this failure can change on its own or with a manual BOOT+RESET press and should
    /// follow Atlas's retry rule rather than stopping permanently as a refusal.
    #[must_use]
    pub const fn is_retryable(&self) -> bool {
        matches!(self, Self::SyncFailed { .. } | Self::NoPort(_))
    }

    /// Whether the error indicates the device may need manual download-mode entry.
    #[must_use]
    pub const fn needs_manual_boot(&self) -> bool {
        matches!(self, Self::SyncFailed { .. })
    }
}
