//! The core against the simulated devices: what the window is given, with no window.
#![cfg(feature = "sim")]

use std::time::Duration;

use atlas_app::paths::Dirs;
use atlas_app::{Core, Mode, Options};
use atlas_jobs::ScanConfig;
use serde_json::{Value, json};

fn quick() -> ScanConfig {
    ScanConfig {
        tick: Duration::from_millis(10),
        interval: Duration::from_millis(40),
        ..ScanConfig::default()
    }
}

fn options(root: &std::path::Path) -> Options {
    Options {
        scan: quick(),
        ..Options::new(Some(Dirs::under(root)), Mode::Sim)
    }
}

fn devices(core: &Core) -> Vec<Value> {
    core.topics()["inventory"]["devices"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// Waits for the core to say what `ready` asks for. The wait ends on the update that makes it
/// true, never on a fixed delay; the limit only fails a test that would otherwise hang.
async fn until(core: &Core, ready: impl Fn(&Core) -> bool) {
    let mut updates = core.subscribe();
    let wait = async {
        while !ready(core) {
            let _ = updates.recv().await;
        }
    };
    tokio::time::timeout(Duration::from_secs(20), wait)
        .await
        .unwrap_or_else(|_| {
            panic!(
                "the core never reached the state the test waits for; flash: {}, jobs: {}",
                core.topics().get("flash").cloned().unwrap_or_default(),
                core.topics().get("jobs").cloned().unwrap_or_default()
            )
        });
}

fn presence(core: &Core, id: &str) -> Option<String> {
    devices(core)
        .iter()
        .find(|device| device["id"] == id)
        .map(|device| device["presence"].as_str().unwrap_or_default().to_owned())
}

const NODE: &str = "simulated:0123456789abcdef";
const OLD: &str = "sim-bench:SIM-OLD-1";
const RECOVERY: &str = "sim-bench:SIM-REC-1";

fn online(core: &Core) -> usize {
    devices(core)
        .iter()
        .filter(|device| device["presence"] == "online")
        .count()
}

/// The demo world's names, by record: the world names each record a moment after it is found.
const NAMES: [(&str, &str); 6] = [
    (NODE, "bench-a"),
    ("rockchip-maskrom:usb-1-3", "bench-b"),
    (RECOVERY, "bench-c"),
    (OLD, "old-bench"),
    ("systemcore:9999", "sc-practice"),
    ("frc-radio:9999", "field-radio"),
];

/// The demo world as it settles: seven records, each named, the old board unplugged once it was
/// seen, and the node followed over USB. A test that acted before the last of these saw it land
/// after its own change: the node's "now followed over usb-1-2", or its "renamed to bench-a"
/// (2026-11-24 and 2026-11-27, docs/flakes.md `scan-settled-node-link`).
async fn settled(core: &Core) {
    until(core, |core| {
        let devices = devices(core);
        let named = NAMES.iter().all(|(id, name)| {
            devices
                .iter()
                .any(|device| device["id"] == *id && device["name"] == *name)
        });
        devices.len() == 7
            && online(core) == 6
            && named
            && presence(core, OLD).as_deref() == Some("offline")
            && devices
                .iter()
                .any(|device| device["id"] == NODE && device["identity"]["link"] == "usb-1-2")
    })
    .await;
}

fn device(core: &Core, id: &str) -> Value {
    devices(core)
        .into_iter()
        .find(|device| device["id"] == id)
        .unwrap_or_else(|| panic!("no record {id}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn the_scan_fills_the_inventory_and_a_device_that_leaves_goes_offline_and_returns() {
    let dir = tempfile::tempdir().unwrap();
    let core = Core::open(options(dir.path())).await;
    settled(&core).await;
    until(&core, |core| {
        core.topics()["scan"]["first_round_done"] == true
    })
    .await;

    atlas_app::call::call(
        &core,
        "sim.set_online",
        json!({ "id": RECOVERY, "online": false }),
    )
    .await
    .unwrap();
    until(&core, |core| {
        presence(core, RECOVERY).as_deref() == Some("offline")
    })
    .await;
    // The others are untouched: one device leaving never takes its neighbours with it.
    assert_eq!(online(&core), 5);
    let activity = core.topics()["inventory"]["activity"].clone();
    assert_eq!(activity[0]["level"], "warn", "{activity}");
    assert_eq!(activity[0]["device"], RECOVERY);

    atlas_app::call::call(
        &core,
        "sim.set_online",
        json!({ "id": RECOVERY, "online": true }),
    )
    .await
    .unwrap();
    until(&core, |core| {
        presence(core, RECOVERY).as_deref() == Some("online")
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn every_driver_reports_its_simulated_device_and_a_board_on_two_links_is_one_record() {
    let dir = tempfile::tempdir().unwrap();
    let core = Core::open(options(dir.path())).await;
    settled(&core).await;

    // The simulated Orion node, through the real board driver: one record, both links, the
    // name a person gave it, and what its hello says it runs.
    until(&core, |core| {
        device(core, NODE)["links"]
            .as_array()
            .is_some_and(|l| l.len() == 2)
    })
    .await;
    until(&core, |core| device(core, NODE)["name"] == "bench-a").await;
    let board = device(&core, NODE);
    let kinds: Vec<&str> = board["links"]
        .as_array()
        .unwrap()
        .iter()
        .map(|link| link["kind"]["kind"].as_str().unwrap())
        .collect();
    assert!(
        kinds.contains(&"usb-network") && kinds.contains(&"ethernet"),
        "{kinds:?}"
    );
    assert_eq!(board["identity"]["state"], "running");
    assert_eq!(board["identity"]["lemnos"]["state"], "answering");
    assert_eq!(board["identity"]["versions"]["os"], "2026.11.2");

    // The boot ROM, the disk and the controller, each through its own real driver.
    let rom = device(&core, "rockchip-maskrom:usb-1-3");
    assert_eq!(rom["identity"]["state"], "boot-rom");
    assert_eq!(rom["shown"], json!(["info", "flash"]));
    assert_eq!(rom["links"][0]["kind"]["kind"], "usb-boot");
    let card = device(&core, "removable-disk:SIM-CARD-1");
    assert_eq!(card["identity"]["state"], "removable-disk");
    assert_eq!(card["links"][0]["kind"]["kind"], "local-disk");
    until(&core, |core| {
        device(core, "systemcore:9999")["robot"] == "Practice field"
    })
    .await;
    let controller = device(&core, "systemcore:9999");
    assert_eq!(controller["identity"]["state"], "robot-device");
    assert_eq!(controller["role"], "controller");
    assert_eq!(device(&core, RECOVERY)["identity"]["state"], "recovery");
    assert_eq!(
        core.topics()["inventory"]["robots"][0]["name"],
        "Practice field"
    );
    // The scan says which links it looks at, so a link sighting can be named.
    let links = core.topics()["scan"]["links"].clone();
    assert!(
        links
            .as_array()
            .unwrap()
            .iter()
            .any(|link| link["id"] == "usb-1-2" && link["label"] == "USB 1-2"),
        "{links}"
    );

    // The node stops (the board is unplugged) and comes back as the same record.
    atlas_app::call::call(
        &core,
        "sim.set_online",
        json!({ "id": NODE, "online": false }),
    )
    .await
    .unwrap();
    until(&core, |core| {
        presence(core, NODE).as_deref() == Some("offline")
    })
    .await;
    atlas_app::call::call(
        &core,
        "sim.set_online",
        json!({ "id": NODE, "online": true }),
    )
    .await
    .unwrap();
    until(&core, |core| {
        presence(core, NODE).as_deref() == Some("online")
    })
    .await;
    let ids: Vec<String> = devices(&core)
        .iter()
        .map(|device| device["id"].to_string())
        .collect();
    assert_eq!(ids.len(), 7, "{ids:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_empty_world_has_every_driver_and_no_device() {
    let dir = tempfile::tempdir().unwrap();
    let core = Core::open(Options {
        scene: "empty".into(),
        ..options(dir.path())
    })
    .await;
    until(&core, |core| {
        core.topics()["scan"]["first_round_done"] == true
    })
    .await;
    assert!(devices(&core).is_empty());
    assert_eq!(core.topics()["scan"]["problems"], json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn it_opens_with_the_last_known_inventory_before_the_scan_has_answered() {
    let dir = tempfile::tempdir().unwrap();
    {
        let core = Core::open(options(dir.path())).await;
        settled(&core).await;
        core.save_now().await;
    }
    let core = Core::open(options(dir.path())).await;
    // No await between open and this read: every persistent record it knew is there before any driver has
    // answered (removable storage disks are intentionally not persisted across restarts). The inventory's own
    // rule is that nothing is online until a scan sees it again.
    assert_eq!(devices(&core).len(), 6);
    until(&core, |core| online(core) == 6).await;
    // A record is never called gone because the scan listed its address before asking who is
    // there: no "not seen" line was written in this run for a board that is plugged in.
    until(&core, |core| {
        core.topics()["scan"]["first_round_done"] == true
    })
    .await;
    assert_eq!(presence(&core, RECOVERY).as_deref(), Some("online"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_call_is_logged_with_what_was_asked_and_settings_are_saved() {
    let dir = tempfile::tempdir().unwrap();
    let core = Core::open(options(dir.path())).await;
    let error = atlas_app::call::call(&core, "no.such.call", json!({ "x": 1, "password": "p" }))
        .await
        .unwrap_err();
    assert!(error.0.contains("no.such.call"), "{error}");
    core.log().flush();
    let log = core.log().read_all().unwrap();
    assert!(
        log.contains("no.such.call") && log.contains("\"x\":1"),
        "{log}"
    );
    assert!(!log.contains("\"p\""), "{log}");

    let saved = atlas_app::call::call(
        &core,
        "settings.set",
        json!({ "keep_last": 5, "security": true, "channel": "dev", "theme": "dark" }),
    )
    .await
    .unwrap();
    assert_eq!(saved["keep_last"], 5);
    assert_eq!(core.topics()["settings"]["security"], true);
    let reopened = Core::open(options(dir.path())).await;
    assert_eq!(reopened.settings().keep_last, 5);
    assert!(reopened.settings().security);
}

fn board(core: &Core, id: &str) -> Value {
    core.topics()
        .get(&atlas_app::board::topic(id))
        .cloned()
        .unwrap_or(Value::Null)
}

#[tokio::test(flavor = "multi_thread")]
async fn an_open_board_is_read_through_its_session_and_a_closed_one_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let core = Core::open(options(dir.path())).await;
    let id = core.sim().unwrap().node_id().to_owned();
    until(&core, |core| {
        presence(core, &id).as_deref() == Some("online")
    })
    .await;
    // Nothing is read for a board nobody is looking at.
    assert_eq!(board(&core, &id), Value::Null);

    atlas_app::call::call(&core, "board.open", json!({ "id": id }))
        .await
        .unwrap();
    until(&core, |core| board(core, &id)["slots"]["state"] == "ok").await;
    let view = board(&core, &id);
    assert_eq!(view["reach"], "orion");
    assert_eq!(view["connection"]["live"], true);
    assert_eq!(view["slots"]["list"]["default"], "slot-4");
    assert!(
        view["actions"].as_array().is_some_and(|actions| actions
            .iter()
            .any(|action| action["name"] == "system.reboot.reboot" && action["direct"] == true)),
        "the restart the board's device describes is offered: {view}"
    );
    // The list is what the board's devices describe. No board publishes a locate, so none is listed.
    assert!(
        view["actions"]
            .as_array()
            .is_some_and(|actions| !actions.iter().any(|action| action["name"] == "locate")),
        "{view}"
    );
    assert!(view["hardware"].as_array().is_some_and(|d| !d.is_empty()));
    // The device list's Default column is filled from the slots that were read.
    until(&core, |core| {
        devices(core)
            .iter()
            .any(|device| device["id"] == id.as_str() && device["default_version"] == "2026.11.2")
    })
    .await;

    // The board's own refusal comes back in its words, and is on the page's topic.
    let refused = atlas_app::call::call(
        &core,
        "board.slots.remove",
        json!({ "id": id, "slot": "slot-4" }),
    )
    .await
    .unwrap_err();
    assert!(refused.0.contains("running slot"), "{refused}");
    until(&core, |core| board(core, &id)["said"]["ok"] == false).await;
    // An action the board does not offer is not sent: the page is told so.
    let unlisted = atlas_app::call::call(
        &core,
        "board.action",
        json!({ "id": id, "action": "locate" }),
    )
    .await
    .unwrap_err();
    assert!(unlisted.0.contains("does not offer locate"), "{unlisted}");

    atlas_app::call::call(&core, "board.close", json!({ "id": id }))
        .await
        .unwrap();
    until(&core, |core| board(core, &id) == Value::Null).await;
}

/// A board says `rebooting` from a trial call until the trial is confirmed or falls back (Lemnos
/// c2950b2a). The read the click tests wait for (`sim.board_read`) waits for the trial's restart,
/// and only for it: a trial that runs unconfirmed is read at once.
#[tokio::test(flavor = "multi_thread")]
async fn a_read_waits_for_a_trials_restart_and_not_for_its_confirm() {
    let dir = tempfile::tempdir().unwrap();
    let core = Core::open(options(dir.path())).await;
    let id = core.sim().unwrap().node_id().to_owned();
    until(&core, |core| {
        presence(core, &id).as_deref() == Some("online")
    })
    .await;
    ask(&core, "board.open", json!({ "id": id })).await;
    until(&core, |core| board(core, &id)["slots"]["state"] == "ok").await;

    // The trial's first boot does not reach the daemon: the board runs its default again, the
    // trial pending and its restart still to come.
    ask(&core, "sim.node", json!({ "boots_without_daemon": 1 })).await;
    ask(
        &core,
        "board.slots.trial",
        json!({ "id": id, "slot": "slot-3" }),
    )
    .await;
    let waiting = |core: &Core| {
        let list = board(core, &id)["slots"]["list"].clone();
        list["state"] == "rebooting" && list["running"] == "slot-4"
    };
    until(&core, waiting).await;
    let read = tokio::spawn({
        let (core, id) = (core.clone(), id.clone());
        async move { atlas_app::call::call(&core, "sim.board_read", json!({ "id": id })).await }
    });
    // The board is read again and again meanwhile; none of those reads answers the wait.
    let seen = board(&core, &id)["read"].as_u64().unwrap();
    until(&core, |core| {
        board(core, &id)["read"].as_u64().unwrap() >= seen + 4
    })
    .await;
    assert!(waiting(&core), "{}", board(&core, &id));
    assert!(
        !read.is_finished(),
        "a read answered before the trial's restart: {:?}",
        board(&core, &id)["slots"]
    );

    // The restart boots the trial. It runs unconfirmed, the board still `rebooting`, and the
    // wait ends.
    ask(
        &core,
        "board.action",
        json!({ "id": id, "action": "system.reboot.reboot" }),
    )
    .await;
    let answer = tokio::time::timeout(Duration::from_secs(20), read)
        .await
        .expect("the read waits on an unconfirmed trial")
        .unwrap()
        .unwrap();
    assert!(answer["read"].as_u64().unwrap() > seen, "{answer}");
    let list = board(&core, &id)["slots"]["list"].clone();
    assert_eq!(list["running"], "slot-3", "{list}");
    assert_eq!(
        list["state"], "rebooting",
        "the trial is still unconfirmed: {list}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_that_is_not_an_orion_node_has_nothing_to_read_and_refuses_board_calls() {
    let dir = tempfile::tempdir().unwrap();
    let core = Core::open(options(dir.path())).await;
    let id = "sim-bench:SIM-REC-1";
    until(&core, |core| presence(core, id).is_some()).await;
    atlas_app::call::call(&core, "board.open", json!({ "id": id }))
        .await
        .unwrap();
    until(&core, |core| board(core, id)["reach"] == "none").await;
    let error = atlas_app::call::call(
        &core,
        "board.action",
        json!({ "id": id, "action": "system.reboot.reboot" }),
    )
    .await
    .unwrap_err();
    assert!(error.0.contains("not reached through Orion"), "{error}");
    let unknown = atlas_app::call::call(&core, "board.open", json!({ "id": "simulated:NOPE" }))
        .await
        .unwrap_err();
    assert!(unknown.0.contains("no device"), "{unknown}");
}

/// The flash topic, as the flash screens read it.
fn flash(core: &Core) -> Value {
    core.topics().get("flash").cloned().unwrap_or(Value::Null)
}

async fn ask(core: &Core, name: &str, arguments: Value) -> Value {
    atlas_app::call::call(core, name, arguments)
        .await
        .unwrap_or_else(|error| panic!("{name}: {error}"))
}

const ROM: &str = "rockchip-maskrom:usb-1-3";
const CARD: &str = "removable-disk:SIM-CARD-1";

#[tokio::test(flavor = "multi_thread")]
async fn the_loader_is_retried_while_the_board_is_silent_stops_by_hand_runs_when_told_and_step_4_is_refused()
 {
    let dir = tempfile::tempdir().unwrap();
    let core = Core::open(options(dir.path())).await;
    until(&core, |core| {
        presence(core, ROM).as_deref() == Some("online")
    })
    .await;
    until(&core, |core| {
        flash(core)["roms"][0]["family"] == "rockchip-maskrom"
    })
    .await;

    // No image, no flash.
    let refused = atlas_app::call::call(&core, "flash.start", json!({ "id": ROM })).await;
    assert!(refused.unwrap_err().0.contains("image"));

    ask(&core, "sim.pick_image", json!({})).await;
    assert_eq!(ask(&core, "flash.pick_image", Value::Null).await, true);
    until(&core, |core| flash(core)["image"]["state"] == "ready").await;
    let image = flash(&core)["image"].clone();
    assert_eq!(image["board"], "example-board", "{image}");
    assert_eq!(image["signed_by"], Value::Null);
    assert!(image["raw_bytes"].as_u64().unwrap() > 1_000_000);

    // The board does not answer: every try fails and is tried again, by itself.
    ask(&core, "sim.rom", json!({ "silent": 200 })).await;
    ask(&core, "flash.start", json!({ "id": ROM })).await;
    until(&core, |core| {
        let loader = step(core, "loader");
        loader["state"] == "retrying" && loader["attempt"].as_u64() >= Some(2)
    })
    .await;
    assert!(step(&core, "loader")["error"].as_str().unwrap().len() > 3);

    // The manual off holds; nothing is tried while it is stopped.
    ask(&core, "flash.stop", Value::Null).await;
    until(&core, |core| step(core, "loader")["state"] == "stopped").await;
    let attempts = step(&core, "loader")["attempt"].clone();

    // A board that answers is plugged in, and Retry runs the loader now.
    ask(&core, "sim.rom", json!({ "fresh": true })).await;
    assert_eq!(step(&core, "loader")["attempt"], attempts);
    assert_eq!(ask(&core, "flash.retry", Value::Null).await, true);
    until(&core, |core| step(core, "loader")["state"] == "done").await;
    let run = flash(&core)["run"].clone();
    let loaded = &run["flow"]["loaded"];
    assert!(
        loaded["words"].as_str().unwrap().contains("loader mode"),
        "{run}"
    );
    assert_eq!(loaded["facts"][0], json!(["Chip", "3588"]));
    assert_eq!(run["retried"], true, "{run}");

    // This build has no storage gadget for the family: step 4 is refused in words and waits.
    until(&core, |core| step(core, "flasher")["state"] == "refused").await;
    assert!(
        step(&core, "flasher")["error"]
            .as_str()
            .unwrap()
            .contains("no storage gadget or flasher image")
    );
    assert_eq!(flash(&core)["run"]["status"], "running");

    // Cancel ends it: the step it waited at says so, and it is remembered as cancelled.
    assert_eq!(ask(&core, "flash.cancel", Value::Null).await, true);
    until(&core, |core| {
        flash(core)["recent"][0]["result"] == "cancelled"
    })
    .await;
    assert_eq!(step(&core, "flasher")["state"], "cancelled");
    assert_eq!(flash(&core)["recent"][0]["retried"], true);
}

/// One step of the running flash's flow.
fn step(core: &Core, key: &str) -> Value {
    flash(core)["run"]["flow"]["steps"]
        .as_array()
        .and_then(|steps| steps.iter().find(|step| step["key"] == key).cloned())
        .unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_is_not_an_image_is_refused_with_the_readers_words() {
    let dir = tempfile::tempdir().unwrap();
    let core = Core::open(options(dir.path())).await;
    ask(&core, "sim.pick_image", json!({ "broken": true })).await;
    ask(&core, "flash.pick_image", Value::Null).await;
    until(&core, |core| flash(core)["image"]["state"] == "refused").await;
    assert!(flash(&core)["image"]["words"].as_str().unwrap().len() > 10);
    // Choosing nothing changes nothing.
    assert_eq!(ask(&core, "flash.pick_image", Value::Null).await, false);
    assert_eq!(flash(&core)["image"]["state"], "refused");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_card_is_written_and_read_back_through_a_removal_and_only_the_simulated_card_is_touched()
{
    let dir = tempfile::tempdir().unwrap();
    let core = Core::open(options(dir.path())).await;
    until(&core, |core| {
        presence(core, CARD).as_deref() == Some("online")
    })
    .await;
    let image = ask(&core, "sim.pick_image", json!({})).await;
    ask(&core, "flash.pick_image", Value::Null).await;
    until(&core, |core| flash(core)["image"]["state"] == "ready").await;

    // Held at its first write, the card is pulled: the write waits for it and goes on.
    ask(&core, "sim.disk", json!({ "hold": true })).await;
    ask(&core, "disk.write", json!({ "id": CARD })).await;
    until(&core, |core| flash(core)["disk"]["status"] == "writing").await;
    let second = atlas_app::call::call(&core, "disk.write", json!({ "id": CARD })).await;
    assert!(
        second.is_err(),
        "a second write of the same card was started"
    );
    // Pulled only once the write has opened the card and is at a write: a card pulled before
    // that is a card that was never there, which is another case.
    ask(&core, "sim.disk", json!({ "wait_held": true })).await;
    ask(
        &core,
        "sim.set_online",
        json!({ "id": CARD, "online": false }),
    )
    .await;
    until(&core, |core| {
        ["dropped", "reattaching"].contains(&flash(core)["disk"]["phase"].as_str().unwrap_or(""))
    })
    .await;
    ask(&core, "sim.disk", json!({ "hold": false })).await;
    ask(
        &core,
        "sim.set_online",
        json!({ "id": CARD, "online": true }),
    )
    .await;
    until(&core, |core| flash(core)["disk"]["status"] == "done").await;

    let disk = flash(&core)["disk"].clone();
    assert_eq!(disk["report"]["verified"], true, "{disk}");
    let written = std::fs::read(dir.path().join("data/sim-files/sim-card.bin")).unwrap();
    let source = std::fs::read(image.as_str().unwrap()).unwrap();
    assert_eq!(written, source, "the card holds the image, byte for byte");
    assert!(disk["drops"].as_u64() >= Some(1), "{disk}");
}

fn update(core: &Core) -> Value {
    core.topics().get("update").cloned().unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread")]
async fn default_github_source_is_ready_and_a_signed_newer_release_is_found_downloaded_and_put_in_place()
 {
    let dir = tempfile::tempdir().unwrap();
    let core = Core::open(options(dir.path())).await;
    until(&core, |core| update(core)["source"] == true).await;
    assert_eq!(update(&core)["source_kind"], "github");
    assert_eq!(
        update(&core)["repo"],
        atlas_app::update::DEFAULT_GITHUB_REPO
    );
    // Default GitHub check works without a custom signed feed configured.
    ask(&core, "update.check", Value::Null).await;
    until(&core, |core| update(core)["words"] == "Up to date").await;
    assert!(update(&core)["checked_ms"].is_u64());

    // A signed feed with nothing newer overrides the default GitHub source.
    ask(
        &core,
        "sim.feed",
        json!({ "state": "nothing", "kind": "app-image" }),
    )
    .await;
    until(&core, |core| update(core)["source_kind"] == "signed-feed").await;
    ask(&core, "update.check", Value::Null).await;
    until(&core, |core| update(core)["words"] == "Up to date").await;
    assert!(update(&core)["checked_ms"].is_u64());

    // A newer release, signed by the key the simulated world trusts.
    ask(&core, "sim.feed", json!({ "state": "newer", "hold": true })).await;
    ask(&core, "update.check", Value::Null).await;
    until(&core, |core| update(core)["phase"] == "available").await;
    assert_eq!(update(&core)["version"], "9999.1.0");
    assert_eq!(update(&core)["size"], 384 * 1024);

    // The download is a job; held half way, it shows what has arrived, and nothing is ready.
    ask(&core, "update.download", Value::Null).await;
    until(&core, |core| {
        update(core)["downloaded"].as_u64().unwrap_or(0) > 0
    })
    .await;
    assert_eq!(update(&core)["phase"], "downloading");
    // The job list is the event follower's to publish, after the download has begun to say how far it is.
    until(&core, |core| {
        core.topics()["jobs"].to_string().contains("app-update")
    })
    .await;
    // Cancelled and started again: it goes on from what it has.
    ask(&core, "update.cancel", Value::Null).await;
    until(&core, |core| update(core)["phase"] == "available").await;
    ask(&core, "sim.feed", json!({ "hold": false })).await;
    ask(&core, "update.download", Value::Null).await;
    until(&core, |core| update(core)["phase"] == "ready").await;
    assert_eq!(update(&core)["apply"], "Replace this AppImage");
    let installer = update(&core)["installer"].as_str().unwrap().to_owned();
    assert_eq!(std::fs::metadata(&installer).unwrap().len(), 384 * 1024);

    // Applied: the AppImage's own file is now the installer's bytes.
    let app_image = dir.path().join("data/sim-files/Atlas.AppImage");
    assert_eq!(std::fs::read(&app_image).unwrap(), b"the old program");
    ask(&core, "update.apply", Value::Null).await;
    until(&core, |core| update(core)["phase"] == "applied").await;
    assert_eq!(
        std::fs::read(&app_image).unwrap(),
        std::fs::read(&installer).unwrap()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_release_no_trusted_key_signed_is_refused_and_a_silent_feed_is_asked_again_until_stopped()
{
    let dir = tempfile::tempdir().unwrap();
    let core = Core::open(options(dir.path())).await;
    ask(
        &core,
        "sim.feed",
        json!({ "state": "stranger", "kind": "deb" }),
    )
    .await;
    ask(&core, "update.check", Value::Null).await;
    until(&core, |core| update(core)["phase"] == "refused").await;
    let words = update(&core)["words"].as_str().unwrap().to_owned();
    assert!(
        words.contains("no valid signature from a trusted key"),
        "{words}"
    );
    assert_eq!(update(&core)["version"], Value::Null);
    // Security off changes nothing about it: there is still no offer and nothing to download.
    assert!(!core.settings().security);
    assert!(
        atlas_app::call::call(&core, "update.download", Value::Null)
            .await
            .is_err()
    );
    core.log().flush();
    assert!(core.log().read_all().unwrap().contains("update.check"));

    // A feed that does not answer is asked again, and again, until the manual off.
    ask(&core, "sim.feed", json!({ "state": "down" })).await;
    ask(&core, "update.check", Value::Null).await;
    until(&core, |core| update(core)["phase"] == "retrying").await;
    until(&core, |core| {
        update(core)["words"]
            .as_str()
            .unwrap_or("")
            .contains("(try 2)")
    })
    .await;
    assert!(
        update(&core)["words"]
            .as_str()
            .unwrap()
            .contains("connection refused")
    );
    ask(&core, "update.stop", Value::Null).await;
    until(&core, |core| update(core)["phase"] == "idle").await;
    // It answers again: the next check, asked by hand, finds the release.
    ask(&core, "sim.feed", json!({ "state": "newer" })).await;
    ask(&core, "update.check", Value::Null).await;
    until(&core, |core| update(core)["phase"] == "available").await;
    // A system package is handed to the system's installer, not run by Atlas in sim mode.
    ask(&core, "update.download", Value::Null).await;
    until(&core, |core| update(core)["phase"] == "ready").await;
    assert_eq!(update(&core)["apply"], "Install DEB update");
    ask(&core, "update.apply", Value::Null).await;
    until(&core, |core| update(core)["phase"] == "applied").await;
    let opened = core.opened();
    assert!(
        opened
            .last()
            .unwrap()
            .ends_with("atlas-hardware-manager_9999.1.0.deb"),
        "{opened:?}"
    );
}

/// The app's waits between tries are the product's: a job's backoff doubles from 250 ms to a 5 s
/// cap, the update feed's from 1 s to 5 s. The UI bridge's `--retry-scale` divides both and
/// keeps every wait in the same proportion, so the click tests see the same doubling and the
/// same cap, only sooner.
#[test]
fn the_retry_waits_are_the_products_and_a_scale_keeps_their_doubling_and_cap() {
    use atlas_app::core::scaled;
    use atlas_jobs::Backoff;
    let ms = |backoff: Backoff| {
        (1..=8)
            .map(|n| backoff.delay(n).as_millis())
            .collect::<Vec<_>>()
    };

    assert_eq!(Options::new(None, Mode::Real).retry_scale, 1);
    let jobs = atlas_files::job_timing().backoff;
    assert_eq!(ms(jobs), [250, 500, 1000, 2000, 4000, 5000, 5000, 5000]);
    assert_eq!(scaled(jobs, 1), jobs);
    assert_eq!(ms(scaled(jobs, 10)), [25, 50, 100, 200, 400, 500, 500, 500]);

    let feed = atlas_app::update::RETRY;
    assert_eq!(ms(feed), [1000, 2000, 4000, 5000, 5000, 5000, 5000, 5000]);
    assert_eq!(
        ms(scaled(feed, 10)),
        [100, 200, 400, 500, 500, 500, 500, 500]
    );
    // A scale of 0 is read as 1, never as a division by zero.
    assert_eq!(scaled(feed, 0), feed);
}

/// The simulated microcontroller's key: its board and its chip id (`sim.mcu` gives the first one plugged
/// in `0a1b2c3d4e00`).
const MCU: &str = "bench-c5:0a1b2c3d4e00";

/// A microcontroller the local server serves is a device, keyed by its board and chip id from its resource,
/// with the name and modules it says; the board page reaches it through its resource. A port whose board
/// speaks no Orion is no device, and neither is the local server. Unplugged, the board goes offline.
#[tokio::test(flavor = "multi_thread")]
async fn a_served_microcontroller_is_a_device_reached_through_its_resource() {
    let dir = tempfile::tempdir().unwrap();
    let mut options = options(dir.path());
    options.scene = "empty".into();
    let core = Core::open(options).await;
    ask(
        &core,
        "sim.mcu",
        json!({ "plug": "bench-c5", "plain": "rst:0x1 (POWERON_RESET),boot:0x2b\n" }),
    )
    .await;
    until(&core, |core| {
        presence(core, MCU).as_deref() == Some("online")
    })
    .await;
    let record = device(&core, MCU);
    assert_eq!(devices(&core).len(), 1, "{:?}", devices(&core));
    assert_eq!(record["name"], "Simulated bench-c5", "{record}");
    assert_eq!(record["identity"]["link"], "usb-serial", "{record}");
    assert_eq!(
        record["identity"]["attributes"]["hosted.modules"], "core board",
        "{record}"
    );
    assert!(
        record["identity"]["address"]
            .as_str()
            .is_some_and(|address| {
                address.starts_with("orion+tcp://127.0.0.1:")
                    && address.ends_with("#helios-bench-c5-0a1b2c3d4e00")
            }),
        "{record}"
    );
    assert!(record["ip"].is_null(), "{record}");

    let offers = ask(&core, "board.helios.offers", json!({ "id": MCU })).await;
    assert!(
        offers["calls"]
            .as_array()
            .is_some_and(|calls| calls.iter().any(|call| call == "board.journal")),
        "{offers}"
    );
    let journal = ask(&core, "board.journal", json!({ "id": MCU, "lines": 20 })).await;
    assert!(
        journal["entries"]
            .as_array()
            .is_some_and(|entries| !entries.is_empty()),
        "{journal}"
    );

    // The page reads the board's resource and its port, never the host: no hardware, no logs, no slots.
    ask(&core, "board.open", json!({ "id": MCU })).await;
    until(&core, |core| board(core, MCU)["connection"]["live"] == true).await;
    let page = board(&core, MCU);
    assert_eq!(page["can_locate"], true, "{page}");
    assert_eq!(page["hardware"], json!([]), "{page}");
    // The simulated chip publishes no `board` topic, so whether it has slots is not said.
    assert_eq!(page["slots"]["state"], "not-reported", "{page}");
    assert_eq!(
        page["hosted"]["resource"], "helios-bench-c5-0a1b2c3d4e00",
        "{page}"
    );
    assert!(page["hosted"]["last_fault"].is_null(), "{page}");
    let located = ask(&core, "board.locate", json!({ "id": MCU })).await;
    assert_eq!(located, "flashing the lights");

    // Its vitals: the numbers of its board_fast and its milliseconds since it started.
    until(&core, |core| {
        board(core, MCU)["hosted"]["fast"]["scalars"]["fps"].is_number()
    })
    .await;
    let fast = board(&core, MCU)["hosted"]["fast"].clone();
    assert!(
        fast["ts_ms"].as_u64().is_some_and(|ts| ts < 600_000),
        "{fast}"
    );
    assert!(fast["scalars"]["heap_free_kb"].is_number(), "{fast}");

    // Served all along, it never went offline: each scan lists it at its own address (host#resource).
    let activity = core.topics()["inventory"]["activity"].clone();
    assert!(
        !activity
            .as_array()
            .unwrap()
            .iter()
            .any(|line| { line["device"] == MCU && line["message"] == "not seen on any link" }),
        "{activity}"
    );

    // A restart it was asked for: it starts again, served again, and the ROM's software reset it printed is no
    // fault (the coordinator's ruling, 2026-12-05).
    ask(&core, "board.software.restart", json!({ "id": MCU })).await;
    until(&core, |core| {
        board(core, MCU)["hosted"]["fast"]["ts_ms"]
            .as_u64()
            .is_some_and(|ts| ts < fast["ts_ms"].as_u64().unwrap_or(0))
            && board(core, MCU)["connection"]["live"] == true
    })
    .await;
    // What it printed is still kept, whole, as its last words: of no kind, so no fault.
    until(&core, |core| {
        board(core, MCU)["hosted"]["last_fault"]["text"]
            .as_str()
            .is_some_and(|text| text.contains("rst:0x3 (RTC_SW_SYS_RST)"))
    })
    .await;
    let page = board(&core, MCU);
    assert!(page["hosted"]["last_fault"]["kind"].is_null(), "{page}");
    let journal = ask(&core, "board.journal", json!({ "id": MCU, "lines": 3 })).await;
    let entries = journal["entries"].as_array().cloned().unwrap_or_default();
    assert_eq!(entries.len(), 3, "{journal}");
    assert!(
        entries.iter().any(|entry| entry["text"]
            .as_str()
            .is_some_and(|text| text.starts_with("boot 2:"))),
        "the newest three lines: {journal}"
    );
    // Paged back with `older` to its first line, where `older` is null; then forward again with `next`
    // (HeliOS round 7: board.journal `before`, and `older`/`next`/`truncated` in its answer).
    assert_eq!(journal["truncated"], false, "{journal}");
    let mut before = journal["older"].as_str().map(str::to_owned);
    let mut oldest = Value::Null;
    for _ in 0..50 {
        let Some(cursor) = before.take() else { break };
        oldest = ask(
            &core,
            "board.journal",
            json!({ "id": MCU, "lines": 3, "before": cursor }),
        )
        .await;
        before = oldest["older"].as_str().map(str::to_owned);
    }
    assert!(before.is_none(), "never came to the first line: {oldest}");
    assert!(
        oldest["entries"][0]["text"]
            .as_str()
            .is_some_and(|text| text.starts_with("boot 1:")),
        "the first page: {oldest}"
    );
    let forward = ask(
        &core,
        "board.journal",
        json!({ "id": MCU, "lines": 3, "after": oldest["next"] }),
    )
    .await;
    assert!(
        !forward["entries"]
            .as_array()
            .unwrap_or(&Vec::new())
            .is_empty()
            && forward["entries"][0] != oldest["entries"][0],
        "the page after the first: {forward}"
    );
    let both = atlas_app::call::call(
        &core,
        "board.journal",
        json!({ "id": MCU, "after": "1", "before": "2" }),
    )
    .await
    .unwrap_err();
    assert!(both.to_string().contains("not both"), "{both}");
    // A page cut to fit the board's answer keeps the newest lines and says so.
    ask(&core, "sim.mcu", json!({ "answer_max": 700 })).await;
    let cut = ask(&core, "board.journal", json!({ "id": MCU, "lines": 300 })).await;
    let kept = cut["entries"].as_array().map_or(0, Vec::len);
    assert!(cut["truncated"] == true && kept > 0 && kept < 300, "{cut}");
    ask(&core, "sim.mcu", json!({ "answer_max": 0 })).await;

    // Its brightness: said on its settings topic with no setting ever changed; set through its settings, held by
    // the board, and then said on its settings topic.
    until(&core, |core| {
        board(core, MCU)["board_settings"]["brightness"] == 100
    })
    .await;
    ask(
        &core,
        "board.settings.set",
        json!({ "id": MCU, "brightness": 35 }),
    )
    .await;
    let sims = ask(&core, "sim.mcu", json!({})).await;
    assert_eq!(sims[0]["brightness"], 35, "{sims}");
    until(&core, |core| {
        board(core, MCU)["board_settings"]["brightness"] == 35
    })
    .await;
    let refused = atlas_app::call::call(
        &core,
        "board.settings.set",
        json!({ "id": MCU, "brightness": "dim" }),
    )
    .await
    .unwrap_err();
    assert!(refused.to_string().contains("brightness"), "{refused}");

    // It panics and starts again (gone for that moment, then back): the page says the fault, the previous one
    // once the board is back.
    ask(
        &core,
        "sim.mcu",
        json!({ "panic": "panicked at src/main.rs:7:1:\nsimulated fault\n" }),
    )
    .await;
    until(&core, |core| {
        let fault = &board(core, MCU)["hosted"]["last_fault"];
        fault["text"]
            .as_str()
            .is_some_and(|text| text.contains("simulated fault"))
            && fault["kind"] == "panic"
            && fault["current"] == false
            && board(core, MCU)["connection"]["live"] == true
    })
    .await;

    ask(&core, "sim.mcu", json!({ "unplug": true })).await;
    until(&core, |core| {
        presence(core, MCU).as_deref() == Some("offline")
    })
    .await;
}
