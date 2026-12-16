//! The controller's description, read through its node on the simulated controller.

#![cfg(target_os = "linux")]

use atlas_controller_info::{BOARD_KIND, GATEWAY_KIND, read};
use atlas_sim_node::SimNode;
use orion::provider::ResourceState;

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "atlas-controller-info-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_controller_with_the_package_describes_itself_and_the_boards_behind_it() {
    let dir = scratch("describe");
    let node = SimNode::start(&dir).expect("a node");
    let reader = node.connect("reader").unwrap();

    // Nothing behind it yet: the node's facts and its own resources, and no gateway.
    let before = read(&reader).expect("the description");
    assert!(!before.node.name.is_empty());
    assert!(!before.gateway);
    assert!(before.boards.is_empty());

    // A gateway on the controller publishes a board in USB boot behind it, and itself.
    let gateway_program = node.connect("gateway").unwrap();
    let gateway = gateway_program
        .provider()
        .resource("gateway", GATEWAY_KIND)
        .unwrap()
        .publish(ResourceState::Ready)
        .unwrap();
    let board = gateway_program
        .provider()
        .resource("usb-boot.1-2", BOARD_KIND)
        .unwrap()
        .label("port", "1-2")
        .label("serial", "ab12")
        .label("models", "model-a,model-b")
        .publish(ResourceState::Ready)
        .unwrap();

    let after = read(&reader).expect("the description");
    assert!(after.gateway);
    assert_eq!(after.boards.len(), 1);
    assert_eq!(after.boards[0].port, "1-2");
    assert_eq!(after.boards[0].serial.as_deref(), Some("ab12"));
    assert_eq!(after.boards[0].models, ["model-a", "model-b"]);
    let gw = after
        .resources
        .iter()
        .find(|t| t.name == "gateway")
        .expect("the gateway is listed");
    assert_eq!(gw.state, "ready");

    // A board that goes is no longer described.
    board.withdraw().unwrap();
    gateway.withdraw().unwrap();
    let gone = read(&reader).expect("the description");
    assert!(gone.boards.is_empty());
    assert!(!gone.gateway);
}
