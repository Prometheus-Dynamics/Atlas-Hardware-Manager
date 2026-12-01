//! The gateway on a simulated Orion node, with a simulated USB bus behind it. The gateway runs on its own
//! thread (as it runs in its own process); the test thread is the client, and comes and goes.

#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use atlas_gateway::job::Flasher;
use atlas_gateway::service::{Config, Gateway};
use atlas_sim_node::SimNode;
use atlas_usb::DeviceSummary;
use atlas_usb::sim::SimBus;
use orion::actions::{ActionCall, Outcome, Target};
use sha2::{Digest, Sha256};

const BOOT_VID: u16 = 0x0a5c;
const BOOT_PID: u16 = 0x2712;

/// A flasher that finishes when the test releases it, and not before.
struct Gate {
    release: Arc<AtomicBool>,
}

impl Flasher for Gate {
    fn flash(
        &self,
        _port: &str,
        _image: &Path,
        progress: &mut dyn FnMut(u8, &str) -> bool,
    ) -> Result<(), String> {
        progress(10, "loading");
        while !self.release.load(Ordering::SeqCst) {
            if !progress(50, "waiting for the board") {
                return Err("stopped".into());
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        progress(100, "done");
        Ok(())
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-gateway-svc-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Runs the gateway on `node` in its own thread until `stop` is set, with `bus` as its USB.
fn gateway_thread<'scope>(
    scope: &'scope std::thread::Scope<'scope, '_>,
    node: &'scope SimNode,
    bus: SimBus,
    cache: PathBuf,
    release: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
) -> std::thread::ScopedJoinHandle<'scope, Result<(), String>> {
    scope.spawn(move || {
        let result = run_gateway(node, bus, cache, release, stop);
        if let Err(why) = &result {
            eprintln!("gateway thread: {why}");
        }
        result
    })
}

fn run_gateway(
    node: &SimNode,
    bus: SimBus,
    cache: PathBuf,
    release: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
) -> Result<(), String> {
    {
        let orion = node.connect("atlas-gateway").map_err(|e| e.to_string())?;
        let catalog = atlas_catalog::embedded().clone();
        let scan = Box::new(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap();
            rt.block_on(atlas_usb::UsbBus::devices(&bus))
                .unwrap_or_default()
        });
        let config = Config {
            cache_dir: cache,
            cache_max: 1 << 20,
            catalog,
        };
        let mut gateway = Gateway::start(orion, config, scan, Arc::new(Gate { release }))?;
        while !stop.load(Ordering::SeqCst) {
            gateway.turn(Duration::from_millis(5))?;
        }
        Ok(())
    }
}

/// Sets the gateway's stop flag when dropped, so a failing test does not leave the gateway thread running
/// (the scope would wait for it).
struct StopOnDrop(Arc<AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// Waits (on the test thread) until `check` holds, or fails after a few seconds. If the gateway's
/// thread ends first, its error is the failure.
fn until(
    what: &str,
    gateway: &std::thread::ScopedJoinHandle<'_, Result<(), String>>,
    mut check: impl FnMut() -> bool,
) {
    let start = Instant::now();
    while !check() {
        assert!(
            !gateway.is_finished(),
            "the gateway stopped while waiting for {what}"
        );
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "timed out waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_board_in_usb_boot_is_a_resource_while_it_is_plugged_in() {
    let dir = scratch("resource");
    let node = SimNode::start(&dir).expect("a node");
    let bus = SimBus::new();
    let stop = Arc::new(AtomicBool::new(false));
    let release = Arc::new(AtomicBool::new(false));
    std::thread::scope(|scope| {
        let handle = gateway_thread(
            scope,
            &node,
            bus.clone(),
            dir.join("cache"),
            release,
            stop.clone(),
        );
        let _stop = StopOnDrop(stop.clone());
        let client = node.connect("client").unwrap();

        bus.attach(DeviceSummary::new("1-2", BOOT_VID, BOOT_PID).with_serial("ab12"));
        until("the board to be published", &handle, || {
            client
                .resources("usb-boot.")
                .map(|found| found.len() == 1)
                .unwrap_or(false)
        });
        let found = client.resources("usb-boot.").unwrap();
        assert_eq!(found[0].name, "usb-boot.1-2");
        assert_eq!(found[0].kind, "atlas.usb-boot");

        bus.detach("1-2");
        until("the board to be withdrawn", &handle, || {
            client
                .resources("usb-boot.")
                .map(|found| found.is_empty())
                .unwrap_or(false)
        });

        stop.store(true, Ordering::SeqCst);
        handle.join().unwrap().unwrap();
    });
}

#[test]
fn an_image_in_the_cache_is_flashed_and_the_flash_outlives_the_client_that_asked() {
    let dir = scratch("flash");
    let node = SimNode::start(&dir).expect("a node");
    let bus = SimBus::new();
    let stop = Arc::new(AtomicBool::new(false));
    let release = Arc::new(AtomicBool::new(false));
    let image = b"an image for the board, a few bytes long".to_vec();
    let digest: [u8; 32] = Sha256::digest(&image).into();
    let hex = hex::encode(digest);
    // The image is in the gateway's cache already. (The sim node refuses the file receiver, so the
    // push path is not run here: see the receiver's tests in pure.rs.)
    let cache = dir.join("cache");
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::write(cache.join(format!("{hex}.img")), &image).unwrap();

    std::thread::scope(|scope| {
        let handle = gateway_thread(
            scope,
            &node,
            bus.clone(),
            cache.clone(),
            release.clone(),
            stop.clone(),
        );
        let _stop = StopOnDrop(stop.clone());
        bus.attach(DeviceSummary::new("1-2", BOOT_VID, BOOT_PID));
        let client = node.connect("client-a").unwrap();
        until("the board", &handle, || {
            client
                .resources("usb-boot.1-2")
                .map(|f| f.len() == 1)
                .unwrap_or(false)
        });

        // A flash asked of the gateway, detached, with a deadline far off.
        let args = format!(r#"{{"port":"1-2","digest":"{hex}","deadline_ms":60000}}"#);
        let mut run = client
            .run(&ActionCall {
                name: "gateway.flash",
                target: Target::Resource("gateway".parse().unwrap()),
                args: args.as_bytes(),
                deadline_ms: 60_000,
                detached: true,
            })
            .expect("the flash is asked");
        // Wait until the gateway has started it (its first progress). The run's handle is told then.
        let started = Instant::now();
        while !matches!(
            run.poll().expect("progress"),
            Some(orion::actions::Update::Doing(_))
        ) {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "the flash never started"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        let handle_of_run = run.handle().expect("the gateway names the run");
        drop(run);
        drop(client);

        // The client is gone. The flash is still running on the gateway until it is released.
        std::thread::sleep(Duration::from_millis(30));
        release.store(true, Ordering::SeqCst);

        // A new session reads the result of the run it did not start.
        let next = node.connect("client-b").unwrap();
        let mut again = next
            .attach_handle(handle_of_run)
            .expect("the run is found again");
        let finished = again.finish(Duration::from_secs(10)).expect("the result");
        assert_eq!(
            finished.outcome,
            Outcome::Succeeded,
            "{:?}",
            finished.detail
        );

        stop.store(true, Ordering::SeqCst);
        handle.join().unwrap().unwrap();
    });
}

#[test]
fn a_flash_with_no_board_or_no_image_is_refused_with_the_reason() {
    let dir = scratch("refused");
    let node = SimNode::start(&dir).expect("a node");
    let bus = SimBus::new();
    let stop = Arc::new(AtomicBool::new(false));
    let release = Arc::new(AtomicBool::new(true));
    std::thread::scope(|scope| {
        let handle = gateway_thread(
            scope,
            &node,
            bus.clone(),
            dir.join("cache"),
            release,
            stop.clone(),
        );
        let _stop = StopOnDrop(stop.clone());
        bus.attach(DeviceSummary::new("1-2", BOOT_VID, BOOT_PID));
        let client = node.connect("client").unwrap();
        until("the board", &handle, || {
            client
                .resources("usb-boot.1-2")
                .map(|f| f.len() == 1)
                .unwrap_or(false)
        });
        let digest = hex::encode([9_u8; 32]);
        for (args, why) in [
            (
                format!(r#"{{"port":"9-9","digest":"{digest}"}}"#),
                "no board in USB boot",
            ),
            (
                format!(r#"{{"port":"1-2","digest":"{digest}"}}"#),
                "not in the gateway's cache",
            ),
        ] {
            let mut run = client
                .run(&ActionCall {
                    name: "gateway.flash",
                    target: Target::Resource("gateway".parse().unwrap()),
                    args: args.as_bytes(),
                    deadline_ms: 0,
                    detached: false,
                })
                .expect("asked");
            let finished = run.finish(Duration::from_secs(10)).expect("answered");
            assert_eq!(finished.outcome, Outcome::Rejected, "{:?}", finished.detail);
            assert!(finished.detail.contains(why), "{:?}", finished.detail);
        }
        stop.store(true, Ordering::SeqCst);
        handle.join().unwrap().unwrap();
    });
}
