//! End-to-end E3 integration tests:
//! - Two simulated Orion nodes (a gateway node + a running board node) and a simulated USB bus.
//! - Target selection: 0 boards refuses, 1 board auto-selects, 2 boards refuses listing both
//!   with `<gateway>/<port>` paths, explicit selector picks the match.
//! - Detached flash survives client disconnect and completes on reconnect.
//! - Running board sent into USB boot remotely via Orion action appears behind the gateway and
//!   flashes with zero manual steps.

#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use atlas_controller_reach::{
    GatewayBoard, SelectError, attach_flash, list_behind, request_usb_boot, select_target,
    start_flash_by_digest, wait_flash, wait_for_board,
};
use atlas_gateway::job::Flasher;
use atlas_gateway::service::{Config, Gateway};
use atlas_sim_node::SimNode;
use atlas_usb::DeviceSummary;
use atlas_usb::sim::SimBus;
use orion::actions::{Admits, Outcome, Policy, Request};
use orion::provider::ResourceState;
use sha2::{Digest, Sha256};

const BOOT_VID: u16 = 0x0a5c;
const BOOT_PID: u16 = 0x2712;

struct GatedFlasher {
    release: Arc<AtomicBool>,
}

impl Flasher for GatedFlasher {
    fn flash(
        &self,
        _port: &str,
        _image: &Path,
        progress: &mut dyn FnMut(u8, &str) -> bool,
    ) -> Result<(), String> {
        progress(10, "loading");
        while !self.release.load(Ordering::SeqCst) {
            if !progress(50, "writing") {
                return Err("stopped".into());
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        progress(100, "done");
        Ok(())
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-reach-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn run_gateway(
    node: &SimNode,
    bus: SimBus,
    cache: PathBuf,
    release: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
) -> Result<(), String> {
    let orion = node.connect("atlas-gateway").map_err(|e| e.to_string())?;
    let config = Config {
        cache_dir: cache,
        cache_max: 1 << 20,
        catalog: atlas_catalog::embedded().clone(),
    };
    let scan = Box::new(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        rt.block_on(atlas_usb::UsbBus::devices(&bus))
            .unwrap_or_default()
    });
    let mut gateway = Gateway::start(orion, config, scan, Arc::new(GatedFlasher { release }))?;
    while !stop.load(Ordering::SeqCst) {
        gateway.turn(Duration::from_millis(5))?;
    }
    Ok(())
}

fn until(what: &str, mut check: impl FnMut() -> bool) {
    let start = Instant::now();
    while !check() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "timed out waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn target_selection_rules_auto_pick_one_and_refuse_two_with_paths() {
    let empty: Vec<GatewayBoard> = Vec::new();
    assert_eq!(select_target(&empty, None), Err(SelectError::NoneAvailable));

    let one = vec![GatewayBoard {
        gateway_id: "sc-6390".into(),
        gateway_addr: "orion+tcp://172.27.0.1:9200".into(),
        port: "1-2".into(),
        serial: Some("ab12cd34".into()),
        models: vec!["raze".into()],
    }];
    assert_eq!(select_target(&one, None).unwrap().path(), "sc-6390/1-2");
    assert_eq!(
        select_target(&one, Some("ab12cd34")).unwrap().path(),
        "sc-6390/1-2"
    );

    let two = vec![
        one[0].clone(),
        GatewayBoard {
            gateway_id: "sc-6390".into(),
            gateway_addr: "orion+tcp://172.27.0.1:9200".into(),
            port: "1-3".into(),
            serial: Some("ef56gh78".into()),
            models: vec!["raze".into()],
        },
    ];
    let err = select_target(&two, None).unwrap_err();
    let msg = err.to_string();
    std::assert_matches!(err, SelectError::Ambiguous(_), "{err:?}");
    assert!(
        msg.contains("sc-6390/1-2") && msg.contains("sc-6390/1-3"),
        "{msg}"
    );

    assert_eq!(
        select_target(&two, Some("sc-6390/1-3"))
            .unwrap()
            .serial
            .as_deref(),
        Some("ef56gh78")
    );
    assert_eq!(select_target(&two, Some("ef56gh78")).unwrap().port, "1-3");
    std::assert_matches!(
        select_target(&two, Some("missing")),
        Err(SelectError::NotFound { .. })
    );
}

#[test]
fn detached_flash_survives_client_disconnect_and_completes_on_reconnect() {
    let dir = scratch("disconnect");
    let gw_node = SimNode::start(&dir).expect("gateway sim node");
    let bus = SimBus::new();
    let stop = Arc::new(AtomicBool::new(false));
    let release = Arc::new(AtomicBool::new(false));

    let image = b"simulated board image payload".to_vec();
    let digest = hex::encode(Sha256::digest(&image));
    let cache = dir.join("cache");
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::write(cache.join(format!("{digest}.img")), &image).unwrap();

    std::thread::scope(|scope| {
        let _stop = std::mem::DropGuard::new(stop.clone(), |flag| {
            flag.store(true, Ordering::SeqCst);
        });
        let handle = scope.spawn(|| {
            run_gateway(
                &gw_node,
                bus.clone(),
                cache.clone(),
                release.clone(),
                stop.clone(),
            )
        });

        bus.attach(DeviceSummary::new("1-2", BOOT_VID, BOOT_PID).with_serial("e5226d57"));
        let client_a = gw_node.connect("client-a").unwrap();
        until("board published behind gateway", || {
            list_behind(&client_a, "sc-1", "local")
                .map(|b| b.len() == 1)
                .unwrap_or(false)
        });

        let boards = list_behind(&client_a, "sc-1", "local").unwrap();
        let target = select_target(&boards, None).unwrap();
        assert_eq!(target.path(), "sc-1/1-2");

        let (run, detached) =
            start_flash_by_digest(&client_a, &target.port, &digest, Duration::from_secs(30))
                .expect("start detached flash");

        // Disconnect original client mid-flash.
        drop(run);
        drop(client_a);

        // Allow flash to finish while no client is attached.
        std::thread::sleep(Duration::from_millis(20));
        release.store(true, Ordering::SeqCst);

        // Reconnect with a brand-new client and read outcome.
        let client_b = gw_node.connect("client-b").unwrap();
        let reattached = attach_flash(&client_b, detached.handle).expect("reattach");
        let finished = wait_flash(reattached, Duration::from_secs(10), |_| {}).expect("finished");
        assert_eq!(finished.outcome, Outcome::Succeeded);

        stop.store(true, Ordering::SeqCst);
        handle.join().unwrap().unwrap();
    });

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn running_board_sent_into_usb_boot_remotely_appears_behind_gateway_and_flashes() {
    let gw_dir = scratch("two-nodes-gw");
    let board_dir = scratch("two-nodes-board");
    let gw_node = SimNode::start(&gw_dir).expect("gateway sim node");
    let board_node = SimNode::start(&board_dir).expect("board sim node");
    let bus = SimBus::new();
    let stop = Arc::new(AtomicBool::new(false));
    let release = Arc::new(AtomicBool::new(true));

    let image = b"remote reboot then flash payload".to_vec();
    let digest = hex::encode(Sha256::digest(&image));
    let cache = gw_dir.join("cache");
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::write(cache.join(format!("{digest}.img")), &image).unwrap();

    std::thread::scope(|scope| {
        let _stop = std::mem::DropGuard::new(stop.clone(), |flag| {
            flag.store(true, Ordering::SeqCst);
        });
        let gw_handle = scope.spawn(|| {
            run_gateway(
                &gw_node,
                bus.clone(),
                cache.clone(),
                release.clone(),
                stop.clone(),
            )
        });

        // Simulated running board provider offering `board.usb-boot`: when invoked, attaches
        // the board to the gateway's USB bus in boot ROM mode.
        let board_bus = bus.clone();
        let board_stop = stop.clone();
        let board_ready = Arc::new(AtomicBool::new(false));
        let board_ready_bg = board_ready.clone();
        let board_node_ref = &board_node;
        let board_handle = scope.spawn(move || -> Result<(), String> {
            let orion = board_node_ref
                .connect("board-provider")
                .map_err(|e| e.to_string())?;
            let mut desc = orion
                .provider()
                .resource("board", "atlas.sim-board")
                .map_err(|e| e.to_string())?;
            desc.action(
                "usb-boot",
                "Restart into USB boot",
                Policy::new(Admits::ROOT.and(Admits::OPERATOR)),
            )
            .map_err(|e| e.to_string())?;
            let mut res = desc
                .publish(ResourceState::Ready)
                .map_err(|e| e.to_string())?;
            board_ready_bg.store(true, Ordering::SeqCst);
            while !board_stop.load(Ordering::SeqCst) {
                let _ = orion.pump(Duration::from_millis(5));
                if let Some(reg) = res.requests()
                    && let Some(Request::Run { call, .. }) =
                        reg.poll().map_err(|e| e.to_string())?
                {
                    let _ = reg.finish(call, Outcome::Succeeded, &[], "rebooting into USB boot");
                    board_bus.attach(
                        DeviceSummary::new("1-4", BOOT_VID, BOOT_PID).with_serial("deadbeef"),
                    );
                }
            }
            Ok(())
        });

        until("board provider ready", || {
            board_ready.load(Ordering::SeqCst)
        });

        // 1. Send running board into USB boot over Orion.
        let board_client = board_node.connect("atlas").unwrap();
        request_usb_boot(
            &board_client,
            "board",
            "board.usb-boot",
            Duration::from_secs(5),
        )
        .expect("usb-boot succeeded");

        // 2. Wait for it to appear behind the gateway.
        let gw_client = gw_node.connect("atlas").unwrap();
        let found = wait_for_board(
            &gw_client,
            "sc-bench",
            "local",
            Some("deadbeef"),
            Duration::from_secs(10),
        )
        .expect("board appeared behind gateway");
        assert_eq!(found.path(), "sc-bench/1-4");

        // 3. Flash it through the gateway.
        let (run, detached) =
            start_flash_by_digest(&gw_client, &found.port, &digest, Duration::from_secs(30))
                .expect("start flash");
        // The flasher runs straight through here, so its progress can all come before the handle
        // does: it is then in `detached.progress`, not in what `wait_flash` sees.
        let mut saw_progress = detached.progress.is_some();
        let finished = wait_flash(run, Duration::from_secs(10), |_| {
            saw_progress = true;
        })
        .expect("flash completed");
        assert_eq!(finished.outcome, Outcome::Succeeded);
        assert!(saw_progress);

        stop.store(true, Ordering::SeqCst);
        gw_handle.join().unwrap().unwrap();
        board_handle.join().unwrap().unwrap();
    });

    let _ = std::fs::remove_dir_all(&gw_dir);
    let _ = std::fs::remove_dir_all(&board_dir);
}
