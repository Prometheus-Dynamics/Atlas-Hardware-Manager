//! A page's first sample: Atlas follows a board's topics from the moment it connects, often before the board's
//! helios-api has declared them (an add-on list, a pipeline's results). The board publishes its add-on list once as
//! it starts, and again only on a change; a subscriber that asked first must read that first list.
//!
//! Orion b23b6c57 (in the pin, 6dea949b): a subscriber told Waiting reads its ring from the start once the topic is
//! declared. Before it, the subscriber attached at the ring's head when it next pumped, and lost what was published
//! meanwhile: here, the only list the board says.
#![cfg(target_os = "linux")]

use std::time::{Duration, Instant};

use atlas_sim_node::helios::resource_name;
use atlas_sim_node::{DEADLINE, Hello, Kind, SimNode};
use orion::topics::{FieldId, Next};

#[test]
fn a_subscriber_that_asked_before_the_board_declared_reads_the_boards_first_list() {
    let dir = atlas_sim_node::socket::node_dir("first-sample").expect("a node directory");
    let node =
        SimNode::start_owned(dir, &Kind::default(), None).expect("the simulated node starts");
    let hello = Hello::default();
    let topic = format!(
        "{}.addons",
        resource_name(&format!("{}:{}", hello.family, hello.serial))
    );
    let client = node.connect("first-sample").expect("a session");
    // Asked before helios-api runs: the topic is not declared yet.
    let mut subscriber = client.subscribe(&topic).expect("a subscription, waiting");
    assert!(matches!(subscriber.next(), Next::Empty));

    node.start_helios()
        .expect("the simulated helios-api starts");
    // The board has declared the topic and said its list before this session reads again: held back, as a page that
    // is busy elsewhere when the board starts.
    std::thread::sleep(Duration::from_millis(500));

    let deadline = Instant::now() + DEADLINE;
    let first = loop {
        // The session takes in what the comm core sent (the ring, once declared), as Atlas's session does.
        let _ = client.pump(Duration::from_millis(10));
        match subscriber.next() {
            Next::Sample(sample) => break String::from_utf8_lossy(sample.payload).into_owned(),
            Next::Skipped(lost) => panic!("{lost:?} samples were lost before the first"),
            _ => {}
        }
        assert!(
            Instant::now() < deadline,
            "the board's first add-on list never arrived (it says it once, then only on a change)"
        );
    };
    let list: serde_json::Value = serde_json::from_str(&first).expect("the list is JSON");
    assert!(
        list.as_array().is_some_and(|l| !l.is_empty()),
        "the first sample is the board's add-on list: {first}"
    );
    assert!(
        subscriber.latest(FieldId(0)).is_some(),
        "the newest sample is the same list"
    );
}
