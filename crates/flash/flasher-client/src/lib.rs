//! Atlas's side of the USB-boot flasher (carried from dev 675bd03's atlas-flasher for the user's ruling of
//! 2026-11-29). A board booted over USB into the flasher shows up as `1d6b:0104` with a vendor bulk interface named
//! [`INTERFACE`](atlas_flasher_proto::INTERFACE). [`find`] and [`open`] reach it; [`Flasher`] speaks the protocol
//! (`atlas-flasher-proto`): `hello` binds the session to the board, `info` reads the eMMC's health, `read` reads raw
//! bytes (the disk opened read-only on the board), `write` streams a raw image with progress, `verify` reads it back,
//! and `reboot` restarts the board into its eMMC or into its boot ROM's USB boot.

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use atlas_flasher_proto::{
    Decoder, Emmc, HELLO_REPLY_PREFIX, INTERFACE, INTERFACE_CLASS, Kind, PRODUCT_ID, PROTOCOL,
    Phase, RebootInto, Reply, Request, VENDOR_ID, data_frame, json_frame,
};
use nusb::DeviceInfo;
use nusb::descriptors::TransferType;
use nusb::transfer::{Bulk, Direction, In, Out};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc;

pub use atlas_flasher_proto::{Emmc as EmmcInfo, RebootInto as Into};

/// How long a reply may take. Writing reports progress four times a second; the longest quiet stretch is the final
/// eMMC sync.
const REPLY_TIMEOUT: Duration = Duration::from_secs(120);
/// Image bytes per data frame.
const CHUNK: usize = 512 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum FlasherError {
    #[error("USB: {0}")]
    Usb(String),
    #[error("the flasher's link: {0}")]
    Io(#[from] io::Error),
    #[error("the flasher closed the link")]
    Closed,
    #[error("the flasher didn't answer within {0:?}")]
    Timeout(Duration),
    /// A read's data stopped coming: the board's USB stopped sending.
    #[error(
        "the board stopped sending: {got} of {of} bytes came, then nothing for {} s; its USB link stalled ({place})",
        waited.as_secs()
    )]
    Stalled {
        got: u64,
        of: u64,
        waited: Duration,
        place: String,
    },
    #[error("the flasher said: {0}")]
    Refused(String),
    #[error("the flasher replied out of turn: {0}")]
    Unexpected(String),
    #[error("this is board {found}, not {expected}")]
    WrongBoard { expected: String, found: String },
    #[error("the flasher speaks protocol {0}; this Atlas speaks {PROTOCOL}")]
    Protocol(u32),
    #[error("read back as {found}, written as {expected}")]
    VerifyMismatch { expected: String, found: String },
    #[error(
        "the read arrived as {got} bytes with SHA-256 {sha256}; the flasher said {said_bytes} bytes, {said_sha256}"
    )]
    ReadMismatch {
        got: u64,
        sha256: String,
        said_bytes: u64,
        said_sha256: String,
    },
}

/// What the board said in `hello`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hello {
    pub daemon: String,
    pub serial: String,
    pub model: String,
    pub revision: Option<String>,
}

/// One progress report: `received` of `of` bytes as sent, and `written` bytes on the eMMC (while verifying: read
/// back, of `of`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub phase: Phase,
    pub received: u64,
    pub of: u64,
    pub written: u64,
}

/// Where requests go. Messages end with [`end`](Self::end), so the board's read returns at a message's end (a
/// short or zero-length packet on USB).
#[async_trait]
pub trait Transport: Send {
    async fn send(&mut self, bytes: &[u8]) -> io::Result<()>;
    async fn end(&mut self) -> io::Result<()>;
}

/// Any async writer; `end` flushes.
#[derive(Debug)]
pub struct StreamTransport<W>(pub W);

#[async_trait]
impl<W: AsyncWrite + Send + Unpin> Transport for StreamTransport<W> {
    async fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.0.write_all(bytes).await
    }
    async fn end(&mut self) -> io::Result<()> {
        self.0.flush().await
    }
}

struct UsbTransport(nusb::io::EndpointWrite<Bulk>);

#[async_trait]
impl Transport for UsbTransport {
    async fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.0.write_all(bytes).await
    }
    async fn end(&mut self) -> io::Result<()> {
        self.0.flush_end_async().await
    }
}

/// Whether a USB device is a flasher: the gadget's id, with the flasher's vendor interface.
#[must_use]
pub fn is_flasher(info: &DeviceInfo) -> bool {
    info.vendor_id() == VENDOR_ID
        && info.product_id() == PRODUCT_ID
        && info.interfaces().any(|interface| {
            interface.class() == INTERFACE_CLASS && interface.interface_string() == Some(INTERFACE)
        })
}

/// The board serial a flasher reports as its USB serial, lowercase.
#[must_use]
pub fn serial(info: &DeviceInfo) -> Option<String> {
    info.serial_number()
        .map(|serial| serial.trim().to_ascii_lowercase())
}

/// Whether `full` (the board's serial) is the board `want` names: the whole serial, or its tail (the boot ROM's
/// serial is the last 8 hex digits).
#[must_use]
pub fn same_board(full: &str, want: &str) -> bool {
    let full = full.trim().to_ascii_lowercase();
    let want = want.trim().to_ascii_lowercase();
    !want.is_empty() && full.ends_with(&want)
}

/// Flashers plugged in now; with `serial`, only that board's.
pub async fn find(board: Option<&str>) -> Result<Vec<DeviceInfo>, FlasherError> {
    let devices = nusb::list_devices()
        .await
        .map_err(|error| FlasherError::Usb(error.to_string()))?;
    Ok(devices
        .filter(is_flasher)
        .filter(|info| {
            board.is_none_or(|want| serial(info).is_some_and(|have| same_board(&have, want)))
        })
        .collect())
}

/// Waits up to `timeout` for a flasher (that board's, with `board`).
pub async fn wait_for(
    board: Option<&str>,
    timeout: Duration,
) -> Result<Option<DeviceInfo>, FlasherError> {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        if let Some(info) = find(board).await?.into_iter().next() {
            return Ok(Some(info));
        }
        if tokio::time::Instant::now() >= deadline {
            return Ok(None);
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

/// Opens a flasher's vendor interface.
pub async fn open(info: &DeviceInfo) -> Result<Flasher, FlasherError> {
    let usb = |error: nusb::Error| FlasherError::Usb(error.to_string());
    let device = info.open().await.map_err(usb)?;
    let (number, endpoint_in, endpoint_out) = {
        let config = device
            .active_configuration()
            .map_err(|error| FlasherError::Usb(error.to_string()))?;
        let found = config.interface_alt_settings().find_map(|interface| {
            if interface.class() != INTERFACE_CLASS {
                return None;
            }
            let bulk = |direction: Direction| {
                interface
                    .endpoints()
                    .find(|ep| {
                        ep.transfer_type() == TransferType::Bulk && ep.direction() == direction
                    })
                    .map(|ep| ep.address())
            };
            Some((
                interface.interface_number(),
                bulk(Direction::In)?,
                bulk(Direction::Out)?,
            ))
        });
        found.ok_or_else(|| FlasherError::Usb("the flasher has no bulk vendor interface".into()))?
    };
    #[cfg(target_os = "linux")]
    let claimed = device.detach_and_claim_interface(number).await;
    #[cfg(not(target_os = "linux"))]
    let claimed = device.claim_interface(number).await;
    let interface = claimed.map_err(usb)?;
    let to_board = interface
        .endpoint::<Bulk, Out>(endpoint_out)
        .map_err(|error| FlasherError::Usb(error.to_string()))?;
    let from_board = interface
        .endpoint::<Bulk, In>(endpoint_in)
        .map_err(|error| FlasherError::Usb(error.to_string()))?;
    let writer = to_board.writer(256 * 1024).with_num_transfers(4);
    let reader = from_board.reader(256 * 1024).with_num_transfers(4);
    Ok(Flasher::new(UsbTransport(writer), reader))
}

/// What came from the board: a reply, or a frame of a read's data.
enum Incoming {
    Reply(Reply),
    Data(Vec<u8>),
}

/// A session with one flasher.
pub struct Flasher {
    transport: Box<dyn Transport>,
    incoming: mpsc::UnboundedReceiver<Result<Incoming, FlasherError>>,
    reading: tokio::task::JoinHandle<()>,
    /// Set while a `hello` waits: the reader drops everything up to the hello reply.
    hunting: Arc<AtomicBool>,
    /// How long the board may stay quiet.
    quiet: Duration,
    /// Sent in `hello`: the most bytes per write on the board's IN endpoint.
    in_write: Option<u32>,
    /// Where the board is, for the words of a stall (its port and hubs).
    place: String,
}

impl std::fmt::Debug for Flasher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Flasher").finish_non_exhaustive()
    }
}

impl Drop for Flasher {
    fn drop(&mut self) {
        self.reading.abort();
    }
}

fn unexpected(reply: &Reply) -> FlasherError {
    FlasherError::Unexpected(format!("{reply:?}"))
}

impl Flasher {
    /// A session over any pipe: what the board sends is read in the background, so its progress never waits
    /// behind the image Atlas is sending.
    pub fn new(
        transport: impl Transport + 'static,
        mut from_board: impl AsyncRead + Send + Unpin + 'static,
    ) -> Self {
        let (tx, incoming) = mpsc::unbounded_channel();
        let hunting = Arc::new(AtomicBool::new(false));
        let hunt = hunting.clone();
        let reading = tokio::spawn(async move {
            let mut decoder = Decoder::default();
            let mut buffer = vec![0u8; 256 * 1024];
            loop {
                let n = match from_board.read(&mut buffer).await {
                    Ok(0) => {
                        let _ = tx.send(Err(FlasherError::Closed));
                        return;
                    }
                    Ok(n) => n,
                    Err(error) => {
                        let _ = tx.send(Err(error.into()));
                        return;
                    }
                };
                decoder.push(&buffer[..n]);
                if hunt.load(Ordering::SeqCst) {
                    if !decoder.hunt(HELLO_REPLY_PREFIX) {
                        continue;
                    }
                    hunt.store(false, Ordering::SeqCst);
                }
                while let Some(frame) = decoder.next_frame() {
                    if let Err(error) = &frame {
                        // Bytes that are no frame (the tail of a stream another session left): skipped to the next
                        // frame, and said once.
                        let skipped = decoder.resync();
                        if tx
                            .send(Err(FlasherError::Unexpected(format!(
                                "{error} ({skipped} bytes skipped)"
                            ))))
                            .is_err()
                        {
                            return;
                        }
                        continue;
                    }
                    let item = match frame {
                        Ok(frame) if frame.kind == Kind::Json => {
                            serde_json::from_slice::<Reply>(&frame.payload)
                                .map(Incoming::Reply)
                                .map_err(|error| FlasherError::Unexpected(error.to_string()))
                        }
                        Ok(frame) => Ok(Incoming::Data(frame.payload)),
                        Err(error) => Err(FlasherError::Unexpected(error.to_string())),
                    };
                    if tx.send(item).is_err() {
                        return;
                    }
                }
            }
        });
        Self {
            transport: Box::new(transport),
            incoming,
            reading,
            hunting,
            quiet: REPLY_TIMEOUT,
            in_write: None,
            place: "its USB port".into(),
        }
    }

    /// How long the board may stay quiet before a call fails (default 120 s).
    pub fn set_quiet(&mut self, quiet: Duration) {
        self.quiet = quiet;
    }

    /// The most bytes the board hands its IN endpoint in one write, sent in the next `hello` (`None`: a whole frame).
    pub fn set_in_write(&mut self, bytes: Option<u32>) {
        self.in_write = bytes;
    }

    /// Where the board is (its port and hubs), named when its link stalls.
    pub fn set_place(&mut self, place: String) {
        self.place = place;
    }

    async fn request(&mut self, request: &Request) -> Result<(), FlasherError> {
        self.transport.send(&json_frame(request)).await?;
        self.transport.end().await?;
        Ok(())
    }

    async fn next(&mut self) -> Result<Incoming, FlasherError> {
        match tokio::time::timeout(self.quiet, self.incoming.recv()).await {
            Err(_) => Err(FlasherError::Timeout(self.quiet)),
            Ok(None) => Err(FlasherError::Closed),
            Ok(Some(item)) => match item? {
                Incoming::Reply(Reply::Error { message }) => Err(FlasherError::Refused(message)),
                item => Ok(item),
            },
        }
    }

    async fn reply(&mut self) -> Result<Reply, FlasherError> {
        match self.next().await? {
            Incoming::Reply(reply) => Ok(reply),
            Incoming::Data(_) => Err(FlasherError::Unexpected("data from the board".into())),
        }
    }

    /// The next reply that isn't progress, reporting progress on the way.
    async fn outcome(
        &mut self,
        progress: &mut (dyn FnMut(Progress) + Send),
    ) -> Result<Reply, FlasherError> {
        loop {
            match self.reply().await? {
                Reply::Progress {
                    phase,
                    received,
                    of,
                    written,
                } => progress(Progress {
                    phase,
                    received,
                    of,
                    written,
                }),
                reply => return Ok(reply),
            }
        }
    }

    /// Opens the session; refuses a board that isn't `board` (its whole serial or the boot ROM's tail of it).
    pub async fn hello(&mut self, atlas: &str, board: Option<&str>) -> Result<Hello, FlasherError> {
        // Anything already read is from before this hello: dropped, and the reader looks for the reply itself.
        while self.incoming.try_recv().is_ok() {}
        self.hunting.store(true, Ordering::SeqCst);
        self.request(&Request::Hello {
            protocol: PROTOCOL,
            atlas: atlas.into(),
            in_write: self.in_write,
        })
        .await?;
        // What a session before this one left on the link (a stream it stopped reading, its replies) comes first and
        // is skipped: the hello reply is the first answer of this session.
        let reply = loop {
            match self.next().await {
                Ok(Incoming::Reply(reply @ Reply::Hello { .. })) => break reply,
                Ok(_) | Err(FlasherError::Unexpected(_) | FlasherError::Refused(_)) => {}
                Err(error) => return Err(error),
            }
        };
        match reply {
            Reply::Hello {
                protocol,
                daemon,
                serial,
                model,
                revision,
            } => {
                if protocol != PROTOCOL {
                    return Err(FlasherError::Protocol(protocol));
                }
                if let Some(expected) = board
                    && !same_board(&serial, expected)
                {
                    return Err(FlasherError::WrongBoard {
                        expected: expected.into(),
                        found: serial,
                    });
                }
                Ok(Hello {
                    daemon,
                    serial,
                    model,
                    revision,
                })
            }
            other => Err(unexpected(&other)),
        }
    }

    pub async fn info(&mut self) -> Result<Emmc, FlasherError> {
        self.request(&Request::Info).await?;
        match self.reply().await? {
            Reply::Info { emmc, .. } => Ok(emmc),
            other => Err(unexpected(&other)),
        }
    }

    /// `length` bytes of the board's disk from `offset`, each piece handed to `sink` as it arrives. The board opens
    /// the disk read-only for it. The bytes' count and SHA-256 are checked against what the board says it sent.
    /// Returns their SHA-256.
    pub async fn read(
        &mut self,
        offset: u64,
        length: u64,
        sink: &mut (dyn FnMut(&[u8]) -> io::Result<()> + Send),
    ) -> Result<String, FlasherError> {
        self.request(&Request::Read { offset, length }).await?;
        let mut hasher = Sha256::new();
        let mut got: u64 = 0;
        loop {
            let next = match self.next().await {
                Err(FlasherError::Timeout(waited)) => Err(FlasherError::Stalled {
                    got,
                    of: length,
                    waited,
                    place: self.place.clone(),
                }),
                other => other,
            };
            match next? {
                Incoming::Data(bytes) if bytes.is_empty() => break,
                Incoming::Data(bytes) => {
                    hasher.update(&bytes);
                    got += bytes.len() as u64;
                    sink(&bytes)?;
                }
                Incoming::Reply(reply) => return Err(unexpected(&reply)),
            }
        }
        let sha256: String = hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        match self.reply().await? {
            Reply::Read {
                bytes,
                sha256: said,
            } if bytes == got && got == length && said == sha256 => Ok(sha256),
            Reply::Read {
                bytes,
                sha256: said,
            } => Err(FlasherError::ReadMismatch {
                got,
                sha256,
                said_bytes: bytes,
                said_sha256: said,
            }),
            other => Err(unexpected(&other)),
        }
    }

    /// Streams `size` raw bytes of `image` and has the board write them. Returns the bytes written to the eMMC and
    /// their SHA-256.
    pub async fn write(
        &mut self,
        mut image: impl AsyncRead + Send + Unpin,
        size: u64,
        sha256: Option<String>,
        progress: &mut (dyn FnMut(Progress) + Send),
    ) -> Result<(u64, String), FlasherError> {
        self.request(&Request::Write { size, sha256 }).await?;
        match self.reply().await? {
            Reply::Ready => {}
            other => return Err(unexpected(&other)),
        }
        let mut buffer = vec![0u8; CHUNK];
        let mut sent: u64 = 0;
        let streamed: Result<(), FlasherError> = async {
            while sent < size {
                let want = usize::try_from(size - sent).unwrap_or(CHUNK).min(CHUNK);
                let n = image.read(&mut buffer[..want]).await?;
                if n == 0 {
                    return Err(FlasherError::Io(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        format!("the image ended at {sent} of {size} bytes"),
                    )));
                }
                self.transport.send(&data_frame(&buffer[..n])).await?;
                sent += n as u64;
                // Progress and a refusal arrive while sending.
                while let Ok(item) = self.incoming.try_recv() {
                    match item? {
                        Incoming::Reply(Reply::Progress {
                            phase,
                            received,
                            of,
                            written,
                        }) => progress(Progress {
                            phase,
                            received,
                            of,
                            written,
                        }),
                        Incoming::Reply(Reply::Error { message }) => {
                            return Err(FlasherError::Refused(message));
                        }
                        Incoming::Reply(other) => return Err(unexpected(&other)),
                        Incoming::Data(_) => {
                            return Err(FlasherError::Unexpected("data from the board".into()));
                        }
                    }
                }
            }
            Ok(())
        }
        .await;
        // End the stream either way, so the board is ready for what's next.
        self.transport.send(&data_frame(&[])).await?;
        self.transport.end().await?;
        streamed?;
        match self.outcome(progress).await? {
            Reply::Written { bytes, sha256 } => Ok((bytes, sha256)),
            other => Err(unexpected(&other)),
        }
    }

    /// Has the board read back what it wrote; errors when it differs.
    pub async fn verify(
        &mut self,
        progress: &mut (dyn FnMut(Progress) + Send),
    ) -> Result<String, FlasherError> {
        self.request(&Request::Verify).await?;
        match self.outcome(progress).await? {
            Reply::Verified { ok: true, sha256 } => Ok(sha256),
            Reply::Verified { ok: false, sha256 } => Err(FlasherError::VerifyMismatch {
                expected: "the written image".into(),
                found: sha256,
            }),
            other => Err(unexpected(&other)),
        }
    }

    /// Reboots the board into its eMMC or into its boot ROM's USB boot (armed by the board for that one boot).
    /// The link goes away after.
    pub async fn reboot(&mut self, into: RebootInto) -> Result<(), FlasherError> {
        self.request(&Request::Reboot { into }).await?;
        match self.reply().await? {
            Reply::Ok => Ok(()),
            other => Err(unexpected(&other)),
        }
    }
}
