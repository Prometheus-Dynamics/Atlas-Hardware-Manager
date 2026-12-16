//! The real bus, on nusb. The same code runs on Linux, Windows and macOS;
//! where an operating system differs, the difference is a runtime check on
//! the error it reports, not a separate code path.

use std::collections::HashMap;
use std::pin::Pin;
use std::task::{Context, Poll};

use async_trait::async_trait;
use futures_core::Stream;
use nusb::descriptors::{TransferType, language_id};
use nusb::hotplug::HotplugWatch;
use nusb::transfer::{
    Buffer, Bulk, ControlIn, ControlOut, ControlType, Direction, In, Out, Recipient, TransferError,
};
use nusb::{Device, DeviceId, DeviceInfo, Endpoint, ErrorKind, GetDescriptorError, Interface};

use std::sync::Arc;
use std::time::Duration;

use crate::bus::UsbBus;
use crate::gauge::{Gauges, Kind, Tracked};
use crate::hotplug::HotplugEvent;
use crate::link::LinkOptions;
use crate::{
    BulkRead, BulkWrite, DeviceSummary, EndpointKind, EndpointSummary, InterfaceSummary,
    OpenOptions, PortPath, Timeouts, UsbError, UsbId, UsbIo,
};
use std::str::FromStr;

/// The USB bus of this machine.
#[derive(Clone, Debug)]
pub struct NusbBus {
    gauges: Gauges,
}

impl NusbBus {
    /// A bus counted in [`Gauges::global`].
    pub fn new() -> Self {
        Self::with_gauges(Gauges::global())
    }

    /// A bus counted in `gauges`.
    pub fn with_gauges(gauges: Gauges) -> Self {
        Self { gauges }
    }
}

impl Default for NusbBus {
    fn default() -> Self {
        Self::new()
    }
}

/// `1-2.3`: the bus and port path.
fn location_of(info: &DeviceInfo) -> String {
    format_location(info.bus_id(), info.port_chain(), info.device_address())
}

fn format_location(bus: &str, port_chain: &[u8], device_address: u8) -> String {
    let mut ports: Vec<String> = port_chain
        .iter()
        .copied()
        .filter(|&port| port != 0)
        .map(|port| port.to_string())
        .collect();
    if ports.is_empty() {
        ports.push(device_address.max(1).to_string());
    }
    format!("{}-{}", bus_number(bus), ports.join("."))
}

/// The bus as [`PortPath`] names it (`1..=65535`).
///
/// On Linux, nusb gives the zero-padded `busnum` of usbfs (`003`), which sysfs
/// and `lsusb -t` name `3`. On Windows (`PCIROOT(0)#PCI(1400)#USBROOT(0)`) and
/// macOS (`0x00100000`), `bus_id()` is not a decimal bus number, so it is
/// deterministically mapped to a non-zero `u16` via FNV-1a so [`PortPath`]
/// stays valid and stable across enumerations.
fn bus_number(bus: &str) -> String {
    if !bus.is_empty()
        && bus.bytes().all(|byte| byte.is_ascii_digit())
        && let Ok(number) = bus.parse::<u16>()
        && number != 0
    {
        return number.to_string();
    }
    fnv1a_nonzero_u16(bus).to_string()
}

fn fnv1a_nonzero_u16(bus: &str) -> u16 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in bus.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    let folded = ((hash ^ (hash >> 16)) & 0xffff) as u16;
    (folded % 65_535) + 1
}

fn summary(info: &DeviceInfo) -> DeviceSummary {
    let summary = DeviceSummary::new(location_of(info), info.vendor_id(), info.product_id())
        .with_versions(info.usb_version(), info.device_version());
    match info
        .serial_number()
        .map(str::trim)
        .filter(|serial| !serial.is_empty())
    {
        Some(serial) => summary.with_serial(serial),
        None => summary,
    }
}

async fn list() -> Result<Vec<DeviceInfo>, UsbError> {
    tokio::time::timeout(Timeouts::default().control, list_blocking_devices())
        .await
        .map_err(|_| UsbError::Timeout("listing USB devices".into()))?
}

async fn list_blocking_devices() -> Result<Vec<DeviceInfo>, UsbError> {
    // On Linux the iterator itself reads sysfs. A different device stuck in
    // enumeration can block a serial attribute for the entire kernel timeout.
    // Keep scan deadlines, cancellation and network sessions responsive. Retain
    // the permit in the worker even if the caller times out, so a jammed hub
    // cannot accumulate a new blocking task on every poll.
    static LISTING: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    let permit = LISTING
        .acquire()
        .await
        .expect("the USB listing semaphore stays open");
    tokio::task::spawn_blocking(move || {
        use nusb::MaybeFuture;
        let _permit = permit;
        nusb::list_devices()
            .wait()
            .map(Iterator::collect)
            .map_err(|error| UsbError::Other(error.to_string()))
    })
    .await
    .map_err(|error| UsbError::Other(error.to_string()))?
}

fn access_error(error: &nusb::Error, location: &str) -> UsbError {
    match error.kind() {
        ErrorKind::PermissionDenied => UsbError::Access {
            message: format!("No permission to open the USB device at {location}."),
            fix: if cfg!(target_os = "linux") {
                "Install a udev rule that grants access to this device, then replug it.".into()
            } else {
                "Run with rights that can open USB devices, then replug it.".into()
            },
        },
        ErrorKind::Busy => UsbError::Access {
            message: format!("Another program is using the USB device at {location}."),
            fix: "Close the other program that holds the device and try again.".into(),
        },
        ErrorKind::Unsupported if cfg!(target_os = "windows") => UsbError::Access {
            message: format!("Windows has no WinUSB driver bound to the USB device at {location}."),
            fix: "Re-run the Atlas installer or run drivers\\install-usb-boot-drivers.cmd as Administrator, then replug the device.".into(),
        },
        ErrorKind::Disconnected => UsbError::Disconnected,
        _ => UsbError::Other(error.to_string()),
    }
}

/// Reads one interface string. nusb 0.2.7 reads it from the device with
/// the descriptor request, on Linux, Windows and macOS alike. It also keeps
/// the string the OS cached when it enumerated the device
/// (`InterfaceInfo::interface_string`): sysfs on Linux, `kUSBString` on
/// macOS, and on Windows only for a composite device under `usbccgp`. The
/// device's own answer is used, because the cache is missing on some systems.
async fn interface_string(
    device: &Device,
    index: std::num::NonZeroU8,
    timeout: std::time::Duration,
) -> Result<String, UsbError> {
    let request = device.get_string_descriptor(index, language_id::US_ENGLISH, timeout);
    let answer = tokio::time::timeout(timeout, request)
        .await
        .map_err(|_| UsbError::Timeout("the interface string request".into()))?;
    answer.map_err(|error| match error {
        GetDescriptorError::Transfer(error) => transfer_error(error),
        GetDescriptorError::InvalidDescriptor => {
            UsbError::Protocol("the interface string is not a valid string descriptor".into())
        }
    })
}

fn endpoint_kind(kind: TransferType) -> EndpointKind {
    match kind {
        TransferType::Control => EndpointKind::Control,
        TransferType::Isochronous => EndpointKind::Isochronous,
        TransferType::Bulk => EndpointKind::Bulk,
        TransferType::Interrupt => EndpointKind::Interrupt,
    }
}

fn transfer_error(error: TransferError) -> UsbError {
    match error {
        TransferError::Disconnected => UsbError::Disconnected,
        TransferError::Stall => UsbError::Stall,
        TransferError::Fault => UsbError::Fault,
        TransferError::Cancelled => UsbError::Timeout("a USB transfer".into()),
        other => UsbError::Other(other.to_string()),
    }
}

#[async_trait]
impl UsbBus for NusbBus {
    async fn devices(&self) -> Result<Vec<DeviceSummary>, UsbError> {
        Ok(list().await?.iter().map(summary).collect())
    }

    async fn interfaces(
        &self,
        location: &str,
        timeouts: Timeouts,
    ) -> Result<Vec<InterfaceSummary>, UsbError> {
        let info = list()
            .await?
            .into_iter()
            .find(|info| location_of(info) == location)
            .ok_or_else(|| UsbError::NotFound(location.to_string()))?;
        let device = info
            .open()
            .await
            .map_err(|error| access_error(&error, location))?;
        let config = device
            .active_configuration()
            .map_err(|error| UsbError::Other(error.to_string()))?;
        let mut interfaces = Vec::new();
        for interface in config.interfaces() {
            // The default setting: alternate settings are not listed.
            let Some(alt) = interface.alt_settings().next() else {
                continue;
            };
            let mut summary = InterfaceSummary::new(
                alt.interface_number(),
                alt.class(),
                alt.subclass(),
                alt.protocol(),
            );
            if let Some(index) = alt.string_index() {
                summary =
                    summary.with_string(interface_string(&device, index, timeouts.control).await?);
            }
            for endpoint in alt.endpoints() {
                summary = summary.with_endpoint(EndpointSummary::new(
                    endpoint.address(),
                    endpoint_kind(endpoint.transfer_type()),
                ));
            }
            interfaces.push(summary);
        }
        Ok(interfaces)
    }

    async fn open(
        &self,
        location: &str,
        options: &OpenOptions,
    ) -> Result<Box<dyn UsbIo>, UsbError> {
        self.open_at(location, None, options).await
    }

    async fn open_at(
        &self,
        location: &str,
        expected: Option<UsbId>,
        options: &OpenOptions,
    ) -> Result<Box<dyn UsbIo>, UsbError> {
        let info = list()
            .await?
            .into_iter()
            .find(|info| location_of(info) == location)
            .ok_or_else(|| UsbError::NotFound(location.to_string()))?;
        let device = info
            .open()
            .await
            .map_err(|error| access_error(&error, location))?;
        // The ids come from the open device, before anything is claimed: a
        // device at the port that is not the expected one is refused here.
        if let Some(expected) = expected {
            let descriptor = device.device_descriptor();
            let found = UsbId {
                vendor: descriptor.vendor_id(),
                product: descriptor.product_id(),
            };
            if found != expected {
                return Err(match PortPath::from_str(location) {
                    Ok(location) => UsbError::WrongIdentity {
                        location,
                        expected,
                        found,
                    },
                    Err(error) => UsbError::Other(error.to_string()),
                });
            }
        }
        let config = device
            .active_configuration()
            .map_err(|error| UsbError::Other(error.to_string()))?;

        // The first interface (or the one asked for) with a bulk endpoint,
        // and its bulk OUT and IN endpoints if it has them.
        let mut found = None;
        'search: for interface in config.interfaces() {
            for alt in interface.alt_settings() {
                if options
                    .interface
                    .is_some_and(|n| n != alt.interface_number())
                {
                    continue;
                }
                let bulk = |direction| {
                    alt.endpoints()
                        .find(|ep| {
                            ep.transfer_type() == TransferType::Bulk && ep.direction() == direction
                        })
                        .map(|ep| ep.address())
                };
                let (out, input) = (bulk(Direction::Out), bulk(Direction::In));
                if out.is_some() || input.is_some() {
                    found = Some((alt.interface_number(), out, input));
                    break 'search;
                }
            }
        }
        let (number, out_address, in_address) = found.ok_or_else(|| {
            UsbError::Protocol(format!("the device at {location} has no bulk endpoint"))
        })?;

        // Detaches a kernel driver where the OS has one (Linux); elsewhere
        // this is a plain claim.
        let interface = device
            .detach_and_claim_interface(number)
            .await
            .map_err(|error| access_error(&error, location))?;
        let out = out_address
            .map(|address| interface.endpoint::<Bulk, Out>(address))
            .transpose()
            .map_err(|error| UsbError::Other(error.to_string()))?;
        let input = in_address
            .map(|address| interface.endpoint::<Bulk, In>(address))
            .transpose()
            .map_err(|error| UsbError::Other(error.to_string()))?;
        let serial_index = device
            .device_descriptor()
            .serial_number_string_index()
            .map_or(0, std::num::NonZeroU8::get);
        let io: Box<dyn UsbIo> = Box::new(NusbIo {
            serial: summary(&info).serial,
            device,
            serial_index,
            interface,
            out,
            input,
            timeouts: options.timeouts,
            _tracked: Tracked::new(&self.gauges, Kind::Device),
        });
        Ok(io)
    }
}

/// An open, claimed device. Dropping it releases the interface.
pub struct NusbIo {
    device: Device,
    serial: Option<String>,
    serial_index: u8,
    interface: Interface,
    out: Option<Endpoint<Bulk, Out>>,
    input: Option<Endpoint<Bulk, In>>,
    timeouts: Timeouts,
    _tracked: Tracked,
}

impl std::fmt::Debug for NusbIo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NusbIo")
            .field("timeouts", &self.timeouts)
            .finish_non_exhaustive()
    }
}

#[async_trait]
impl UsbIo for NusbIo {
    fn serial(&self) -> Option<&str> {
        self.serial.as_deref()
    }

    async fn reset(self: Box<Self>) -> Result<(), UsbError> {
        let device = self.device.clone();
        drop(self);
        device
            .reset()
            .await
            .map_err(|e| UsbError::Other(e.to_string()))
    }

    fn serial_index(&self) -> u8 {
        self.serial_index
    }

    fn max_packet_out(&self) -> usize {
        self.out
            .as_ref()
            .map_or(512, |out| out.max_packet_size().max(1))
    }

    async fn control_out(
        &mut self,
        request: u8,
        value: u16,
        index: u16,
        data: &[u8],
    ) -> Result<(), UsbError> {
        self.interface
            .control_out(
                ControlOut {
                    control_type: ControlType::Vendor,
                    recipient: Recipient::Device,
                    request,
                    value,
                    index,
                    data,
                },
                self.timeouts.control,
            )
            .await
            .map_err(transfer_error)
    }

    async fn control_in(
        &mut self,
        request: u8,
        value: u16,
        index: u16,
        length: u16,
    ) -> Result<Vec<u8>, UsbError> {
        self.interface
            .control_in(
                ControlIn {
                    control_type: ControlType::Vendor,
                    recipient: Recipient::Device,
                    request,
                    value,
                    index,
                    length,
                },
                self.timeouts.control,
            )
            .await
            .map_err(transfer_error)
    }

    async fn bulk_out(&mut self, data: &[u8]) -> Result<(), UsbError> {
        let timeout = self.timeouts.bulk;
        let out = self
            .out
            .as_mut()
            .ok_or_else(|| UsbError::Protocol("the device has no bulk OUT endpoint".into()))?;
        out.submit(Buffer::from(data.to_vec()));
        let Ok(completion) = tokio::time::timeout(timeout, out.next_complete()).await else {
            // Cancel, then wait for the cancelled transfer so the endpoint is
            // clean for the next one.
            out.cancel_all();
            while out.pending() > 0 {
                let _ = out.next_complete().await;
            }
            return Err(UsbError::Timeout("a bulk write".into()));
        };
        completion.status.map_err(transfer_error)?;
        if completion.actual_len != data.len() {
            return Err(UsbError::Protocol(format!(
                "took {} of {} bytes",
                completion.actual_len,
                data.len()
            )));
        }
        Ok(())
    }

    fn into_halves(self: Box<Self>, options: &LinkOptions) -> Result<crate::Halves, UsbError> {
        let NusbIo {
            interface,
            out,
            input,
            _tracked,
            ..
        } = *self;
        let (Some(out), Some(input)) = (out, input) else {
            return Err(UsbError::Protocol(
                "a byte link needs both a bulk OUT and a bulk IN endpoint".into(),
            ));
        };
        // The claim lives while any clone of `interface` does, so both halves
        // hold one; the endpoint counts are shared the same way.
        let tracked = Arc::new(_tracked);
        let reader = NusbReadHalf {
            _interface: interface.clone(),
            input,
            timeout: options.read_timeout,
            _tracked: Arc::clone(&tracked),
        };
        let writer = NusbWriteHalf {
            _interface: interface,
            out,
            timeout: options.write_timeout,
            _tracked: tracked,
        };
        Ok((Box::new(reader), Box::new(writer)))
    }

    async fn bulk_in(&mut self, max: usize) -> Result<Vec<u8>, UsbError> {
        if max == 0 {
            return Ok(Vec::new());
        }
        let timeout = self.timeouts.bulk;
        let input = self
            .input
            .as_mut()
            .ok_or_else(|| UsbError::Protocol("the device has no bulk IN endpoint".into()))?;
        // IN transfers are whole packets.
        let packet = input.max_packet_size().max(1);
        let buffer = input.allocate(max.div_ceil(packet) * packet);
        input.submit(buffer);
        let Ok(completion) = tokio::time::timeout(timeout, input.next_complete()).await else {
            input.cancel_all();
            while input.pending() > 0 {
                let _ = input.next_complete().await;
            }
            return Err(UsbError::Timeout("a bulk read".into()));
        };
        completion.status.map_err(transfer_error)?;
        let mut data = completion.buffer.into_vec();
        data.truncate(completion.actual_len.min(max));
        Ok(data)
    }
}

/// The read half of a split link. See [`BulkRead`].
pub(crate) struct NusbReadHalf {
    _interface: nusb::Interface,
    input: Endpoint<Bulk, In>,
    timeout: Option<Duration>,
    _tracked: Arc<Tracked>,
}

#[async_trait]
impl BulkRead for NusbReadHalf {
    fn max_packet(&self) -> usize {
        self.input.max_packet_size().max(1)
    }

    fn submit(&mut self) {
        // One packet per transfer, so each completion carries what arrived.
        let buffer = self.input.allocate(self.max_packet());
        self.input.submit(buffer);
    }

    fn pending(&self) -> usize {
        self.input.pending()
    }

    async fn cancel(&mut self) {
        self.input.cancel_all();
        while self.input.pending() > 0 {
            let _ = self.input.next_complete().await;
        }
    }

    async fn complete(&mut self) -> Result<Vec<u8>, UsbError> {
        if self.input.pending() == 0 {
            return Err(UsbError::Protocol("no IN transfer is queued".into()));
        }
        let completion = match self.timeout {
            None => self.input.next_complete().await,
            Some(wait) => match tokio::time::timeout(wait, self.input.next_complete()).await {
                Ok(completion) => completion,
                Err(_) => {
                    // Cancel what is queued. A packet that arrived during the
                    // cancel is kept, not dropped with the timeout.
                    self.input.cancel_all();
                    let mut kept = Vec::new();
                    while self.input.pending() > 0 {
                        let late = self.input.next_complete().await;
                        if late.status.is_ok() {
                            let mut data = late.buffer.into_vec();
                            data.truncate(late.actual_len);
                            kept.extend(data);
                        }
                    }
                    return if kept.is_empty() {
                        Err(UsbError::Timeout("a bulk read".into()))
                    } else {
                        Ok(kept)
                    };
                }
            },
        };
        completion.status.map_err(transfer_error)?;
        let mut data = completion.buffer.into_vec();
        data.truncate(completion.actual_len);
        Ok(data)
    }
}

/// The write half of a split link. See [`BulkWrite`].
pub(crate) struct NusbWriteHalf {
    _interface: nusb::Interface,
    out: Endpoint<Bulk, Out>,
    timeout: Option<Duration>,
    _tracked: Arc<Tracked>,
}

#[async_trait]
impl BulkWrite for NusbWriteHalf {
    fn max_packet(&self) -> usize {
        self.out.max_packet_size().max(1)
    }

    fn submit(&mut self, data: Vec<u8>) {
        self.out.submit(Buffer::from(data));
    }

    fn pending(&self) -> usize {
        self.out.pending()
    }

    async fn complete(&mut self) -> Result<(), UsbError> {
        if self.out.pending() == 0 {
            return Err(UsbError::Protocol("no OUT transfer is queued".into()));
        }
        let completion = match self.timeout {
            None => self.out.next_complete().await,
            Some(wait) => match tokio::time::timeout(wait, self.out.next_complete()).await {
                Ok(completion) => completion,
                Err(_) => {
                    self.out.cancel_all();
                    while self.out.pending() > 0 {
                        let _ = self.out.next_complete().await;
                    }
                    return Err(UsbError::Timeout("a bulk write".into()));
                }
            },
        };
        completion.status.map_err(transfer_error)?;
        if completion.actual_len != completion.buffer.len() {
            return Err(UsbError::Protocol(format!(
                "took {} of {} bytes",
                completion.actual_len,
                completion.buffer.len()
            )));
        }
        Ok(())
    }
}

/// Every hotplug event of the bus as a [`HotplugEvent`]. nusb reports a
/// departure by id alone, so this remembers each arrival's location.
pub(crate) fn usb_events() -> Result<NusbEvents, UsbError> {
    let watch = nusb::watch_devices().map_err(|error| UsbError::Other(error.to_string()))?;
    Ok(NusbEvents {
        watch: Box::pin(watch),
        known: HashMap::new(),
    })
}

pub(crate) struct NusbEvents {
    watch: Pin<Box<HotplugWatch>>,
    known: HashMap<DeviceId, String>,
}

impl Stream for NusbEvents {
    type Item = HotplugEvent;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<HotplugEvent>> {
        loop {
            let event = match self.watch.as_mut().poll_next(cx) {
                Poll::Ready(Some(event)) => event,
                Poll::Ready(None) => return Poll::Ready(None),
                Poll::Pending => return Poll::Pending,
            };
            match event {
                nusb::hotplug::HotplugEvent::Connected(info) => {
                    let summary = summary(&info);
                    self.known.insert(info.id(), summary.location.clone());
                    return Poll::Ready(Some(HotplugEvent::Attached(summary)));
                }
                nusb::hotplug::HotplugEvent::Disconnected(id) => {
                    if let Some(location) = self.known.remove(&id) {
                        return Poll::Ready(Some(HotplugEvent::Detached { location }));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{bus_number, format_location};
    use crate::PortPath;
    use std::str::FromStr;

    /// A real BCM2712 board on 2026-11-22: nusb listed its bus as `003`, and port
    /// `3-4.2.1.4.4.2` never matched.
    #[test]
    fn a_padded_linux_bus_is_named_as_sysfs_names_it() {
        assert_eq!(bus_number("003"), "3");
        assert_eq!(bus_number("012"), "12");
        assert_eq!(bus_number("3"), "3");
        assert_eq!(format_location("003", &[4, 2, 1], 9), "3-4.2.1");
    }

    #[test]
    fn windows_and_macos_bus_ids_map_deterministically_into_valid_port_paths() {
        let win_bus = "PCIROOT(0)#PCI(1400)#USBROOT(0)";
        let win_mapped = bus_number(win_bus);
        assert_eq!(win_mapped, bus_number(win_bus));
        let win_loc = format_location(win_bus, &[2, 1], 5);
        assert_eq!(win_loc, format!("{win_mapped}-2.1"));
        let win_parsed = PortPath::from_str(&win_loc).expect("Windows PortPath");
        assert_eq!(win_parsed.ports(), &[2, 1]);
        assert_ne!(win_parsed.bus(), 0);

        let mac_bus = "0x00100000";
        let mac_mapped = bus_number(mac_bus);
        assert_eq!(mac_mapped, bus_number(mac_bus));
        let mac_loc = format_location(mac_bus, &[1, 3], 2);
        assert_eq!(mac_loc, format!("{mac_mapped}-1.3"));
        let mac_parsed = PortPath::from_str(&mac_loc).expect("macOS PortPath");
        assert_eq!(mac_parsed.ports(), &[1, 3]);
        assert_ne!(mac_parsed.bus(), 0);

        // Zero or empty bus strings still produce a valid non-zero u16 bus id.
        for degenerate in ["000", "0", ""] {
            let loc = format_location(degenerate, &[1], 1);
            let parsed = PortPath::from_str(&loc).expect("degenerate bus PortPath");
            assert_ne!(parsed.bus(), 0);
        }

        // Empty port chains fall back to device_address.max(1).
        let fallback_addr = format_location("003", &[], 7);
        assert_eq!(fallback_addr, "3-7");
        assert_eq!(PortPath::from_str(&fallback_addr).unwrap().ports(), &[7]);

        let fallback_zero = format_location("003", &[], 0);
        assert_eq!(fallback_zero, "3-1");
        assert_eq!(PortPath::from_str(&fallback_zero).unwrap().ports(), &[1]);
    }
}
