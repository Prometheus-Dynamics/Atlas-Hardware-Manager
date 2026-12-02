//! Both rounds on one device: find it, send the second stage, wait out the
//! reset, then serve the boot files.

use std::time::Duration;

use std::str::FromStr;

use atlas_usb::{
    Expect, OpenOptions, Opened, Outcome, Party, PortPath, Reason, Refused, TimedOut, UsbBus,
    UsbId, UsbIo, at_port, observe_stop, open_expected,
};

use crate::protocol::{BootEvent, FileServerOutcome, file_server, second_stage};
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

/// Boots the device on port `location` with the boot files `files`: the second
/// stage, then the file server. Returns how the file server ended. The
/// device resets between the rounds and comes back on the same port, so the
/// second round selects it by its port alone.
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
pub async fn boot_device(
    bus: &dyn UsbBus,
    location: &str,
    expected: UsbId,
    chip: Chip,
    files: &BootFiles,
    settings: &BootSettings,
    on_event: &(dyn Fn(BootEvent) + Send + Sync),
    cancelled: &(dyn Fn() -> bool + Send + Sync),
) -> Result<FileServerOutcome, RpiBootError> {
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

    let Opened { mut io, .. } = open_expected(
        bus,
        &port,
        Expect::Exactly(expected),
        &settings.open,
        settings.appear_timeout,
    )
    .await
    .into_result()
    .map_err(RpiBootError::Stop)?;
    if !wants_second_stage(io.serial_index()) {
        let outcome = file_server(io.as_mut(), files, chip, on_event, cancelled).await;
        return observed_serve(bus, &port, bound, outcome).await;
    }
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

    // The boot ROM resets to run the second stage. Wait until either the old Stage-1 ROM has left
    // the port or the opened device reports a file-server `iSerialNumber` index, so we never
    // re-open a lingering Stage-1 ROM right before it disconnects.
    let mut io = open_file_server(bus, &port, settings, cancelled).await?;
    let outcome = file_server(io.as_mut(), files, chip, on_event, cancelled).await;
    observed_serve(bus, &port, bound, outcome).await
}

/// Poll interval while waiting for a lingering Stage-1 boot ROM to disconnect after accepting the
/// second stage.
const RE_ENUMERATE_POLL: Duration = Duration::from_millis(100);

/// Opens the Stage-2 file server on `port` after `second_stage()` returned, without re-opening a
/// lingering Stage-1 boot ROM (`iSerialNumber` 0 or 3) that has not yet disconnected.
async fn open_file_server(
    bus: &dyn UsbBus,
    port: &PortPath,
    settings: &BootSettings,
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
        let Opened { io, .. } =
            open_expected(bus, port, Expect::AnyIdentity, &settings.open, remaining)
                .await
                .into_result()
                .map_err(RpiBootError::Stop)?;
        if saw_absent || !wants_second_stage(io.serial_index()) {
            return Ok(io);
        }
        drop(io);
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return Err(RpiBootError::Stop(Outcome::TimedOut(TimedOut {
                port: port.clone(),
                phase: "waiting for the second stage to re-enumerate".into(),
                bound: settings.appear_timeout,
                may_have_applied: true,
            })));
        }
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
