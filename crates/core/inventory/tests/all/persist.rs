//! Persistence: round trip, older files, unusable files set aside, and a
//! crash that leaves a temp file behind.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use atlas_inventory::{Inventory, JsonFileStore, LoadOutcome, Presence};
use atlas_types::{CapabilitySet, DeviceKey, Identity, LinkId, LinkKind};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A scratch directory unique to one test, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "atlas-inventory-{label}-{}-{n}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn file(&self) -> PathBuf {
        self.0.join("inventory.json")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn sample() -> Inventory {
    let mut inventory = Inventory::new();
    let identity = Identity {
        key: DeviceKey::from_static("sample-soc", "1000abcd"),
        model: Some("sample-board".into()),
        state: atlas_types::DeviceState::Running,
        lemnos: atlas_types::LemnosState::Absent,
        versions: BTreeMap::from([("os".to_string(), "1.0.0".to_string())]),
        name: None,
        link: LinkId::new("eth:enp3s0"),
        address: "10.53.38.11".into(),
        attributes: BTreeMap::new(),
    };
    inventory.observe(identity, LinkKind::Ethernet, CapabilitySet::new(), 1_000);
    inventory.set_label(
        &DeviceKey::from_static("sample-soc", "1000abcd"),
        Some("cam".into()),
        2_000,
    );
    inventory
}

fn only_device(inventory: &Inventory) -> &atlas_inventory::DeviceRecord {
    let all = inventory.all();
    assert_eq!(all.len(), 1);
    all[0]
}

#[test]
fn a_saved_inventory_loads_back() {
    let scratch = Scratch::new("roundtrip");
    let store = JsonFileStore::new(scratch.file());
    store.save(&sample()).unwrap();

    let (loaded, outcome) = store.load();
    assert!(
        matches!(
            outcome,
            LoadOutcome::Restored {
                skipped_records: 0,
                dropped_values: 0
            }
        ),
        "{outcome:?}"
    );
    let record = only_device(&loaded);
    assert_eq!(record.label.as_deref(), Some("cam"));
    assert_eq!(
        record.presence,
        Presence::Offline,
        "nothing is online until seen"
    );
    assert_eq!(record.links.len(), 1);
    assert!(
        !scratch.0.join("inventory.json.tmp").exists(),
        "temp file renamed away"
    );
}

#[test]
fn a_missing_file_is_a_fresh_start() {
    let scratch = Scratch::new("fresh");
    let (inventory, outcome) = JsonFileStore::new(scratch.file()).load();
    assert_eq!(outcome, LoadOutcome::Fresh);
    assert!(inventory.all().is_empty());
}

#[test]
fn an_older_file_without_newer_fields_loads() {
    let scratch = Scratch::new("older");
    fs::write(scratch.file(), br#"{"version":0,"devices":[]}"#).unwrap();
    let (inventory, outcome) = JsonFileStore::new(scratch.file()).load();
    assert!(
        matches!(
            outcome,
            LoadOutcome::Restored {
                skipped_records: 0,
                dropped_values: 0
            }
        ),
        "{outcome:?}"
    );
    assert!(inventory.all().is_empty());
}

#[test]
fn a_corrupt_file_is_set_aside_and_the_app_starts_empty() {
    let scratch = Scratch::new("corrupt");
    fs::write(scratch.file(), b"{ this is not json").unwrap();

    let (inventory, outcome) = JsonFileStore::new(scratch.file()).load();
    assert!(inventory.all().is_empty());
    let LoadOutcome::Reset { aside, .. } = outcome else {
        panic!("a corrupt file must be reset, got {outcome:?}");
    };
    let aside = aside.expect("moved aside");
    assert!(
        !scratch.file().exists(),
        "the bad file no longer blocks the next save"
    );
    assert_eq!(fs::read(aside).unwrap(), b"{ this is not json");
}

#[test]
fn a_file_from_a_newer_atlas_loads_what_this_build_understands() {
    let scratch = Scratch::new("newer");
    fs::write(
        scratch.file(),
        br#"{"version":99,"devices":[],"future-field":true}"#,
    )
    .unwrap();
    let (inventory, outcome) = JsonFileStore::new(scratch.file()).load();
    assert!(inventory.all().is_empty());
    assert_eq!(
        outcome,
        LoadOutcome::Restored {
            skipped_records: 0,
            dropped_values: 0
        }
    );
    assert!(scratch.file().exists(), "a readable file is not set aside");
}

#[test]
fn a_newer_file_is_copied_aside_before_the_first_save_over_it() {
    let scratch = Scratch::new("newer-copy");
    let newer = br#"{"version":7,"devices":[],"future-field":true}"#;
    fs::write(scratch.file(), newer).unwrap();
    let store = JsonFileStore::new(scratch.file());
    store.save(&sample()).unwrap();

    let copy = scratch.0.join("inventory.json.newer-7");
    assert_eq!(fs::read(&copy).unwrap(), newer, "the copy is the old bytes");
    let saved: serde_json::Value =
        serde_json::from_slice(&fs::read(scratch.file()).unwrap()).unwrap();
    assert_eq!(saved["version"], 1, "the save wrote this build's format");
}

#[test]
fn an_existing_newer_copy_is_never_overwritten() {
    let scratch = Scratch::new("newer-copy-kept");
    let copy = scratch.0.join("inventory.json.newer-7");
    fs::write(&copy, br#"{"version":7,"first":true}"#).unwrap();
    fs::write(
        scratch.file(),
        br#"{"version":7,"devices":[],"second":true}"#,
    )
    .unwrap();

    JsonFileStore::new(scratch.file())
        .save(&Inventory::new())
        .unwrap();

    assert_eq!(
        fs::read(&copy).unwrap(),
        br#"{"version":7,"first":true}"#,
        "the first copy stays"
    );
}

#[test]
fn a_current_or_older_file_gets_no_copy() {
    let scratch = Scratch::new("no-copy");
    fs::write(scratch.file(), br#"{"version":1,"devices":[]}"#).unwrap();
    JsonFileStore::new(scratch.file())
        .save(&Inventory::new())
        .unwrap();
    let copies: Vec<_> = fs::read_dir(&scratch.0)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .filter(|name| name.to_string_lossy().contains(".newer-"))
        .collect();
    assert!(copies.is_empty(), "no copy for a current file: {copies:?}");
}

#[test]
fn a_crash_mid_save_leaves_the_last_good_file() {
    let scratch = Scratch::new("crash");
    let store = JsonFileStore::new(scratch.file());
    store.save(&sample()).unwrap();
    // A save that died after writing the temp file, before the rename.
    fs::write(scratch.0.join("inventory.json.tmp"), b"partial").unwrap();

    let (loaded, outcome) = store.load();
    assert!(
        matches!(
            outcome,
            LoadOutcome::Restored {
                skipped_records: 0,
                dropped_values: 0
            }
        ),
        "{outcome:?}"
    );
    assert_eq!(only_device(&loaded).label.as_deref(), Some("cam"));

    store.save(&loaded).unwrap();
    assert!(!Path::new(&scratch.0.join("inventory.json.tmp")).exists());
}

#[test]
fn the_power_cycle_survives_a_restart() {
    let scratch = Scratch::new("cycles");
    let store = JsonFileStore::new(scratch.file());
    let mut inventory = sample();
    inventory.begin_power_cycle("robot-a", 5_000);
    inventory.end_power_cycle("robot-a", 6_000);
    store.save(&inventory).unwrap();

    let (loaded, _) = store.load();
    assert_eq!(loaded.power_cycles("robot-a").len(), 1);
    assert_eq!(loaded.power_cycles("robot-a")[0].ended_ms, Some(6_000));
}

/// Saves a sample, then edits its JSON, the way a newer Atlas would have
/// written it.
fn save_then_edit(scratch: &Scratch, edit: impl FnOnce(&mut serde_json::Value)) {
    let store = JsonFileStore::new(scratch.file());
    let mut inventory = sample();
    inventory.observe(
        Identity {
            key: DeviceKey::from_static("sample-soc", "2000beef"),
            model: Some("sample-board".into()),
            state: atlas_types::DeviceState::Running,
            lemnos: atlas_types::LemnosState::Absent,
            versions: BTreeMap::new(),
            name: None,
            link: LinkId::new("eth:enp3s0"),
            address: "10.53.38.12".into(),
            attributes: BTreeMap::new(),
        },
        LinkKind::Ethernet,
        CapabilitySet::new(),
        1_000,
    );
    store.save(&inventory).unwrap();
    let mut json: serde_json::Value =
        serde_json::from_slice(&fs::read(scratch.file()).unwrap()).unwrap();
    edit(&mut json);
    fs::write(scratch.file(), serde_json::to_vec(&json).unwrap()).unwrap();
}

#[test]
fn unknown_values_inside_a_record_drop_only_those_values() {
    let scratch = Scratch::new("unknown-values");
    save_then_edit(&scratch, |json| {
        let device = &mut json["devices"][0];
        device["capabilities"]["kinds"] = serde_json::json!(["update", "from-the-future"]);
        device["links"][0]["kind"] = serde_json::json!("from-the-future");
        device["history"][0]["kind"] = serde_json::json!("from-the-future");
    });

    let (loaded, outcome) = JsonFileStore::new(scratch.file()).load();
    assert_eq!(
        outcome,
        LoadOutcome::Restored {
            skipped_records: 0,
            dropped_values: 3
        }
    );
    let record = loaded
        .get(&DeviceKey::from_static("sample-soc", "1000abcd"))
        .unwrap();
    assert!(
        record
            .capabilities
            .grants(atlas_types::CapabilityKind::Update)
    );
    assert!(
        record.links.is_empty(),
        "the one link was of an unknown kind"
    );
    assert_eq!(
        record.history.len(),
        1,
        "only the unknown history entry is dropped"
    );
    assert_eq!(
        record.label.as_deref(),
        Some("cam"),
        "the rest of the record is kept"
    );
    assert_eq!(loaded.all().len(), 2, "the file is not set aside");
}

#[test]
fn an_unreadable_record_costs_only_that_record() {
    let scratch = Scratch::new("unknown-state");
    save_then_edit(&scratch, |json| {
        json["devices"][1]["identity"]["state"] = serde_json::json!("warp-drive");
    });

    let (loaded, outcome) = JsonFileStore::new(scratch.file()).load();
    assert_eq!(
        outcome,
        LoadOutcome::Restored {
            skipped_records: 1,
            dropped_values: 0
        }
    );
    assert!(
        loaded
            .get(&DeviceKey::from_static("sample-soc", "1000abcd"))
            .is_some()
    );
    assert!(
        loaded
            .get(&DeviceKey::from_static("sample-soc", "2000beef"))
            .is_none()
    );
    assert!(scratch.file().exists(), "a readable file is not set aside");
}

#[test]
fn an_unknown_robot_or_alias_value_costs_only_itself() {
    let scratch = Scratch::new("unknown-alias");
    save_then_edit(&scratch, |json| {
        json["aliases"] = serde_json::json!([{"alias": 5}]);
        json["robots"] = serde_json::json!([{"name": 7}]);
    });
    let (loaded, outcome) = JsonFileStore::new(scratch.file()).load();
    assert_eq!(
        outcome,
        LoadOutcome::Restored {
            skipped_records: 0,
            dropped_values: 2
        }
    );
    assert_eq!(loaded.all().len(), 2);
}

#[test]
fn a_file_written_before_keys_and_lemnos_states_loaded_as_board_devices() {
    // The shape before this change: each key an object with `family` and `serial`, and an
    // identity with no Lemnos state.
    let scratch = Scratch::new("before-kinds");
    save_then_edit(&scratch, |json| {
        for device in json["devices"].as_array_mut().unwrap() {
            let text = device["key"].as_str().unwrap().to_owned();
            let (family, serial) = text.split_once(':').unwrap();
            let old = serde_json::json!({ "family": family, "serial": serial });
            device["key"] = old.clone();
            device["identity"]["key"] = old;
            device["identity"].as_object_mut().unwrap().remove("lemnos");
        }
    });

    let (loaded, outcome) = JsonFileStore::new(scratch.file()).load();
    assert_eq!(
        outcome,
        LoadOutcome::Restored {
            skipped_records: 0,
            dropped_values: 0
        }
    );
    let record = loaded
        .get(&DeviceKey::from_static("sample-soc", "2000beef"))
        .expect("the older record loads under its board key");
    assert!(record.key.is_board());
    assert_eq!(record.identity.lemnos, atlas_types::LemnosState::Absent);
}

#[test]
fn only_real_boards_are_remembered_after_boot() {
    use atlas_types::DeviceState;
    let scratch = Scratch::new("temporary-boot");
    let store = JsonFileStore::new(scratch.file());
    let mut live = Inventory::new();
    let mut records = vec![];
    for (serial, state, reported) in [
        ("rom", DeviceState::BootRom, None),
        ("ram", DeviceState::Recovery, Some("flasher")),
        ("old", DeviceState::Recovery, None),
        ("named", DeviceState::Recovery, None),
        ("real", DeviceState::Recovery, Some("recovery")),
        ("os", DeviceState::Running, None),
    ] {
        let mut id = only_device(&sample()).identity.clone();
        id.key = DeviceKey::from_static("sample-soc", serial);
        id.state = state;
        id.name = Some("flasher".into());
        id.versions.clear();
        id.attributes
            .insert("offers".into(), "indicator/1 system.flash/1".into());
        if let Some(value) = reported {
            id.attributes.insert("orion.state".into(), value.into());
        }
        let key = id.key.clone();
        live.observe(id, LinkKind::UsbNetwork, CapabilitySet::new(), 12);
        if reported == Some("flasher") {
            assert!(live.get(&key).is_none(), "never add a signed RAM flasher");
            continue;
        }
        if serial == "named" {
            live.set_label(&key, Some("Left".into()), 15);
        }
        records.push(live.get(&key).unwrap().clone());
    }
    let check = |inventory: Inventory| {
        let get = |s| {
            inventory
                .get(&DeviceKey::from_static("sample-soc", s))
                .unwrap()
        };
        assert_eq!(inventory.all().len(), 3);
        assert_eq!(get("real").identity.name.as_deref(), Some("flasher"));
        assert_eq!(get("os").identity.state, DeviceState::Running);
        let named = get("named");
        assert_eq!(named.label.as_deref(), Some("Left"));
        assert_eq!(named.identity.name, None);
        assert!(named.identity.attributes.is_empty());
        assert_eq!(named.presence, Presence::Offline);
    };
    store.save(&live).unwrap();
    assert_eq!(
        live.all().len(),
        5,
        "saving must not change a live selection"
    );
    let saved: serde_json::Value =
        serde_json::from_slice(&fs::read(store.path()).unwrap()).unwrap();
    assert_eq!(saved["devices"].as_array().unwrap().len(), 3);
    check(store.load().0);
    fs::write(
        store.path(),
        serde_json::json!({"version":1,"devices":records}).to_string(),
    )
    .unwrap();
    check(store.load().0);
}

#[test]
fn a_flasher_cannot_overwrite_the_installed_identity_at_the_same_serial() {
    let mut inventory = sample();
    let mut flasher = only_device(&inventory).identity.clone();
    flasher.name = Some("temporary".into());
    flasher.state = atlas_types::DeviceState::Recovery;
    flasher
        .attributes
        .insert("orion.state".into(), "flasher".into());
    let before = inventory.clone();
    inventory.observe(flasher, LinkKind::UsbNetwork, CapabilitySet::new(), 3_000);
    assert_eq!(inventory, before);
}
