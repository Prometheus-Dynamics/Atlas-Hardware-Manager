use super::*;

const HUB: &str = "sha256:aaaaaaaabbbbbbbbccccccccdddddddd";
const OTHER: &str = "sha256:11111111222222223333333344444444";
const CAMERA: &str = "sha256:00112233445566778899aabbccddeeff";

fn address(id: u8) -> Address {
    format!("orion+tcp://192.0.2.{id}:9200").parse().unwrap()
}

// Use Orion’s own list parser and route construction, with no network calls.
#[derive(Debug)]
struct List {
    controller: Address,
    fingerprint: &'static str,
    text: String,
}

fn heard(lists: &[List]) -> HeardSource {
    HeardSource(
        lists
            .iter()
            .map(|list| {
                (
                    (list.controller.to_string(), list.fingerprint.to_owned()),
                    orion::heard::read(&list.text),
                )
            })
            .collect(),
    )
}

fn route(id: u8) -> Address {
    format!("{}/cam", address(id)).parse().unwrap()
}

fn hub() -> List {
    List {
        controller: address(1),
        fingerprint: HUB,
        text: format!("cam 10.0.0.7 9200 {CAMERA} - running on synced open 1 pass"),
    }
}

fn scan(
    direct: Vec<Address>,
    source: &[List],
    fingerprint: impl FnMut(&Address) -> Option<String>,
) -> Vec<Address> {
    found_on(direct, heard(source), BTreeSet::new(), fingerprint)
}

#[test]
fn two_addresses_for_one_signed_node_offer_it_once() {
    let other = "orion+tcp://[2001:db8::1]:9200".parse().unwrap();
    let found = found_on(
        vec![address(1), other],
        HeardSource::default(),
        BTreeSet::new(),
        |_| Some(CAMERA.into()),
    );
    assert_eq!(found, [address(1)]);
}

#[test]
fn direct_wins_even_when_the_controller_comes_first() {
    let camera = List {
        controller: address(2),
        fingerprint: CAMERA,
        text: String::new(),
    };
    let found = scan(vec![address(1), address(2)], &[hub(), camera], |at| {
        assert!(at == &address(1) || at == &address(2), "no indirect probe");
        Some(if at == &address(1) { HUB } else { CAMERA }.into())
    });
    assert_eq!(found, [address(1), address(2)]);
}

#[test]
fn a_direct_answer_on_another_link_suppresses_only_the_indirect_route() {
    let elsewhere = BTreeSet::from([HUB.to_owned(), CAMERA.to_owned()]);
    let found = found_on(vec![address(1)], heard(&[hub()]), elsewhere, |at| {
        assert_eq!(at, &address(1));
        Some(HUB.into())
    });
    assert_eq!(found, [address(1)]);
}

#[test]
fn a_serial_peer_cannot_relay() {
    let serial: Address = "serial:/dev/test@115200".parse().unwrap();
    let found = scan(vec![serial.clone()], &[], |_| Some(HUB.into()));
    assert_eq!(found, [serial]);
}

#[test]
fn only_one_hop_and_one_offer_for_aliases_and_cycles() {
    let mut list = hub();
    list.text.push_str(&format!(
        "\nself 10.0.0.1 9200 {HUB} - running off - open 2 pass\n\
         alias 10.0.0.8 9200 {CAMERA} - running on - open 3 pass"
    ));
    let found = scan(vec![address(1)], &[list], |at| {
        if at == &address(1) {
            return Some(HUB.into());
        }
        assert_eq!(at, &route(1), "only the first route is needed");
        Some(CAMERA.into())
    });
    assert_eq!(found, [address(1), route(1)]);
}

#[test]
fn no_permission_or_unusable_announcement_never_starts_a_session() {
    let list = List {
        text: format!(
            "old 10.0.0.2 9200 {CAMERA} - running on - open 1\n\
             stale 10.0.0.2 9200 {CAMERA} - running on - open 150000 pass\n\
             denied 10.0.0.3 9200 {CAMERA} - running on - enrolled 1 -\n\
             missing 10.0.0.4 9200 - - - - - open 1 pass\n\
             short 10.0.0.5 9200 sha256:1234 - - - - open 1 pass\n\
             revoked 10.0.0.6 9200 {CAMERA} - - - - revoked 1 pass\n\
             mismatch 10.0.0.7 9200 {CAMERA} - - - - key-mismatch 1 pass\n\
             cam#name 10.0.0.8 9200 {CAMERA} - - - - open 1 pass\n\
             a/b 10.0.0.9 9200 {CAMERA} - - - - open 1 pass"
        ),
        ..hub()
    };
    let found = scan(vec![address(1)], &[list], |at| {
        assert_eq!(at, &address(1));
        Some(HUB.into())
    });
    assert_eq!(found, [address(1)]);
}

#[test]
fn a_denied_or_mismatched_session_cannot_hide_a_working_route() {
    let second = List {
        controller: address(2),
        fingerprint: OTHER,
        ..hub()
    };
    let lists = [hub(), second];
    for first in [None, Some(OTHER)] {
        let mut tried = Vec::new();
        let found = scan(vec![address(1), address(2)], &lists, |at| {
            tried.push(at.clone());
            if at == &address(1) {
                Some(HUB.into())
            } else if at == &address(2) {
                Some(OTHER.into())
            } else if at == &route(1) {
                first.map(str::to_owned)
            } else {
                Some(CAMERA.into())
            }
        });
        assert_eq!(tried, [address(1), address(2), route(1), route(2)]);
        assert_eq!(found, [address(1), address(2), route(2)]);
    }
}

#[test]
fn a_lost_controller_or_a_withdrawn_listing_drops_the_route() {
    let mut lists = [hub()];
    let discover = |lists: &[List; 1], up: bool| {
        scan(vec![address(1)], lists, |at| {
            if at == &address(1) {
                up.then(|| HUB.into())
            } else {
                Some(CAMERA.into())
            }
        })
    };
    assert_eq!(discover(&lists, true), [address(1), route(1)]);
    assert!(discover(&lists, false).is_empty());
    lists[0].text.clear();
    assert_eq!(discover(&lists, true), [address(1)]);
}
