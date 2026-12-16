//! Both rounds on one device: find it, send the second stage, wait out the
//! reset, then serve the boot files.

use std::sync::OnceLock;
use std::time::Duration;

use std::str::FromStr;

use atlas_usb::{
    Expect, OpenOptions, Opened, Outcome, Party, PortPath, Reason, Refused, TimedOut, UsbBus,
    UsbId, UsbIo, at_port, observe_stop, open_expected,
};

use crate::protocol::{BootEvent, FileServerOutcome, file_server_with_idle, second_stage};
use crate::{BootFiles, Chip, RpiBootError};

/// How to reach the device in each round.
#[derive(Clone, Debug)]
pub struct BootSettings {
    /// The interface to claim. `None` takes the first with a bulk endpoint.
    pub open: OpenOptions,
    /// How long to wait for the device to appear, in each round.
    pub appear_timeout: Duration,
}

impl Default for BootSettings {
    fn default() -> Self {
        Self {
            open: OpenOptions::default(),
            appear_timeout: Duration::from_secs(30),
        }
    }
}

/// Identity selected before startup. An interactive job may grant one
/// device reset across all of its RAM-only retries.
#[derive(Clone, Copy, Debug)]
pub struct BootIdentity<'a> {
    pub id: UsbId,
    pub serial: Option<&'a str>,
    pub reset_once: Option<&'a OnceLock<()>>,
}

impl From<UsbId> for BootIdentity<'_> {
    fn from(id: UsbId) -> Self {
        Self {
            id,
            serial: None,
            reset_once: None,
        }
    }
}

impl BootIdentity<'_> {
    fn check(&self, port: &PortPath, io: &dyn UsbIo) -> Result<(), RpiBootError> {
        if let Some(serial) = self.serial
            && io.serial() != Some(serial)
        {
            return Err(RpiBootError::Stop(Outcome::Refused(Refused {
                by: Party::Host,
                reason: Reason::Message(format!(
                    "USB {port} reports serial {}. Expected {serial}. Check the selected board.",
                    io.serial().unwrap_or("(missing)")
                )),
            })));
        }
        Ok(())
    }

    async fn recover(
        &self,
        port: &PortPath,
        io: Box<dyn UsbIo>,
        on_event: &(dyn Fn(BootEvent) + Send + Sync),
    ) {
        // Only the still-open, serial-checked boot device can be reset. A missing
        // descriptor grants no permission to poke a sibling or its parent hub.
        if self
            .serial
            .is_some_and(|s| !s.is_empty() && io.serial() == Some(s))
            && self.reset_once.is_some_and(|once| once.set(()).is_ok())
        {
            let what = match io.reset().await {
                Ok(()) => {
                    format!("Requested a USB reset on {port}. Waiting for the board to reconnect.")
                }
                Err(error) => format!(
                    "USB reset on {port} was unavailable ({error}). Waiting for the board to reconnect."
                ),
            };
            on_event(BootEvent::Retried { what });
        }
    }
}

/// Boots the device on port `location` with the boot files `files`: the second
/// stage, then the file server. Returns how the file server ended. The
/// device resets between the rounds and comes back on the same port, so the
/// second round checks its id, serial when available, and file server role.
///
/// Which round the device wants is read from its device descriptor's
/// `iSerialNumber` index, as `rpiboot` (usbboot faf4fb9d, `main()`) decides it:
/// 0 or 3 is a boot ROM, which gets the second stage; any other index is a
/// bootloader already running its file server, which is served at once. A
/// BCM2712 put into USB boot by its EEPROM (the one-shot, or the button on a
/// board with a bootloader) comes up as the file server, index 4: it never
/// asks for the second stage.
///
/// Round one needs `expected` on the port: another identity there is refused
/// and nothing is sent. Missing second-stage files are reported before the
/// device is touched. `cancelled` is checked between steps and before every
/// file request. A bus stop is [`RpiBootError::Stop`], with what was observed.
#[allow(clippy::too_many_arguments)]
pub async fn boot_device<'a>(
    bus: &dyn UsbBus,
    location: &str,
    expected: impl Into<BootIdentity<'a>>,
    chip: Chip,
    files: &BootFiles,
    settings: &BootSettings,
    on_event: &(dyn Fn(BootEvent) + Send + Sync),
    cancelled: &(dyn Fn() -> bool + Send + Sync),
) -> Result<FileServerOutcome, RpiBootError> {
    let identity = expected.into();
    let expected = identity.id;
    let port = PortPath::from_str(location).map_err(|error| {
        RpiBootError::Stop(Outcome::Refused(Refused {
            by: Party::Host,
            reason: Reason::Message(error.to_string()),
        }))
    })?;
    let bootcode = files.second_stage(chip)?;
    if cancelled() {
        return Err(RpiBootError::Cancelled);
    }
    on_event(BootEvent::WaitingForDevice);
    let bound = settings.open.timeouts.bulk;

    let Opened { mut io, device } = open_expected(
        bus,
        &port,
        Expect::Exactly(expected),
        &settings.open,
        settings.appear_timeout,
    )
    .await
    .into_result()
    .map_err(RpiBootError::Stop)?;
    let identity = BootIdentity {
        serial: identity.serial.or(device.serial.as_deref()),
        ..identity
    };
    identity.check(&port, io.as_ref())?;
    if wants_second_stage(io.serial_index()) {
        observed(
            bus,
            &port,
            expected,
            "the second stage",
            bound,
            second_stage(io.as_mut(), &bootcode).await,
        )
        .await?;
        drop(io);
        on_event(BootEvent::SecondStage {
            chip,
            bytes: bootcode.len(),
        });
        io = open_file_server(bus, &port, identity, settings, on_event, cancelled).await?;
    }
    let idle = identity.reset_once.map(|_| settings.appear_timeout);
    let outcome = file_server_with_idle(io.as_mut(), files, chip, on_event, cancelled, idle).await;
    if matches!(&outcome, Err(RpiBootError::Stalled)) && !cancelled() {
        identity.recover(&port, io, on_event).await;
    }
    observed_serve(bus, &port, bound, outcome).await
}

/// Poll interval while waiting for a lingering Stage-1 boot ROM to disconnect after accepting the
/// second stage.
const RE_ENUMERATE_POLL: Duration = Duration::from_millis(100);

/// Open only the selected boot device and never serve files to a lingering
/// or returning Stage-1 boot ROM (`iSerialNumber` 0 or 3).
async fn open_file_server(
    bus: &dyn UsbBus,
    port: &PortPath,
    identity: BootIdentity<'_>,
    settings: &BootSettings,
    on_event: &(dyn Fn(BootEvent) + Send + Sync),
    cancelled: &(dyn Fn() -> bool + Send + Sync),
) -> Result<Box<dyn UsbIo>, RpiBootError> {
    let deadline = tokio::time::Instant::now() + settings.appear_timeout;
    let mut saw_absent = false;
    loop {
        if cancelled() {
            return Err(RpiBootError::Cancelled);
        }
        if matches!(at_port(bus, port).await, Ok(None)) {
            saw_absent = true;
        }
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        let Opened { io, .. } = open_expected(
            bus,
            port,
            Expect::Exactly(identity.id),
            &settings.open,
            remaining,
        )
        .await
        .into_result()
        .map_err(RpiBootError::Stop)?;
        identity.check(port, io.as_ref())?;
        if !wants_second_stage(io.serial_index()) {
            return Ok(io);
        }
        // A ROM that disappeared and came back needs the RAM loader again.
        // A ROM that never went away gets one targeted reset at the deadline.
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if saw_absent {
            return Err(RpiBootError::Protocol(format!(
                "The boot ROM returned on USB {port}. Retrying startup."
            )));
        }
        if remaining.is_zero() {
            if !cancelled() {
                identity.recover(port, io, on_event).await;
            }
            return Err(RpiBootError::Stop(Outcome::TimedOut(TimedOut {
                port: port.clone(),
                phase: "waiting for the second stage to re-enumerate".into(),
                bound: settings.appear_timeout,
                may_have_applied: true,
            })));
        }
        drop(io);
        tokio::time::sleep(RE_ENUMERATE_POLL.min(remaining)).await;
    }
}

/// Whether a device with this `iSerialNumber` index is a boot ROM waiting for
/// its second stage. `rpiboot` sends the second stage for 0 and 3 and serves
/// files to every other index.
pub(crate) fn wants_second_stage(serial_index: u8) -> bool {
    matches!(serial_index, 0 | 3)
}

/// A USB error inside a round becomes the stop the bus shows on the port.
async fn observed<T>(
    bus: &dyn UsbBus,
    port: &PortPath,
    expected: UsbId,
    step: &str,
    bound: std::time::Duration,
    result: Result<T, RpiBootError>,
) -> Result<T, RpiBootError> {
    match result {
        Ok(value) => Ok(value),
        Err(RpiBootError::Usb(error)) => Err(RpiBootError::Stop(
            observe_stop(
                bus,
                port,
                Expect::Exactly(expected),
                step,
                bound,
                true,
                error,
            )
            .await,
        )),
        Err(other) => Err(other),
    }
}

async fn observed_serve(
    bus: &dyn UsbBus,
    port: &PortPath,
    bound: std::time::Duration,
    result: Result<FileServerOutcome, RpiBootError>,
) -> Result<FileServerOutcome, RpiBootError> {
    match result {
        Err(RpiBootError::Usb(error)) => Err(RpiBootError::Stop(
            observe_stop(
                bus,
                port,
                Expect::AnyIdentity,
                "serving the boot files",
                bound,
                true,
                error,
            )
            .await,
        )),
        other => other,
    }
}
