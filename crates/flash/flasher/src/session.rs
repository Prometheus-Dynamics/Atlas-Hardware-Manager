//! One connection with Atlas: requests in, replies out, over any byte pipe
//! (the FunctionFS endpoints on the board, a socket pair in tests).
//!
//! Three threads keep the link from ever waiting on itself: one reads
//! frames, one writes replies and data, and a write job writes the image
//! while this one keeps taking its data. So a progress reply never holds up
//! the data behind it.

use std::fs::{File, OpenOptions};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use atlas_flasher_proto::{
    Decoder, Frame, Kind, MAX_FRAME, PROTOCOL, Phase, RebootInto, Reply, Request, data_frame,
    json_frame,
};
use sha2::{Digest, Sha256};

use crate::board::{self, Board};
use crate::hex;
use crate::ring::{Emmc, Look, Show};

/// How often progress is reported.
const PROGRESS_EVERY: Duration = Duration::from_millis(250);
const IO_CHUNK: usize = 4 << 20;
/// Frames waiting for the USB IN endpoint. Bounded: a host that stops taking them holds the reader back instead of
/// the whole disk landing in RAM (2026-11-30: a wedged link behind a hub).
pub const QUEUED_FRAMES: usize = 4;
/// How often a stream waiting on a full queue looks for a new request from Atlas, and how often a writer that must
/// stop is interrupted again.
const LOOK_EVERY: Duration = Duration::from_millis(50);

pub struct Context {
    /// The eMMC (`/dev/mmcblk0`).
    pub disk: PathBuf,
    pub board: Board,
    /// The daemon's version, for `hello`.
    pub version: String,
    /// Drop the page cache before verifying, so it reads the eMMC and not
    /// what was just written (on the board; tests write to a file).
    pub drop_caches: bool,
    /// The status ring, showing each phase.
    pub ring: Arc<dyn Show>,
    /// What the eMMC holds now, for whether rebooting to it is safe.
    pub emmc: Arc<Mutex<Emmc>>,
    /// Arms the boot ROM's USB boot for the next boot only (on the board: the firmware's one-shot reboot order).
    pub arm_usb_boot: fn() -> io::Result<()>,
}

impl std::fmt::Debug for Context {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Context")
            .field("disk", &self.disk)
            .field("board", &self.board)
            .field("version", &self.version)
            .finish_non_exhaustive()
    }
}

impl Context {
    fn set_emmc(&self, state: Emmc) {
        *self
            .emmc
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = state;
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Atlas went away (unplugged, or the link reset).
    Closed,
    /// Atlas asked for a reboot; the reply is sent.
    Reboot(RebootInto),
}

type Frames = Receiver<Result<Frame, String>>;

/// Serves one connection until it closes or Atlas asks for a reboot.
pub fn serve<R, W>(read: R, write: W, context: &Context) -> Outcome
where
    R: Read + Send + 'static,
    W: Write + Send + 'static,
{
    let frames = spawn_reader(read);
    let link = Arc::new(Link::default());
    let (replies, writer) = spawn_writer(write, link.clone());
    let outcome = Session {
        context,
        frames,
        replies: replies.clone(),
        link: link.clone(),
        pending: None,
        last: None,
    }
    .run();
    // A writer still stuck on a link Atlas left is let go, so the next session can start.
    if outcome == Outcome::Closed {
        link.stop_writer(&replies);
    }
    drop(replies);
    let _ = writer.join();
    outcome
}

fn spawn_reader<R: Read + Send + 'static>(mut read: R) -> Frames {
    let (tx, rx) = mpsc::sync_channel(16);
    thread::spawn(move || {
        let mut decoder = Decoder::default();
        let mut buffer = vec![0u8; 1 << 20];
        loop {
            let n = match read.read(&mut buffer) {
                Ok(0) | Err(_) => return,
                Ok(n) => n,
            };
            decoder.push(&buffer[..n]);
            while let Some(frame) = decoder.next_frame() {
                let failed = frame.is_err();
                if tx.send(frame.map_err(|error| error.to_string())).is_err() || failed {
                    return;
                }
            }
        }
    });
    rx
}

/// What goes to Atlas: a reply, a frame of a read's data, or the mark that ends a stop (everything queued before it
/// was dropped).
enum Out {
    Reply(Reply),
    Data(Vec<u8>),
    Resume(SyncSender<()>),
}

/// The writer's side of the link, shared with the session: whether it must drop what it holds (a stream Atlas no
/// longer reads), the most bytes per IN write, and the writer's thread, to interrupt a write stuck in the kernel.
#[derive(Debug, Default)]
pub struct Link {
    stopping: AtomicBool,
    /// 0: each frame in one write.
    in_write: AtomicUsize,
    /// The writer's `pthread_t`, as an integer: on musl it is a pointer, which is not `Send`.
    #[cfg(target_os = "linux")]
    writer: Mutex<Option<usize>>,
}

impl Link {
    /// Stops what the writer is sending: everything queued is dropped, a write stuck in the kernel is interrupted
    /// (and its frame cut), and replies after this go out again. Returns once the writer has dropped the queue.
    fn stop_writer(&self, replies: &SyncSender<Out>) {
        self.stopping.store(true, Ordering::SeqCst);
        let (done, resumed) = mpsc::sync_channel(1);
        let mut mark = Some(Out::Resume(done));
        loop {
            if let Some(out) = mark.take() {
                match replies.try_send(out) {
                    Ok(()) => {}
                    Err(TrySendError::Full(out)) => mark = Some(out),
                    Err(TrySendError::Disconnected(_)) => return,
                }
            }
            if mark.is_none() {
                match resumed.recv_timeout(LOOK_EVERY) {
                    Ok(()) | Err(RecvTimeoutError::Disconnected) => return,
                    Err(RecvTimeoutError::Timeout) => {}
                }
            }
            self.interrupt_writer();
            if mark.is_some() {
                thread::sleep(LOOK_EVERY);
            }
        }
    }

    #[cfg(target_os = "linux")]
    fn interrupt_writer(&self) {
        let writer = *self
            .writer
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(writer) = writer {
            let writer = writer as nix::sys::pthread::Pthread;
            let _ = nix::sys::pthread::pthread_kill(writer, nix::sys::signal::Signal::SIGUSR1);
        }
    }

    #[cfg(not(target_os = "linux"))]
    fn interrupt_writer(&self) {}

    #[cfg(target_os = "linux")]
    fn writer_is_this_thread(&self) {
        // A signal that only interrupts: no SA_RESTART, so a blocked write returns EINTR.
        extern "C" fn nothing(_: nix::libc::c_int) {}
        let action = nix::sys::signal::SigAction::new(
            nix::sys::signal::SigHandler::Handler(nothing),
            nix::sys::signal::SaFlags::empty(),
            nix::sys::signal::SigSet::empty(),
        );
        // SAFETY: the handler does nothing, so it is async-signal-safe.
        let _ = unsafe { nix::sys::signal::sigaction(nix::sys::signal::Signal::SIGUSR1, &action) };
        *self
            .writer
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) =
            Some(nix::sys::pthread::pthread_self() as usize);
    }

    #[cfg(not(target_os = "linux"))]
    fn writer_is_this_thread(&self) {}
}

/// Writes `frame` in pieces of at most `piece` bytes (0: all at once). `Ok(false)`: cut short by a stop.
fn write_frame<W: Write>(
    write: &mut W,
    frame: &[u8],
    piece: usize,
    stopping: &AtomicBool,
) -> io::Result<bool> {
    let piece = if piece == 0 {
        frame.len().max(1)
    } else {
        piece
    };
    for part in frame.chunks(piece) {
        let mut at = 0;
        while at < part.len() {
            match write.write(&part[at..]) {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(n) => at += n,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {
                    if stopping.load(Ordering::SeqCst) {
                        return Ok(false);
                    }
                }
                Err(error) => return Err(error),
            }
        }
    }
    write.flush()?;
    Ok(true)
}

fn spawn_writer<W: Write + Send + 'static>(
    mut write: W,
    link: Arc<Link>,
) -> (SyncSender<Out>, thread::JoinHandle<()>) {
    let (tx, rx) = mpsc::sync_channel::<Out>(QUEUED_FRAMES);
    let handle = thread::spawn(move || {
        link.writer_is_this_thread();
        for out in rx {
            let frame = match out {
                Out::Resume(done) => {
                    link.stopping.store(false, Ordering::SeqCst);
                    let _ = done.send(());
                    continue;
                }
                _ if link.stopping.load(Ordering::SeqCst) => continue,
                Out::Reply(reply) => json_frame(&reply),
                Out::Data(bytes) => data_frame(&bytes),
            };
            let piece = link.in_write.load(Ordering::Relaxed);
            if write_frame(&mut write, &frame, piece, &link.stopping).is_err() {
                return;
            }
        }
    });
    (tx, handle)
}

struct Session<'a> {
    context: &'a Context,
    frames: Frames,
    replies: SyncSender<Out>,
    link: Arc<Link>,
    /// A request that came while a stream was being sent: it stopped the stream and is answered next.
    pending: Option<Result<Frame, String>>,
    /// What the last write wrote: image bytes and their SHA-256.
    last: Option<(u64, String)>,
}

fn error(message: impl Into<String>) -> Reply {
    Reply::Error {
        message: message.into(),
    }
}

impl Session<'_> {
    fn reply(&self, reply: Reply) {
        let _ = self.replies.send(Out::Reply(reply));
    }

    fn run(mut self) -> Outcome {
        loop {
            let next = match self.pending.take() {
                Some(frame) => Ok(frame),
                None => self.frames.recv(),
            };
            let frame = match next {
                Ok(Ok(frame)) => frame,
                Ok(Err(message)) => {
                    self.reply(error(message));
                    return Outcome::Closed;
                }
                Err(_) => return Outcome::Closed,
            };
            if frame.kind == Kind::Data {
                // An empty one may trail an aborted write; it ends nothing.
                if !frame.payload.is_empty() {
                    self.reply(error("image data without a write request"));
                }
                continue;
            }
            let request = match serde_json::from_slice::<Request>(&frame.payload) {
                Ok(request) => request,
                Err(problem) => {
                    self.reply(error(format!("not a request: {problem}")));
                    continue;
                }
            };
            match request {
                Request::Hello { in_write, .. } => {
                    self.link.in_write.store(
                        in_write.map_or(0, |bytes| bytes as usize),
                        Ordering::Relaxed,
                    );
                    self.reply(Reply::Hello {
                        protocol: PROTOCOL,
                        daemon: self.context.version.clone(),
                        serial: self.context.board.serial.clone(),
                        model: self.context.board.model.clone(),
                        revision: self.context.board.revision.clone(),
                    });
                }
                Request::Info => self.reply(Reply::Info {
                    serial: self.context.board.serial.clone(),
                    emmc: board::emmc(&self.context.disk),
                }),
                Request::Write { size, sha256 } => {
                    if let Some(outcome) = self.write(size, sha256) {
                        return outcome;
                    }
                }
                Request::Read { offset, length } => {
                    if let Err(problem) = self.read(offset, length) {
                        self.reply(error(format!("read: {problem}")));
                    }
                }
                Request::Verify => {
                    let reply = self
                        .verify()
                        .unwrap_or_else(|problem| error(format!("verify: {problem}")));
                    self.reply(reply);
                }
                Request::Reboot {
                    into: RebootInto::Emmc,
                } => {
                    self.reply(Reply::Ok);
                    return Outcome::Reboot(RebootInto::Emmc);
                }
                Request::Reboot {
                    into: RebootInto::UsbBoot,
                } => match (self.context.arm_usb_boot)() {
                    Ok(()) => {
                        self.reply(Reply::Ok);
                        return Outcome::Reboot(RebootInto::UsbBoot);
                    }
                    Err(problem) => self.reply(error(format!(
                        "could not arm USB boot for the next boot: {problem}; nothing rebooted"
                    ))),
                },
            }
        }
    }

    /// Takes the image and writes it. Returns an outcome only when the link
    /// closed partway.
    fn write(&mut self, size: u64, sha256: Option<String>) -> Option<Outcome> {
        // Atlas sends the image only after `ready`, so a refusal is all.
        let refuse = |this: &mut Self, message: String| {
            this.reply(error(message));
            None
        };
        let capacity = board::emmc(&self.context.disk).size;
        if capacity > 0 && size > capacity {
            return refuse(
                self,
                format!("the image is {size} bytes, the eMMC {capacity}"),
            );
        }
        let disk = match OpenOptions::new().write(true).open(&self.context.disk) {
            Ok(disk) => disk,
            Err(problem) => {
                return refuse(
                    self,
                    format!("can't open {}: {problem}", self.context.disk.display()),
                );
            }
        };
        self.last = None;
        self.context.set_emmc(Emmc::Partial);
        self.context.ring.show(Look::Writing(0.0));
        self.reply(Reply::Ready);

        let received = Arc::new(AtomicU64::new(0));
        let (data, data_rx) = mpsc::sync_channel::<Vec<u8>>(8);
        let job = {
            let reader = ChannelReader {
                rx: data_rx,
                buffer: Vec::new(),
                at: 0,
                received: received.clone(),
            };
            let progress = Progress::new(
                self.replies.clone(),
                Phase::Writing,
                size,
                received.clone(),
                self.context.ring.clone(),
            );
            thread::spawn(move || write_image(reader, disk, progress))
        };

        let mut hasher = Sha256::new();
        let mut got: u64 = 0;
        let mut feeding = true;
        let mut problem: Option<String> = None;
        let mut closed = false;
        loop {
            match self.frames.recv() {
                Ok(Ok(Frame {
                    kind: Kind::Data,
                    payload,
                })) => {
                    if payload.is_empty() {
                        break;
                    }
                    got += payload.len() as u64;
                    if got > size {
                        problem
                            .get_or_insert_with(|| format!("more than the {size} bytes announced"));
                        feeding = false;
                    }
                    hasher.update(&payload);
                    if feeding && data.send(payload).is_err() {
                        // The write job stopped; its error says why. Keep
                        // reading to the end so the link stays in step.
                        feeding = false;
                    }
                }
                Ok(Ok(Frame {
                    kind: Kind::Json, ..
                })) => {
                    problem.get_or_insert_with(|| "a request came before the image ended".into());
                    break;
                }
                Ok(Err(_)) | Err(_) => {
                    closed = true;
                    break;
                }
            }
        }
        drop(data);
        let written = job
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("the write job panicked")));
        if closed {
            self.context.ring.show(Look::Failed);
            return Some(Outcome::Closed);
        }
        let stream_sha = hex(&hasher.finalize());
        let reply = match (problem, written) {
            (Some(problem), _) => error(problem),
            (None, Err(problem)) => error(format!("writing the eMMC: {problem}")),
            (None, Ok(_)) if got != size => error(format!("got {got} of {size} bytes")),
            (None, Ok(_))
                if sha256
                    .as_ref()
                    .is_some_and(|want| !want.eq_ignore_ascii_case(&stream_sha)) =>
            {
                error(format!(
                    "the image arrived with SHA-256 {stream_sha}, not {}",
                    sha256.unwrap_or_default()
                ))
            }
            (None, Ok((bytes, sha256))) => {
                self.last = Some((bytes, sha256.clone()));
                Reply::Written { bytes, sha256 }
            }
        };
        if matches!(reply, Reply::Written { .. }) {
            self.context.set_emmc(Emmc::Written);
        } else {
            self.context.ring.show(Look::Failed);
        }
        self.reply(reply);
        None
    }

    /// Queues a frame of a stream. `false`: the stream is over without it: Atlas went away, or sent a new request
    /// (kept in `pending`), which means it no longer reads this stream: what was queued is dropped.
    fn send_data(&mut self, bytes: Vec<u8>) -> bool {
        let mut out = Out::Data(bytes);
        loop {
            match self.replies.try_send(out) {
                Ok(()) => return true,
                Err(TrySendError::Disconnected(_)) => return false,
                Err(TrySendError::Full(back)) => out = back,
            }
            match self.frames.recv_timeout(LOOK_EVERY) {
                Ok(frame) => {
                    self.pending = Some(frame);
                    self.link.stop_writer(&self.replies);
                    return false;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return false,
            }
        }
    }

    /// `length` bytes from `offset`, the disk opened read-only (no write can be issued through this handle), sent
    /// as data frames, an empty one, then [`Reply::Read`] with their SHA-256. A read past the disk's end fails
    /// before anything is sent.
    fn read(&mut self, offset: u64, length: u64) -> io::Result<()> {
        let mut disk = File::open(&self.context.disk)?;
        let end = disk.seek(SeekFrom::End(0))?;
        if offset.checked_add(length).is_none_or(|last| last > end) {
            return Err(io::Error::other(format!(
                "{length} bytes at {offset} runs past the disk's {end} bytes"
            )));
        }
        disk.seek(SeekFrom::Start(offset))?;
        let mut hasher = Sha256::new();
        let mut left = length;
        while left > 0 {
            let mut chunk = vec![0u8; MAX_FRAME.min(usize::try_from(left).unwrap_or(MAX_FRAME))];
            disk.read_exact(&mut chunk)?;
            hasher.update(&chunk);
            left -= chunk.len() as u64;
            if !self.send_data(chunk) {
                return Ok(());
            }
        }
        if !self.send_data(Vec::new()) {
            return Ok(());
        }
        self.reply(Reply::Read {
            bytes: length,
            sha256: hex(&hasher.finalize()),
        });
        Ok(())
    }

    fn verify(&self) -> io::Result<Reply> {
        let Some((bytes, want)) = self.last.clone() else {
            return Ok(error("nothing written to verify"));
        };
        if self.context.drop_caches {
            let _ = std::fs::write("/proc/sys/vm/drop_caches", "3");
        }
        let mut disk = File::open(&self.context.disk)?;
        let done = Arc::new(AtomicU64::new(0));
        let mut progress = Progress::new(
            self.replies.clone(),
            Phase::Verifying,
            bytes,
            done.clone(),
            self.context.ring.clone(),
        );
        let mut hasher = Sha256::new();
        let mut buffer = vec![0u8; IO_CHUNK];
        let mut left = bytes;
        while left > 0 {
            let take = buffer.len().min(left as usize);
            disk.read_exact(&mut buffer[..take])?;
            hasher.update(&buffer[..take]);
            left -= take as u64;
            done.store(bytes - left, Ordering::Relaxed);
            progress.tick(bytes - left, false);
        }
        progress.tick(bytes, true);
        let sha256 = hex(&hasher.finalize());
        let ok = sha256 == want;
        if ok {
            self.context.set_emmc(Emmc::Verified);
            self.context.ring.show(Look::Done);
        } else {
            self.context.set_emmc(Emmc::Partial);
            self.context.ring.show(Look::Failed);
        }
        Ok(Reply::Verified { ok, sha256 })
    }
}

/// The image as it arrives, read by the write job.
struct ChannelReader {
    rx: Receiver<Vec<u8>>,
    buffer: Vec<u8>,
    at: usize,
    received: Arc<AtomicU64>,
}

impl ChannelReader {
    /// Whether the stream has ended (waits for more when it can come).
    fn at_end(&mut self) -> bool {
        while self.at == self.buffer.len() {
            match self.rx.recv() {
                Ok(next) => {
                    self.received
                        .fetch_add(next.len() as u64, Ordering::Relaxed);
                    self.buffer = next;
                    self.at = 0;
                }
                Err(_) => return true,
            }
        }
        false
    }
}

impl Read for ChannelReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.at_end() {
            return Ok(0);
        }
        let n = out.len().min(self.buffer.len() - self.at);
        out[..n].copy_from_slice(&self.buffer[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

struct Progress {
    replies: SyncSender<Out>,
    phase: Phase,
    of: u64,
    received: Arc<AtomicU64>,
    last: Instant,
    ring: Arc<dyn Show>,
}

impl Progress {
    fn new(
        replies: SyncSender<Out>,
        phase: Phase,
        of: u64,
        received: Arc<AtomicU64>,
        ring: Arc<dyn Show>,
    ) -> Self {
        Self {
            replies,
            phase,
            of,
            received,
            last: Instant::now(),
            ring,
        }
    }

    fn tick(&mut self, written: u64, last: bool) {
        if !last && self.last.elapsed() < PROGRESS_EVERY {
            return;
        }
        self.last = Instant::now();
        // The ring's arc: how much of the image has come in or been read back.
        let share = |done: u64| {
            if self.of == 0 {
                1.0
            } else {
                done as f32 / self.of as f32
            }
        };
        self.ring.show(match self.phase {
            Phase::Writing => Look::Writing(share(self.received.load(Ordering::Relaxed))),
            Phase::Verifying => Look::Verifying(share(written)),
        });
        let progress = Out::Reply(Reply::Progress {
            phase: self.phase,
            received: self.received.load(Ordering::Relaxed),
            of: self.of,
            written,
        });
        // Progress is lossy: one that finds the link full is dropped (the next says more), never waited on, so a
        // slow host never holds up the eMMC. The last one is waited for.
        let _ = if last {
            self.replies.send(progress).map_err(|_| ())
        } else {
            self.replies.try_send(progress).map_err(|_| ())
        };
    }
}

/// The eMMC end of a write: counts and hashes what goes onto it.
struct Sink {
    disk: BufWriter<File>,
    hasher: Sha256,
    written: u64,
    progress: Progress,
}

impl Write for Sink {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let n = self.disk.write(bytes)?;
        self.hasher.update(&bytes[..n]);
        self.written += n as u64;
        self.progress.tick(self.written, false);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.disk.flush()
    }
}

fn write_image(
    mut reader: ChannelReader,
    disk: File,
    progress: Progress,
) -> io::Result<(u64, String)> {
    let mut sink = Sink {
        disk: BufWriter::with_capacity(IO_CHUNK, disk),
        hasher: Sha256::new(),
        written: 0,
        progress,
    };
    io::copy(&mut reader, &mut sink)?;
    sink.disk.flush()?;
    let Sink {
        disk,
        hasher,
        written,
        mut progress,
    } = sink;
    disk.into_inner()
        .map_err(|problem| problem.into_error())?
        .sync_all()?;
    progress.tick(written, true);
    Ok((written, hex(&hasher.finalize())))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A host that takes nothing.
    struct Stuck;

    impl Write for Stuck {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            thread::sleep(Duration::from_secs(3600));
            Ok(0)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// 2026-11-30: a read streamed into an unbounded queue at the eMMC's speed, so a host that stopped taking frames
    /// left the daemon holding the whole read in RAM. The queue takes a few frames, then holds the reader back.
    #[test]
    fn a_host_that_takes_nothing_holds_back_the_reader_after_a_few_frames() {
        let (replies, _writer) = spawn_writer(Stuck, Arc::new(Link::default()));
        let mut queued = 0;
        while queued < 100 {
            match replies.try_send(Out::Data(vec![0; 1 << 20])) {
                Ok(()) => queued += 1,
                Err(_) => break,
            }
            // The writer takes the first frame into its (stuck) write.
            thread::sleep(Duration::from_millis(5));
        }
        assert!(
            queued <= QUEUED_FRAMES + 1,
            "{queued} frames of 1 MiB queued for a host that takes nothing"
        );
    }

    #[test]
    fn a_frame_in_pieces_is_the_same_bytes() {
        let frame: Vec<u8> = (0..100_000u32).map(|i| (i * 7) as u8).collect();
        for piece in [0, 1, 512, 16 << 10, 64 << 10, 1 << 20] {
            let mut out = Vec::new();
            assert!(write_frame(&mut out, &frame, piece, &AtomicBool::new(false)).unwrap());
            assert!(out == frame, "{piece}");
        }
    }
}
