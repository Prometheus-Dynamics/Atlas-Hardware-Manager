//! A loopback controller with Orion's real file service, signed hello and pass-through.
//! Only the heard list and the names the controller will pass are controlled by the test.
use std::cell::RefCell;
use std::net::SocketAddr;
use std::rc::Rc;

use orion_file_offers::{FileOffersService, OwnFiles, OwnName, Reading, Ready};
use orion_keys::{Keys, KeysConfig, SharedKeys};
use orion_server::{Comm, Limits, Security, Sessions};
use orion_tcp::{PassTo, TcpCarrier, TcpOptions};

use super::*;

#[derive(Clone, Default)]
struct List(Rc<RefCell<String>>);

impl OwnFiles for List {
    fn prefix(&self) -> &str {
        "orion/"
    }

    fn names(&self) -> Vec<OwnName> {
        vec![OwnName {
            name: "orion/boards".into(),
            max_bytes: 4096,
            user_data: false,
        }]
    }

    // Like the controller, rebuild the list from the current announcements on each new fetch.
    fn live(&self, name: &str) -> bool {
        name == "orion/boards"
    }

    fn read(&mut self, name: &str, _: &Sessions, _: Ready) -> Reading {
        assert_eq!(name, "orion/boards");
        Reading::Now(self.0.borrow().as_bytes().to_vec())
    }
}

async fn controller(camera: SocketAddr, list: List) -> SocketAddr {
    let security = Security::Off;
    let keys = SharedKeys::new(Keys::open(KeysConfig::in_memory("lab"), security).unwrap());
    let name = "controller".parse::<orion::types::NodeName>().unwrap();
    let comm = Comm::new(
        name.clone(),
        security,
        Some(Rc::new(keys.clone())),
        Limits::default(),
    );
    comm.add_service(orion_hello::Hello::new(name, keys.clone(), None));
    comm.add_service(FileOffersService::standard().with_own(&comm, list));
    let pass: PassTo = Rc::new(move |name| match name {
        "cam" | "alias" => vec![camera],
        _ => Vec::new(),
    });
    let carrier = TcpCarrier::bind(
        ([127, 0, 0, 1], 0).into(),
        TcpOptions {
            security,
            keys,
            max_frame: 64 * 1024,
            handshake: DEADLINE,
        },
    )
    .await
    .unwrap()
    .pass_through(pass);
    let at = carrier.local_addr().unwrap();
    tokio::task::spawn_local(async move { comm.serve(carrier).await });
    at
}

async fn wait_for(driver: &BoardDriver, address: &str, ready: fn(&Presence) -> bool) {
    tokio::time::timeout(DEADLINE, async {
        loop {
            driver.discover(&usb_link()).await.unwrap();
            if let Some(handle) = driver.sessions().existing(address) {
                handle.watch().wait_for(ready).await.unwrap();
                return;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("session reaches the expected state");
}

#[tokio::test]
async fn a_live_list_passes_only_current_matches_and_respects_manual_off_and_pins() {
    tokio::task::LocalSet::new()
        .run_until(check_live_list())
        .await;
}

async fn check_live_list() {
    let camera = SimNode::start_owned(scratch("heard-cam"), &running_board(), None).unwrap();
    let hello = camera.connect("fixture").unwrap().node().unwrap();
    let list = List::default();
    let hub = controller(camera.network(), list.clone()).await;
    let driver = BoardDriver::new(vec![
        Seed::new(LinkId::new(LINK), &format!("orion+tcp://{hub}")).unwrap(),
    ]);
    let link = usb_link();
    let only_controller = [offered(&driver, &link).await];
    assert_eq!(only_controller[0].address, format!("orion+tcp://{hub}"));
    let route: Address = format!("orion+tcp://{hub}/cam").parse().unwrap();
    let address = route.to_string();
    let key = hello.fingerprint;
    let say = |text| *list.0.borrow_mut() = text;
    let scan = || driver.discover(&link);
    // A stale entry, missing permission and an older list cannot start a monitor.
    for via in ["150000 pass", "1 -", "1"] {
        say(format!(
            "cam 10.0.0.4 9200 {key} - running off - open {via}"
        ));
        assert_eq!(scan().await.unwrap(), only_controller);
        assert!(driver.sessions().existing(&address).is_none());
    }
    // The list offers a route, but the controller refuses to forward it.
    say(format!(
        "denied 10.0.0.4 9200 {key} - running off - open 1 pass"
    ));
    wait_for(&driver, &format!("orion+tcp://{hub}/denied"), |p| {
        matches!(p, Presence::Lost(_))
    })
    .await;
    assert_eq!(scan().await.unwrap(), only_controller);
    // The far node answers and proves a different key than the one claimed.
    say(
        "cam 10.0.0.4 9200 sha256:00000000000000000000000000000000 - running off - open 1 pass"
            .into(),
    );
    wait_for(&driver, &address, |p| matches!(p, Presence::Found(_))).await;
    assert_eq!(scan().await.unwrap(), only_controller);
    assert_eq!(
        driver.sessions().existing(&address).unwrap().node_key(),
        Some(hello.public_key)
    );

    let current = format!("cam 10.0.0.4 9200 {key} - running off - open 1 pass");
    say(format!(
        "{current}\nalias 10.0.0.5 9200 {key} - running off - open 1 pass"
    ));
    let found = scan().await.unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(found[1].address, address);
    assert_eq!(
        identify(&driver, &found[1]).await.key,
        DeviceKey::from_static("test-family", SERIAL)
    );
    assert!(
        driver
            .sessions()
            .existing(&format!("orion+tcp://{hub}/alias"))
            .is_none()
    );

    say(String::new());
    assert_eq!(scan().await.unwrap(), only_controller);
    say(current);
    driver.turn_off(&address);
    assert_eq!(scan().await.unwrap(), only_controller);
    assert!(driver.sessions().existing(&address).is_none());
    driver.know_key(&route, [42; 32]);
    driver.turn_on(&address);
    wait_for(&driver, &address, |p| {
        matches!(p, Presence::Replaced { .. })
    })
    .await;
    assert_eq!(scan().await.unwrap(), only_controller);
}

#[tokio::test]
async fn a_direct_session_wins_over_the_same_signed_board_through_a_controller() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let camera = SimNode::start_owned(scratch("heard-direct"), &Kind::Plain, None).unwrap();
            let key = camera
                .connect("fixture")
                .unwrap()
                .node()
                .unwrap()
                .fingerprint;
            let list = List::default();
            let hub = controller(camera.network(), list.clone()).await;
            let driver = BoardDriver::new(
                [hub, camera.network()]
                    .into_iter()
                    .map(|at| Seed::new(LinkId::new(LINK), &format!("orion+tcp://{at}")).unwrap())
                    .collect(),
            );
            let direct = format!("orion+tcp://{}", camera.network());
            for address in [&format!("orion+tcp://{hub}"), &direct] {
                wait_for(&driver, address, |p| matches!(p, Presence::Found(_))).await;
            }
            *list.0.borrow_mut() = format!("cam 10.0.0.4 9200 {key} - running off - open 1 pass");
            let found = driver.discover(&usb_link()).await.unwrap();
            assert_eq!(found.len(), 2);
            assert_eq!(found[1].address, direct);
            assert!(
                driver
                    .sessions()
                    .existing(&format!("orion+tcp://{hub}/cam"))
                    .is_none()
            );
        })
        .await;
}
