//! `atlas last-boot` and `atlas rollback` (and `atlas slots`) against a simulated board: the same answers atlas-next
//! gives, through the `atlas` words. Nothing here touches a real board.
#![cfg(target_os = "linux")]

use std::path::Path;

use atlas_cli::slots::{next_args, run};
use atlas_next::Env;
use atlas_sim_node::{Hello, Kind, Mode, SimNode};

fn kind() -> Kind {
    Kind::WithLemnos(Hello {
        family: "simulated".into(),
        serial: "0123abcd".into(),
        mode: Mode::Running,
        model: "test-model".into(),
        ..Hello::default()
    })
}

fn env(state: &Path) -> Env {
    let mut env = Env::new(Some(state.to_path_buf()));
    env.identity_default = Some(state.join("identity.key"));
    env
}

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|word| (*word).to_owned()).collect()
}

async fn pinned_board(dir: &Path) -> (SimNode, String, Env) {
    let node = SimNode::start_with(&dir.join("node"), &kind(), None).expect("the node starts");
    let address = format!("orion+tcp://127.0.0.1:{}", node.network().port());
    let env = env(&dir.join("state"));
    let mut out = Vec::new();
    let code = run("slots", &words(&[&address, "pin"]), &env, &mut out).await;
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&out));
    (node, address, env)
}

#[test]
fn atlas_words_become_atlas_next_words() {
    assert_eq!(
        next_args("last-boot", &words(&["addr", "--json"])).unwrap(),
        words(&["slots", "addr", "last-boot", "--json"])
    );
    assert_eq!(
        next_args("rollback", &words(&["addr"])).unwrap(),
        words(&["slots", "addr", "rollback"])
    );
    assert_eq!(
        next_args("slots", &words(&["addr", "list"])).unwrap(),
        words(&["slots", "addr", "list"])
    );
}

#[test]
fn a_missing_device_or_command_is_a_usage_error_with_the_words() {
    assert!(
        next_args("last-boot", &[])
            .unwrap_err()
            .contains("<device>")
    );
    assert!(next_args("rollback", &[]).unwrap_err().contains("<device>"));
    assert!(
        next_args("slots", &words(&["addr"]))
            .unwrap_err()
            .contains("<command>")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn last_boot_answers_with_the_boot_history_as_json() {
    let dir = atlas_sim_node::socket::node_dir("cli-last").expect("a scratch directory");
    let (_node, address, env) = pinned_board(&dir).await;
    let mut out = Vec::new();
    let code = run("last-boot", &words(&[&address, "--json"]), &env, &mut out).await;
    let text = String::from_utf8_lossy(&out).into_owned();
    assert_eq!(code, 0, "{text}");
    let document: serde_json::Value = serde_json::from_str(text.trim()).expect("one JSON document");
    assert_eq!(document["boot"], 1, "{text}");
    assert_eq!(document["slot"], "slot-1", "{text}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rollback_with_no_trial_is_refused_by_atlas_next_with_its_exit_status() {
    let dir = atlas_sim_node::socket::node_dir("cli-roll").expect("a scratch directory");
    let (node, address, env) = pinned_board(&dir).await;
    let mut out = Vec::new();
    let code = run("rollback", &words(&[&address]), &env, &mut out).await;
    let text = String::from_utf8_lossy(&out).into_owned();
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("not running a trial"), "{text}");
    assert_eq!(
        node.runs_started(atlas_sim_node::names::REBOOT),
        0,
        "nothing was restarted"
    );
}
