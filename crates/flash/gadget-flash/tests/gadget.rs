//! The storage-gadget seams in the flow, against a host whose gadget disk is a file: the real disk pipeline writes
//! it and reads it back, and the host's answers are scripted (when the gadget comes up, a read-back that goes wrong
//! once, a board that never comes back).

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use atlas_disk::{Acknowledgement, Disk, DiskError, DiskSource, Guard, Platform, Proof, RawDisk};
use atlas_flash_flow::{
    Control, Flow, FlowEnd, FlowView, ImagePlan, Loaded, Say, StepError, StepKey, StepState,
    Stream, Target,
};
use atlas_gadget_flash::{Gadget, GadgetFlash, GadgetHost, Medium, NoGadget};
use sha2::{Digest, Sha256};

const DISK_BYTES: u64 = 4 << 20;
const WAIT: Duration = Duration::from_secs(30);

fn temp(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("atlas-gadget-flash-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

struct FileRaw(File);

impl RawDisk for FileRaw {
    fn write_at(&mut self, offset: u64, data: &[u8]) -> io::Result<()> {
        self.0.seek(SeekFrom::Start(offset))?;
        self.0.write_all(data)
    }
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
        self.0.seek(SeekFrom::Start(offset))?;
        self.0.read_exact(buf)
    }
    fn sync(&mut self) -> io::Result<()> {
        self.0.sync_data()
    }
}

/// The gadget's disk as the pipeline sees it: one file.
struct FilePlatform {
    disk: Disk,
}

impl DiskSource for FilePlatform {
    fn disks(&self) -> Result<Vec<Disk>, DiskError> {
        Ok(vec![self.disk.clone()])
    }
}

impl Platform for FilePlatform {
    fn name(&self) -> &'static str {
        "test file"
    }
    fn proof(&self) -> Proof {
        Proof::Proven
    }
    fn prepare(&self, _disk: &Disk) -> Result<Guard, DiskError> {
        Ok(Box::new(()))
    }
    fn open(&self, disk: &Disk) -> Result<Box<dyn RawDisk>, DiskError> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&disk.path)
            .map_err(|error| DiskError::Busy(disk.name.clone(), error.to_string()))?;
        Ok(Box::new(FileRaw(file)))
    }
    fn finish(&self, _disk: &Disk, mut raw: Box<dyn RawDisk>) -> Result<(), DiskError> {
        raw.sync()
            .map_err(|error| DiskError::Finish(error.to_string()))
    }
}

struct Host {
    node: PathBuf,
    /// The gadget shows up from this look on (counted from 1).
    gadget_from_look: u32,
    looks: AtomicU32,
    /// The next read-back reads one byte wrong.
    bad_read_back: AtomicBool,
    writes_opened: AtomicU32,
    /// Opt-in residual wipe (`--wipe`).
    wipe: bool,
    /// The board comes back with this slot after the restart; `None`: it never comes back.
    comes_back: Option<String>,
    restarted: AtomicBool,
    written: Mutex<Option<atlas_gadget_flash::Written>>,
}

impl Host {
    fn new(dir: &Path) -> Self {
        let node = dir.join("gadget.disk");
        File::create(&node).unwrap().set_len(DISK_BYTES).unwrap();
        Self {
            node,
            gadget_from_look: 1,
            looks: AtomicU32::new(0),
            bad_read_back: AtomicBool::new(false),
            writes_opened: AtomicU32::new(0),
            wipe: false,
            comes_back: Some(SLOT.to_owned()),
            restarted: AtomicBool::new(false),
            written: Mutex::new(None),
        }
    }

    fn gadget(&self) -> Gadget {
        Gadget {
            name: "sdz".into(),
            node: self.node.clone(),
            port: target().port,
            serial: "fffe0123456789ab".into(),
            size_bytes: DISK_BYTES,
            removable: true,
        }
    }
}

const SLOT: &str = "demo-base-2026.1.0-dev.1-0000000";

#[async_trait]
impl GadgetHost for Host {
    fn family(&self) -> &str {
        "rpi"
    }
    fn label(&self) -> &str {
        "Raspberry Pi USB boot"
    }
    async fn boot(&self, target: &Target, say: &Say<'_>) -> Result<Option<Loaded>, StepError> {
        say(format!(
            "boot: sent the gadget's boot files to USB {}",
            target.port
        ));
        Ok(Some(Loaded {
            words: "the boot ROM took the storage gadget's boot files".into(),
            facts: Vec::new(),
        }))
    }
    async fn gadget(&self, _target: &Target) -> Result<Option<Gadget>, StepError> {
        let look = self.looks.fetch_add(1, Ordering::SeqCst) + 1;
        Ok((look >= self.gadget_from_look).then(|| self.gadget()))
    }
    fn medium(&self, gadget: &Gadget) -> Result<Medium, StepError> {
        self.writes_opened.fetch_add(1, Ordering::SeqCst);
        Ok(Medium {
            platform: Arc::new(FilePlatform {
                disk: Disk {
                    path: gadget.node.clone(),
                    name: gadget.name.clone(),
                    size_bytes: gadget.size_bytes,
                    vendor: None,
                    model: None,
                    serial: Some(gadget.serial.clone()),
                    removable: true,
                    usb: true,
                    usb_port: Some(gadget.port.clone()),
                    bus: None,
                    system: false,
                    mount_points: Vec::new(),
                },
            }),
            disk: Disk {
                path: gadget.node.clone(),
                name: gadget.name.clone(),
                size_bytes: gadget.size_bytes,
                vendor: None,
                model: None,
                serial: Some(gadget.serial.clone()),
                removable: true,
                usb: true,
                usb_port: Some(gadget.port.clone()),
                bus: None,
                system: false,
                mount_points: Vec::new(),
            },
            acknowledgement: Acknowledgement::Given,
        })
    }
    fn read_back(&self, gadget: &Gadget, len: u64) -> Result<String, String> {
        let mut bytes = vec![0u8; usize::try_from(len).unwrap()];
        File::open(&gadget.node)
            .and_then(|mut file| file.read_exact(&mut bytes))
            .map_err(|error| error.to_string())?;
        if self.bad_read_back.swap(false, Ordering::SeqCst) {
            bytes[0] ^= 0xff;
        }
        Ok(hex(&Sha256::digest(&bytes)))
    }
    async fn restart(&self, gadget: &Gadget, say: &Say<'_>) -> Result<(), StepError> {
        self.restarted.store(true, Ordering::SeqCst);
        say(format!(
            "restart: asked {} to start its new image",
            gadget.name
        ));
        Ok(())
    }
    async fn running(&self, _target: &Target, slot: &str) -> Result<Option<String>, StepError> {
        Ok(match &self.comes_back {
            Some(back) if self.restarted.load(Ordering::SeqCst) && back == slot => {
                Some(format!("the board runs {slot}"))
            }
            _ => None,
        })
    }
    fn wrote(&self, _gadget: &Gadget, written: &atlas_gadget_flash::Written) {
        *self.written.lock().unwrap() = Some(written.clone());
    }
    fn wipe(&self) -> bool {
        self.wipe
    }
    fn wipe_tail(
        &self,
        gadget: &Gadget,
        from: u64,
        say: &dyn Fn(String),
        _progress: &dyn Fn(atlas_flash_flow::WriteProgress),
        cancel: &AtomicBool,
    ) -> Result<u64, StepError> {
        if cancel.load(Ordering::SeqCst) {
            return Err(StepError::Cancelled);
        }
        if from >= gadget.size_bytes {
            return Ok(0);
        }
        let len = gadget.size_bytes - from;
        let mut file = OpenOptions::new()
            .write(true)
            .open(&gadget.node)
            .map_err(|e| StepError::Again(e.to_string()))?;
        file.seek(SeekFrom::Start(from))
            .map_err(|e| StepError::Again(e.to_string()))?;
        let zeros = vec![0u8; usize::try_from(len).unwrap()];
        file.write_all(&zeros)
            .map_err(|e| StepError::Again(e.to_string()))?;
        file.sync_all()
            .map_err(|e| StepError::Again(e.to_string()))?;
        say(format!("wipe: zeroed {len} residual bytes"));
        Ok(len)
    }
}

fn target() -> Target {
    Target {
        key: "rpi:0123456789ab".into(),
        board: "demo".into(),
        family: "rpi".into(),
        port: "3-4.2".into(),
    }
}

fn image(dir: &Path) -> (ImagePlan, Vec<u8>) {
    let bytes: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    let file = dir.join("demo.img");
    std::fs::write(&file, &bytes).unwrap();
    (
        ImagePlan {
            file: file.display().to_string(),
            board: "demo".into(),
            slot: SLOT.into(),
            raw_size: bytes.len() as u64,
            sha256: String::new(),
            stream: Stream::Raw,
            signature: None,
        },
        bytes,
    )
}

struct Run {
    flow: Arc<Flow>,
    control: Control,
    seen: Arc<Mutex<Vec<FlowView>>>,
}

fn run_with(host: Arc<Host>, image: ImagePlan) -> Run {
    let gadget =
        GadgetFlash::with_wait(host, Duration::from_millis(300), Duration::from_millis(10));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let saw = Arc::clone(&seen);
    let flow = Flow::new(
        target(),
        image,
        gadget.clone(),
        gadget.clone(),
        gadget,
        Arc::new(move |view: &FlowView| saw.lock().unwrap().push(view.clone())),
    )
    .with_backoff(Duration::from_millis(10), Duration::from_millis(40));
    Run {
        flow: Arc::new(flow),
        control: Control::new(),
        seen,
    }
}

impl Run {
    async fn until(&self, what: &str, done: impl Fn(&FlowView) -> bool) {
        tokio::time::timeout(WAIT, async {
            loop {
                if done(&self.flow.view()) {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("{what}: {:#?}", self.flow.view()));
    }

    fn log(&self) -> Vec<String> {
        self.flow
            .view()
            .log
            .into_iter()
            .map(|line| line.text)
            .collect()
    }
}

#[tokio::test]
async fn the_gadget_is_booted_found_written_read_back_and_the_board_comes_back_with_the_slot() {
    let dir = temp("happy");
    let mut host = Host::new(&dir);
    host.gadget_from_look = 3;
    let host = Arc::new(host);
    let (plan, bytes) = image(&dir);
    let run = run_with(Arc::clone(&host), plan);

    let end = run.flow.run(&run.control).await;

    assert_eq!(
        end,
        FlowEnd::Booted {
            slot: SLOT.into(),
            words: format!("the board runs {SLOT}"),
        }
    );
    let mut on_disk = vec![0u8; bytes.len()];
    File::open(&host.node)
        .unwrap()
        .read_exact(&mut on_disk)
        .unwrap();
    assert!(on_disk == bytes, "the gadget's disk holds the image");
    let log = run.log();
    for want in [
        "boot: done; waiting up to 0 s for the storage gadget on USB 3-4.2",
        "verify: ",
        "restart: asked sdz",
    ] {
        assert!(
            log.iter().any(|line| line.starts_with(want)),
            "{want} in {log:#?}"
        );
    }
    assert!(
        log.iter().any(|line| line.starts_with("board: storage gadget sdz on USB 3-4.2 (serial fffe0123456789ab), 4194304 bytes, after ")),
        "{log:#?}"
    );
    // The page saw the board's phases: writing, then the read-back.
    let phases: Vec<_> = run
        .seen
        .lock()
        .unwrap()
        .iter()
        .filter_map(|view| match view.step(StepKey::Write) {
            StepState::Running {
                progress: Some(progress),
                ..
            } => Some(progress.phase),
            _ => None,
        })
        .collect();
    assert!(
        phases.first() == Some(&atlas_flash_flow::WritePhase::Writing),
        "{phases:?}"
    );
    assert!(
        phases.last() == Some(&atlas_flash_flow::WritePhase::Verifying),
        "{phases:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_read_back_that_does_not_match_waits_for_the_person_and_retry_writes_it_all_again() {
    let dir = temp("mismatch");
    let host = Arc::new(Host::new(&dir));
    host.bad_read_back.store(true, Ordering::SeqCst);
    let (plan, _) = image(&dir);
    let run = Arc::new(run_with(Arc::clone(&host), plan));
    let running = {
        let run = Arc::clone(&run);
        tokio::spawn(async move { run.flow.run(&run.control).await })
    };

    run.until("the write is refused", |view| {
        matches!(view.step(StepKey::Write), StepState::Refused { .. })
    })
    .await;
    let StepState::Refused { error, .. } = run.flow.view().step(StepKey::Write).clone() else {
        unreachable!()
    };
    assert!(error.starts_with("READ-BACK MISMATCH: "), "{error}");
    // Refused waits for the person: nothing is written again by itself.
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(host.writes_opened.load(Ordering::SeqCst), 1);

    run.control.retry_now();
    let end = tokio::time::timeout(WAIT, running).await.unwrap().unwrap();
    std::assert_matches!(end, FlowEnd::Booted { .. }, "{end:?}");
    assert_eq!(
        host.writes_opened.load(Ordering::SeqCst),
        2,
        "Retry wrote it all again"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_board_that_never_comes_back_is_watched_on_and_says_how_long_since_its_restart() {
    let dir = temp("never");
    let mut host = Host::new(&dir);
    host.comes_back = None;
    let host = Arc::new(host);
    let (plan, _) = image(&dir);
    let run = Arc::new(run_with(Arc::clone(&host), plan));
    let running = {
        let run = Arc::clone(&run);
        tokio::spawn(async move { run.flow.run(&run.control).await })
    };

    run.until("the first boot is tried a third time", |view| {
        matches!(view.step(StepKey::Boot), StepState::Retrying { attempt, .. } if *attempt >= 3)
    })
    .await;
    let StepState::Retrying { error, .. } = run.flow.view().step(StepKey::Boot).clone() else {
        unreachable!()
    };
    assert!(
        error.starts_with(&format!("the board has not come back running {SLOT}: "))
            && error.ends_with(" s since its restart"),
        "{error}"
    );
    run.control.cancel();
    let end = tokio::time::timeout(WAIT, running).await.unwrap().unwrap();
    assert_eq!(
        end,
        FlowEnd::Cancelled {
            step: StepKey::Boot
        }
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_gadget_that_never_comes_up_is_tried_again_in_the_clis_words() {
    let dir = temp("nogadget");
    let mut host = Host::new(&dir);
    host.gadget_from_look = u32::MAX;
    let host = Arc::new(host);
    let (plan, _) = image(&dir);
    let run = Arc::new(run_with(Arc::clone(&host), plan));
    let running = {
        let run = Arc::clone(&run);
        tokio::spawn(async move { run.flow.run(&run.control).await })
    };

    run.until("the flasher step is retrying", |view| {
        matches!(view.step(StepKey::Flasher), StepState::Retrying { .. })
    })
    .await;
    let StepState::Retrying { error, .. } = run.flow.view().step(StepKey::Flasher).clone() else {
        unreachable!()
    };
    assert_eq!(
        error,
        "the board took the boot files but no storage gadget with a serial ending in 0123456789ab came up on USB 3-4.2 within 0 s"
    );
    run.control.cancel();
    tokio::time::timeout(WAIT, running).await.unwrap().unwrap();
    assert_eq!(host.writes_opened.load(Ordering::SeqCst), 0);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_family_with_no_gadget_is_refused_at_step_four_after_its_loader() {
    let dir = temp("rockchip");
    let host = Arc::new(Host::new(&dir));
    let (plan, _) = image(&dir);
    let loader =
        GadgetFlash::with_wait(host, Duration::from_millis(300), Duration::from_millis(10));
    let none = Arc::new(NoGadget {
        label: "Rockchip maskrom".into(),
    });
    let flow = Arc::new(
        Flow::new(
            target(),
            plan,
            loader,
            none.clone(),
            none,
            Arc::new(|_: &FlowView| {}),
        )
        .with_backoff(Duration::from_millis(10), Duration::from_millis(40)),
    );
    let control = Control::new();
    let running = {
        let (flow, control) = (Arc::clone(&flow), control.clone());
        tokio::spawn(async move { flow.run(&control).await })
    };
    tokio::time::timeout(WAIT, async {
        while !matches!(
            flow.view().step(StepKey::Flasher),
            StepState::Refused { .. }
        ) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let view = flow.view();
    std::assert_matches!(view.step(StepKey::Loader), StepState::Done { .. });
    let StepState::Refused { error, .. } = view.step(StepKey::Flasher).clone() else {
        unreachable!()
    };
    assert_eq!(
        error,
        "this build has no storage gadget or flasher image for a Rockchip maskrom; the loader ran in RAM and nothing was written"
    );
    control.cancel();
    tokio::time::timeout(WAIT, running).await.unwrap().unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn default_flash_leaves_residual_tail_untouched_while_opt_in_wipe_zeroes_it() {
    // 1. Default (wipe = false): residual tail bytes past the compact image stay untouched.
    let dir_fast = temp("no-wipe");
    let host_fast = Arc::new(Host::new(&dir_fast));
    std::fs::write(
        &host_fast.node,
        vec![0xA5u8; usize::try_from(DISK_BYTES).unwrap()],
    )
    .unwrap();
    let (plan_fast, bytes) = image(&dir_fast);
    let run_fast = run_with(Arc::clone(&host_fast), plan_fast);
    let end = tokio::time::timeout(WAIT, run_fast.flow.run(&run_fast.control))
        .await
        .unwrap();
    std::assert_matches!(end, FlowEnd::Booted { .. }, "{end:?}");
    let disk_fast = std::fs::read(&host_fast.node).unwrap();
    assert_eq!(&disk_fast[..bytes.len()], bytes.as_slice());
    assert!(disk_fast[bytes.len()..].iter().all(|&b| b == 0xA5));
    assert_eq!(
        host_fast
            .written
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .wiped_bytes,
        0
    );
    let _ = std::fs::remove_dir_all(dir_fast);

    // 2. Opt-in wipe (wipe = true): every residual byte from image_len..DISK_BYTES is zeroed.
    let dir_wipe = temp("with-wipe");
    let mut host_wipe = Host::new(&dir_wipe);
    host_wipe.wipe = true;
    let host_wipe = Arc::new(host_wipe);
    std::fs::write(
        &host_wipe.node,
        vec![0xA5u8; usize::try_from(DISK_BYTES).unwrap()],
    )
    .unwrap();
    let (plan_wipe, bytes) = image(&dir_wipe);
    let run_wipe = run_with(Arc::clone(&host_wipe), plan_wipe);
    let end = tokio::time::timeout(WAIT, run_wipe.flow.run(&run_wipe.control))
        .await
        .unwrap();
    std::assert_matches!(end, FlowEnd::Booted { .. }, "{end:?}");
    let disk_wipe = std::fs::read(&host_wipe.node).unwrap();
    assert_eq!(&disk_wipe[..bytes.len()], bytes.as_slice());
    assert!(
        disk_wipe[bytes.len()..].iter().all(|&b| b == 0),
        "expected residual tail to be completely zeroed"
    );
    assert_eq!(
        host_wipe
            .written
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .wiped_bytes,
        DISK_BYTES - bytes.len() as u64
    );
    let _ = std::fs::remove_dir_all(dir_wipe);
}
