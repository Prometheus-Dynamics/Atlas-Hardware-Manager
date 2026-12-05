//! `slots <address> last-boot` and `slots <address> rollback`: the board's boot history in plain words, and the
//! restart that returns a running, unconfirmed trial to the default slot. Against a simulated board on loopback.

use std::sync::Arc;

use crate::common::{Relay, env, image_bytes, run, scratch, start_node, until, write_image};
use atlas_sim_node::{SimNode, names};
use tokio::sync::Notify;

fn direct(node: &SimNode) -> String {
    format!("orion+tcp://127.0.0.1:{}", node.network().port())
}

/// The boot history of a fresh board: its first boot, in plain words and as JSON.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn last_boot_says_how_the_last_boot_ended() {
    let dir = scratch("last-boot");
    let node = start_node(&dir, None);
    let address = direct(&node);
    let env = env(&dir.join("state"));
    let (code, out) = run(&env, &["slots", &address, "pin"]).await;
    assert_eq!(code, 0, "{out}");

    let (code, out) = run(&env, &["slots", &address, "last-boot"]).await;
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("boot 1"), "{out}");
    assert!(out.contains("slot-1"), "{out}");
    assert!(out.contains("outcome: unknown"), "{out}");

    let (code, out) = run(&env, &["slots", &address, "last-boot", "--json"]).await;
    assert_eq!(code, 0, "{out}");
    let document: serde_json::Value = serde_json::from_str(out.trim()).expect("one JSON document");
    assert_eq!(document["ok"], true, "{out}");
    assert_eq!(document["boot"], 1, "{out}");
    assert_eq!(document["slot"], "slot-1", "{out}");
    assert_eq!(document["outcome"], "unknown", "{out}");
}

/// Nothing is sent when no trial runs: the rollback is refused here, and the board is not restarted.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rollback_with_no_trial_refuses_and_restarts_nothing() {
    let dir = scratch("rollback-none");
    let node = start_node(&dir, None);
    let address = direct(&node);
    let env = env(&dir.join("state"));
    let (code, out) = run(&env, &["slots", &address, "pin"]).await;
    assert_eq!(code, 0, "{out}");

    let (code, out) = run(&env, &["slots", &address, "rollback"]).await;
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("not running a trial"), "{out}");
    assert_eq!(
        node.runs_started(names::REBOOT),
        0,
        "the board was not restarted"
    );
}

/// A trial the board runs and has not confirmed: the rollback restarts the board, and the board comes back in the
/// default slot.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rollback_returns_an_unconfirmed_trial_to_the_default() {
    let dir = scratch("rollback");
    let node = start_node(&dir, None);
    node.slot_follow_boot(true);
    let relay = Relay::start(
        format!("127.0.0.1:{}", node.network().port())
            .parse()
            .expect("an address"),
    );
    let address = relay.address();
    let mut settings = env(&dir.join("state"));
    let stop = Arc::new(Notify::new());
    settings.stop = Some(Arc::clone(&stop));
    let (code, out) = run(&settings, &["slots", &address, "pin"]).await;
    assert_eq!(code, 0, "{out}");
    let bundle = write_image(
        &dir.join("images"),
        "slot-2.img",
        &image_bytes("slot-2", "2.0.0", None),
    );
    let bundle = bundle.to_str().expect("a UTF-8 path").to_owned();
    let (code, out) = run(&settings, &["slots", &address, "install", &bundle]).await;
    assert_eq!(code, 0, "{out}");

    // The trial boots the board into slot-2. The person stops following: the trial stays pending, unconfirmed.
    let trial_args = ["slots", &address, "trial", "slot-2"];
    let trial = run(&settings, &trial_args);
    let board_runs_trial = async {
        until("the trial to start on the board", || {
            node.model().slots.trial.is_some()
        })
        .await;
        relay.away(true);
        relay.cut();
        {
            let mut model = node.model();
            model.slots.power_cut();
            model.slots.reboot();
        }
        until("the board to run the trial slot", || {
            node.model().slots.active.as_deref() == Some("slot-2")
        })
        .await;
        relay.away(false);
        stop.notify_one();
    };
    let ((code, out), ()) = tokio::join!(trial, board_runs_trial);
    assert_eq!(code, 1, "{out}");

    let (code, out) = run(&settings, &["slots", &address, "rollback"]).await;
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("restart"), "{out}");
    assert_eq!(node.runs_started(names::REBOOT), 1, "one restart was asked");

    // The board restarts: the trial it did not confirm falls back to the default.
    relay.cut();
    {
        let mut model = node.model();
        model.slots.reboot();
    }
    until("the board to come back in the default slot", || {
        node.model().slots.active.as_deref() == Some("slot-1")
    })
    .await;
}

/// `reboot-usb`: restarts the running board into USB boot through the board's own way back (`system.reboot`'s
/// `reboot_to`, target `rpiboot`), with nothing else sent. A target the board does not declare is refused by the board.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn reboot_usb_asks_the_board_for_its_way_back_into_usb_boot() {
    let dir = scratch("reboot-usb");
    let node = start_node(&dir, None);
    let address = direct(&node);
    let env = env(&dir.join("state"));
    let (code, out) = run(&env, &["slots", &address, "pin"]).await;
    assert_eq!(code, 0, "{out}");

    let boots_before = node.model().slots.boots.len();
    let (code, out) = run(&env, &["slots", &address, "reboot-usb", "bogus"]).await;
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("bogus"), "{out}");
    assert_eq!(
        node.model().slots.boots.len(),
        boots_before,
        "a wrong target is refused, not restarted"
    );

    let (code, out) = run(&env, &["slots", &address, "reboot-usb"]).await;
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("USB boot"), "{out}");
    assert!(out.contains("next boot only"), "{out}");
    assert_eq!(
        node.model().slots.boots.len(),
        boots_before + 1,
        "one restart was taken"
    );
}

/// `reboot-usb` on a real board: the restart takes the program that ran the call, so the answer ends as failed ("the
/// program that runs it went away"; Raze #1 and #2, 2026-12-05) and the board goes away into its boot ROM. That is
/// the restart done, not a failure.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn reboot_usb_whose_answer_went_with_the_restart_is_done_when_the_board_goes_away() {
    let dir = scratch("reboot-usb-lost");
    let node = start_node(&dir, None);
    let relay = Relay::start(
        format!("127.0.0.1:{}", node.network().port())
            .parse()
            .expect("an address"),
    );
    let address = relay.address();
    let env = env(&dir.join("state"));
    let (code, out) = run(&env, &["slots", &address, "pin"]).await;
    assert_eq!(code, 0, "{out}");

    node.script().push_action(
        names::REBOOT_TO,
        atlas_sim_node::script::Behaviour::AnswerLost,
    );
    let args = ["slots", &address, "reboot-usb"];
    let ask = run(&env, &args);
    let board_goes_away = async {
        until("the way back to be asked", || {
            node.runs_started(names::REBOOT_TO) == 1
        })
        .await;
        relay.away(true);
        relay.cut();
    };
    let ((code, out), ()) = tokio::join!(ask, board_goes_away);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("went with the restart"), "{out}");
    assert!(out.contains("next boot only"), "{out}");
}

/// `seen`: what a board says about itself, with no pin and nothing trusted (`atlas flash` chooses its way by it). The
/// board is not pinned by it: a board command after it is still refused by the pin rule.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn seen_reads_the_board_without_a_pin_and_pins_nothing() {
    let dir = scratch("seen");
    let node = start_node(&dir, None);
    let address = direct(&node);
    let env = env(&dir.join("state"));
    let seen = atlas_next::seen(&env, &address)
        .await
        .expect("the board answers");
    let (code, out) = run(&env, &["slots", &address, "fingerprint"]).await;
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains(&seen.fingerprint),
        "{out} / {}",
        seen.fingerprint
    );
    let (code, out) = run(&env, &["slots", &address, "list"]).await;
    assert_eq!(code, 3, "still not pinned: {out}");
}
