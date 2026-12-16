//! The simulated board's add-ons (HeliOS `docs/addons.md`): HeliOS's own add-on store (`helios_addons::store`, the
//! code helios-addond runs on a board) against a stand-in for the board's system, so every `addon.*` answer, refusal
//! and word is the board's. What is simulated is only what the store asks of the system: units start when asked and
//! stay up, the journal is a line per unit, no port is in use.
//!
//! The simulated board starts with six add-ons installed, signed with [`SEED`] (a test key the board trusts), one of
//! each case the app draws:
//!
//! - `keys-only`: claims (one per camera) and settings of every type, no page;
//! - `every-part`: a described page using every part, with a part this Atlas does not know, a part naming a call the
//!   page does not declare and one whose required argument nothing fills; installed at 0.1.0 then 0.2.0, so it has a
//!   version to roll back to;
//! - `own-ui`: its own web UI on a port claim, a network name and the LED ring;
//! - `port-a` and `port-b`: the same exact port, so `port-b`'s claim is unmet and names its holder;
//! - `old-api`: needs a board API this board does not offer (`needs_update`), with a page of a newer format version.
//!
//! [`SimAddons::showcase`] puts another set in their place, for the app's videos: three add-ons with icons, running,
//! nothing refused.
//!
//! A running add-on that declares calls offers them as actions of its own Orion resource `addon-<name>`, on its own
//! Orion session as its process would: stopped, disabled or removed, its session ends and its actions go with it.
//! The calls of `every-part` and `pipeline-slots` answer from [`Parts`]; another add-on's calls answer that the simulated add-on serves
//! none.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use helios_addons::package::{self, TrustedKey};
use helios_addons::starts::Starts;
use helios_addons::store::{BoardFacts, Store, System, UnitSpec};
use orion::actions::{ActionDecl, Outcome, Registration, Request, Target};
use orion::types::ResourceName;
use orion::{Address, Orion};
use serde_json::{Value, json};

/// The seed of the key the simulated board trusts for add-ons. A test key, nothing else signs with it.
pub const SEED: [u8; 32] = *b"atlas-sim-addon-key, tests only.";
/// Its owner, as the board's key list names it.
pub const KEY_OWNER: &str = "atlas-sim";
/// The seed of a key the simulated board does not trust.
pub const UNTRUSTED_SEED: [u8; 32] = *b"a key the simulated board lacks.";
/// The simulated board's cameras, as the store names them.
pub const CAMERAS: [&str; 2] = ["cam0", "cam1"];
/// The board's family, as its add-on facts give it.
const FAMILY: &str = "sim";
const ARCH: &str = "aarch64";
/// How long a program that says itself when it is ready takes to.
const READY_AFTER: Duration = Duration::from_secs(3);
/// The uid and gid every add-on account has here.
const ACCOUNT: (u32, u32) = (60_001, 60_001);

/// The calls of the add-on manager that change something: after one, the providers follow the list.
const CHANGES: [&str; 8] = [
    "addon.install",
    "addon.enable",
    "addon.disable",
    "addon.remove",
    "addon.rollback",
    "addon.claims.set",
    "addon.settings.set",
    "addon.cameras.set",
];

/// The board API's version, as HeliOS's `api/board.toml` at the pin says it (`interface`): the board offers that.
fn board_api() -> String {
    let text = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../helios/api/board.toml"
    ));
    let table: toml::Table = text.parse().expect("helios/api/board.toml parses");
    table
        .get("interface")
        .and_then(toml::Value::as_str)
        .unwrap_or("1.0")
        .to_owned()
}

/// What the store asks of the board's system, simulated: units run once started, nothing else listens. An add-on
/// made to fail ([`SimAddons::fail`]) has its units `failed` until they are started again.
#[derive(Default)]
struct SimSystem {
    active: RefCell<BTreeSet<String>>,
    /// When each unit that says itself when it is ready (`ready = "notify"`) says so.
    ready: RefCell<BTreeMap<String, Instant>>,
    failed: RefCell<BTreeSet<String>>,
}

impl System for SimSystem {
    fn write_units(&self, _: &[UnitSpec]) -> Result<(), String> {
        Ok(())
    }
    fn remove_units(&self, units: &[String]) -> Result<(), String> {
        self.stop(units)
    }
    fn stop(&self, units: &[String]) -> Result<(), String> {
        let mut active = self.active.borrow_mut();
        for unit in units {
            active.remove(unit);
        }
        Ok(())
    }
    fn restart(&self, units: &[String], wait: bool) -> Result<(), String> {
        let mut failed = self.failed.borrow_mut();
        let mut ready = self.ready.borrow_mut();
        for unit in units {
            failed.remove(unit);
            ready.remove(unit);
            if !wait {
                ready.insert(unit.clone(), Instant::now() + READY_AFTER);
            }
        }
        self.active.borrow_mut().extend(units.iter().cloned());
        Ok(())
    }
    fn signal_hup(&self, _: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn unit_state(&self, unit: &str) -> String {
        if self.failed.borrow().contains(unit) {
            "failed"
        } else if self.active.borrow().contains(unit) {
            let starts = self.ready.borrow().get(unit).copied();
            if starts.is_some_and(|ready| Instant::now() < ready) {
                "activating"
            } else {
                "active"
            }
        } else {
            "inactive"
        }
        .to_owned()
    }
    fn journal(&self, units: &[String], lines: u32) -> Result<String, String> {
        let active = self.active.borrow();
        let mut out = Vec::new();
        for unit in units {
            out.push(format!("{unit}: started"));
            out.push(if active.contains(unit) {
                format!("{unit}: running")
            } else {
                format!("{unit}: stopped")
            });
        }
        let keep = out.len().saturating_sub(lines as usize);
        Ok(out.split_off(keep).join("\n"))
    }
    fn mdns(&self, _: &str, _: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn listening_ports(&self) -> BTreeSet<u16> {
        BTreeSet::new()
    }
    fn hostname(&self) -> String {
        crate::helios::IMAGE_HOSTNAME.to_owned()
    }
    fn cameras(&self) -> Vec<String> {
        CAMERAS.iter().map(|c| (*c).to_owned()).collect()
    }
    fn account_ids(&self, _: &str, _: &str) -> Option<(u32, u32)> {
        Some(ACCOUNT)
    }
    fn chown(&self, _: &Path, _: u32, _: u32) -> Result<(), String> {
        Ok(())
    }
    fn resource_live(&self, _: &str) -> bool {
        false
    }
    // One boot, a good one, as the simulated board has; its security switch is off (Atlas turns it on nowhere yet).
    fn boot_id(&self) -> String {
        "sim-boot".to_owned()
    }
    fn boot_good(&self) -> bool {
        true
    }
    fn security_on(&self) -> bool {
        false
    }
}

fn facts() -> BoardFacts {
    let pool: Vec<String> = (1..=16).map(|n| format!("\"helios-addon-{n}\"")).collect();
    toml::from_str(&format!(
        "family = \"{FAMILY}\"\n[interfaces]\nboard-api = \"{}\"\naddon-format = \"1.0\"\naddon-page = \"1.0\"\n\
         base-libs = \"1.0\"\nstyx-ipc = \"5.0\"\n[accounts]\npool = [{}]\ngroup = \"helios-addons\"\n\
         [reserved]\nports = [5800, 5810, 9200]\nnt-tables = [\"helios\"]\n",
        board_api(),
        pool.join(", ")
    ))
    .expect("the simulated add-on facts parse")
}

/// The keys the simulated board trusts for add-ons: [`SEED`]'s.
#[must_use]
pub fn trusted_keys() -> Vec<TrustedKey> {
    package::parse_keys(&format!("{} {KEY_OWNER}", package::public_hex(&SEED)))
}

/// One test add-on: its manifest and page.
struct Spec {
    name: &'static str,
    manifest: String,
    page: Option<&'static str>,
}

const EVERY_PART_PAGE: &str = include_str!("addons/every-part.page.toml");
const PIPELINE_SLOTS_PAGE: &str = include_str!("addons/pipeline-slots.page.toml");
const OLD_API_PAGE: &str = "format = \"addon-page\"\nversion = 2\ntitle = \"Old API\"\n\n\
[[call]]\nname = \"state.get\"\nargs = []\nok = \"json\"\npolicy = \"read\"\n\n\
[[section]]\ntitle = \"State\"\nparts = [\n  { kind = \"status\", read = \"state.get\", every_ms = 1000 },\n  \
{ kind = \"help\", text = \"Drawn from a page of a newer format version.\" },\n]\n";

/// The summary every test add-on's manifest has.
const SUMMARY: &str = "A test add-on of the simulated board";

fn manifest(name: &str, title: &str, version: &str, body: &str) -> String {
    format!(
        "[addon]\nformat = \"helios-addon\"\nname = \"{name}\"\ntitle = \"{title}\"\nversion = \"{version}\"\n\
         arch = \"{ARCH}\"\nsummary = \"{SUMMARY}\"\n\n\
         [[run]]\ninstance = \"main\"\nexec = \"bin/run\"\n\n{body}"
    )
}

fn spec(name: &str, version: &str) -> Option<Spec> {
    let interfaces = "[requires]\nboard-api = \"^1.0\"\naddon-format = \"^1.0\"\n";
    let described =
        "[requires]\nboard-api = \"^1.0\"\naddon-format = \"^1.0\"\naddon-page = \"^1.0\"\n";
    Some(match name {
        "keys-only" => Spec {
            name: "keys-only",
            manifest: manifest(
                "keys-only",
                "Keys only",
                version,
                &format!(
                    "{interfaces}\n[account]\ngroups = [\"styx\"]\n\n\
                     [[claim]]\nname = \"table\"\nkind = \"nt-table\"\nper = \"camera\"\nprefer = \"keys-${{camera}}\"\n\
                     purpose = \"the table robot code reads this camera under\"\n\n\
                     [[setting]]\nkey = \"json_default\"\ntype = \"bool\"\ndefault = false\nlabel = \"Send the json dump\"\n\
                     help = \"Costs a few kB per frame.\"\n\n\
                     [[setting]]\nkey = \"boot_slot\"\ntype = \"int\"\ndefault = 0\nmin = 0\nmax = 9\nlabel = \"Slot at boot\"\n\n\
                     [[setting]]\nkey = \"rate\"\ntype = \"float\"\ndefault = 30.0\nmin = 1.0\nmax = 120.0\nstep = 0.5\n\
                     label = \"Results per second\"\nrestart = true\n\n\
                     [[setting]]\nkey = \"team\"\ntype = \"string\"\ndefault = \"\"\nlabel = \"Team name\"\n\n\
                     [[setting]]\nkey = \"units\"\ntype = \"choice\"\ndefault = \"m\"\nchoices = [\"m\", \"in\"]\n\
                     label = \"Distance units\"\n"
                ),
            ),
            page: None,
        },
        "every-part" => Spec {
            name: "every-part",
            manifest: manifest(
                "every-part",
                "Every part",
                version,
                &format!(
                    "{described}\n[account]\ngroups = [\"styx\"]\n\n[page]\nkind = \"described\"\n\n\
                     [[setting]]\nkey = \"verbose\"\ntype = \"bool\"\ndefault = false\nlabel = \"Log every call\"\n"
                ),
            ),
            page: Some(EVERY_PART_PAGE),
        },
        "own-ui" => Spec {
            name: "own-ui",
            manifest: manifest(
                "own-ui",
                "Own UI",
                version,
                &format!(
                    "{interfaces}\n[account]\ngroups = [\"styx\"]\n\n[page]\nkind = \"web\"\nclaim = \"web\"\npath = \"/\"\n\n\
                     [[claim]]\nname = \"web\"\nkind = \"port\"\nprefer = 5801\nproto = \"tcp\"\npurpose = \"web UI\"\n\n\
                     [[claim]]\nname = \"host\"\nkind = \"mdns\"\nprefer = \"own-ui\"\nneeded = false\n\
                     purpose = \"its network name\"\n\n\
                     [[claim]]\nname = \"ring\"\nkind = \"hardware\"\nprefer = \"led-ring\"\nexact = true\nneeded = false\n\
                     purpose = \"drives the LED ring\"\n"
                ),
            ),
            page: None,
        },
        "port-a" | "port-b" => Spec {
            name: if name == "port-a" { "port-a" } else { "port-b" },
            manifest: manifest(
                name,
                if name == "port-a" {
                    "Port holder A"
                } else {
                    "Port holder B"
                },
                version,
                &format!(
                    "{interfaces}\n\
                     [[claim]]\nname = \"api\"\nkind = \"port\"\nprefer = 5830\nexact = true\nproto = \"tcp\"\n\
                     purpose = \"robot code reaches it here\"\n"
                ),
            ),
            page: None,
        },
        "old-api" => Spec {
            name: "old-api",
            manifest: manifest(
                "old-api",
                "Old API",
                version,
                "[requires]\nboard-api = \">=2.0, <3\"\naddon-page = \"^1.0\"\n\n[page]\nkind = \"described\"\n",
            ),
            page: Some(OLD_API_PAGE),
        },
        "tag-logger" => Spec {
            name: "tag-logger",
            manifest: manifest(
                "tag-logger",
                "Tag logger",
                version,
                &format!(
                    "{interfaces}\n[[setting]]\nkey = \"keep_days\"\ntype = \"int\"\ndefault = 7\nmin = 1\nmax = 90\n\
                     label = \"Days kept\"\n"
                ),
            ),
            page: None,
        },
        "pipeline-slots" => Spec {
            name: "pipeline-slots",
            manifest: manifest(
                "pipeline-slots",
                "Pipeline slots",
                version,
                "[page]\nkind = \"described\"\n",
            )
            .replace(SUMMARY, "Ten pipelines per camera, ready to switch to"),
            page: Some(PIPELINE_SLOTS_PAGE),
        },
        "match-recorder" => Spec {
            name: "match-recorder",
            manifest: manifest("match-recorder", "Match recorder", version, "")
                .replace(SUMMARY, "Records every match"),
            page: None,
        },
        _ => return None,
    })
}

/// Builds the package of test add-on `name` at `version`, signed with `seed`, under `dir`, with its icons
/// ([`crate::addon_icons::of`]).
fn build(dir: &Path, name: &str, version: &str, seed: &[u8; 32]) -> Result<Vec<u8>, String> {
    build_with(
        dir,
        name,
        version,
        seed,
        crate::addon_icons::of(name, version),
    )
}

/// [`build`] with the icons given: `(manifest key, file name, bytes)`.
fn build_with(
    dir: &Path,
    name: &str,
    version: &str,
    seed: &[u8; 32],
    icons: Vec<(&'static str, &'static str, Vec<u8>)>,
) -> Result<Vec<u8>, String> {
    use std::os::unix::fs::PermissionsExt;
    let mut spec = spec(name, version).ok_or_else(|| format!("no test add-on {name}"))?;
    // The icon keys belong to [addon], before the first [[run]].
    let keys: String = icons
        .iter()
        .map(|(key, file, _)| format!("{key} = \"{file}\"\n"))
        .collect();
    spec.manifest = spec
        .manifest
        .replacen("\n\n[[run]]", &format!("\n{keys}\n[[run]]"), 1);
    if *seed == UNTRUSTED_SEED && version == "0.4.0" {
        spec.manifest = spec
            .manifest
            .replace("\nsummary", "\nboards = [\"field-board\"]\nsummary")
            .replace(
                "exec = \"bin/run\"",
                "exec = \"bin/run\"\nready = \"notify\"\nstart_seconds = 60",
            );
    }
    let tree = dir.join(format!(".tree-{name}-{version}"));
    let _ = fs::remove_dir_all(&tree);
    fs::create_dir_all(tree.join("bin")).map_err(|e| e.to_string())?;
    fs::write(tree.join("bin/run"), b"#!/bin/sh\nexec sleep infinity\n")
        .map_err(|e| e.to_string())?;
    let mode = |path: &Path, mode| fs::set_permissions(path, fs::Permissions::from_mode(mode));
    mode(&tree.join("bin/run"), 0o755).map_err(|e| e.to_string())?;
    mode(&tree.join("bin"), 0o755).map_err(|e| e.to_string())?;
    mode(&tree, 0o755).map_err(|e| e.to_string())?;
    let mut members = vec![("addon.toml", spec.manifest.into_bytes())];
    if let Some(page) = spec.page {
        members.push(("page.toml", page.as_bytes().to_vec()));
    }
    for (_, file, bytes) in icons {
        members.push((file, bytes));
    }
    let built =
        package::build(spec.name, version, &members, &tree, seed).map_err(|e| e.to_string());
    let _ = fs::remove_dir_all(&tree);
    built
}

/// The package files the simulated person can choose to install, by what they show.
///
/// - `new`: an add-on the board does not have (`tag-logger` 0.1.0);
/// - `update`: `every-part` 0.3.0;
/// - `older`: `every-part` 0.1.0, older than the installed one;
/// - `tampered`: `tag-logger` with one byte of its payload changed after signing;
/// - `untrusted`: `tag-logger` signed with a key the board does not trust;
/// - `icon-refused`: `tag-logger` 0.1.0 whose icon has bytes after its PNG end;
/// - `not-a-package`: a text file;
/// - `real`: `tag-logger` 0.4.0 as a real one is made: for one board family (`field-board`), saying itself when it is
///   ready, its file name long, signed with a key this board does not trust. The file `field-board.keys` beside it has
///   that key, as a board's slot key list does, for [`SimAddons::accept`].
///
/// # Errors
///
/// If the file cannot be written, or `kind` is none of these.
pub fn package_file(kind: &str, dir: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let (file, bytes) = match kind {
        "new" => (
            "tag-logger-0.1.0-aarch64.addon",
            build(dir, "tag-logger", "0.1.0", &SEED)?,
        ),
        "update" => (
            "every-part-0.3.0-aarch64.addon",
            build(dir, "every-part", "0.3.0", &SEED)?,
        ),
        "older" => (
            "every-part-0.1.0-aarch64.addon",
            build(dir, "every-part", "0.1.0", &SEED)?,
        ),
        "tampered" => {
            let mut bytes = build(dir, "tag-logger", "0.1.0", &SEED)?;
            // One byte of the payload member's data (its ustar header is the 512 bytes before it).
            let header = bytes
                .windows(15)
                .position(|w| w == b"payload.tar.zst")
                .ok_or("the package has no payload member")?;
            bytes[header + 512 + 16] ^= 0x01;
            ("tag-logger-0.1.0-tampered.addon", bytes)
        }
        "untrusted" => (
            "tag-logger-0.1.0-untrusted.addon",
            build(dir, "tag-logger", "0.1.0", &UNTRUSTED_SEED)?,
        ),
        "icon-refused" => (
            "tag-logger-0.1.0-icon.addon",
            build_with(
                dir,
                "tag-logger",
                "0.1.0",
                &SEED,
                vec![("icon", "icon.png", crate::addon_icons::after_iend())],
            )?,
        ),
        "real" => {
            fs::write(
                dir.join("field-board.keys"),
                format!("{} Field keys\n", package::public_hex(&UNTRUSTED_SEED)),
            )
            .map_err(|e| e.to_string())?;
            (
                "tag-logger-of-the-field-board-0.4.0-release-candidate-2-aarch64.addon",
                build(dir, "tag-logger", "0.4.0", &UNTRUSTED_SEED)?,
            )
        }
        "not-a-package" => ("notes.addon", b"not an add-on\n".to_vec()),
        other => return Err(format!("no test package {other}")),
    };
    let path = dir.join(file);
    fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

/// The simulated board's add-on manager and the add-ons' own sessions.
pub struct SimAddons {
    store: Store<SimSystem>,
    socket: PathBuf,
    providers: BTreeMap<String, Provider>,
    parts: Parts,
}

impl std::fmt::Debug for SimAddons {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SimAddons")
            .field("root", &self.store.root)
            .field("running", &self.providers.keys().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

impl SimAddons {
    /// The add-on manager of the board whose comm core is at `socket`, keeping its add-ons under `dir` (emptied
    /// first), with the six test add-ons installed.
    ///
    /// # Errors
    ///
    /// If a test add-on does not build or install.
    pub fn start(socket: &Path, dir: &Path) -> Result<Self, String> {
        let _ = fs::remove_dir_all(dir);
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let addons = Self {
            store: Store {
                root: dir.join("addons"),
                run_dir: dir.join("run"),
                keys: trusted_keys(),
                secured: Default::default(),
                facts: facts(),
                arch: ARCH.to_owned(),
                sys: SimSystem::default(),
                starts: Starts::new(&dir.join("addons")).into(),
                seen: Default::default(),
            },
            socket: socket.to_path_buf(),
            providers: BTreeMap::new(),
            parts: Parts::new(),
        };
        let packages = dir.join("packages");
        for (name, version) in [
            ("keys-only", "0.1.0"),
            ("every-part", "0.1.0"),
            ("every-part", "0.2.0"),
            ("own-ui", "1.0.0"),
            ("port-a", "0.1.0"),
            ("port-b", "0.1.0"),
            ("old-api", "0.1.0"),
        ] {
            let bytes = build(&packages, name, version, &SEED)?;
            addons
                .install_bytes(&bytes)
                .map_err(|e| format!("{name} {version}: {e}"))?;
        }
        Ok(addons)
    }

    /// Makes the board take real packages: those made for `family`, signed with a key of `keys` (lines of the board's
    /// slot key list, `<64 hex public key> <owner>`).
    pub fn accept(&mut self, family: Option<&str>, keys: &str) {
        if let Some(family) = family {
            family.clone_into(&mut self.store.facts.family);
        }
        self.store.keys.extend(package::parse_keys(keys));
    }

    /// Puts the showcase's add-ons in place of the test ones; [`SimAddons::follow`] then serves their calls.
    ///
    /// # Errors
    ///
    /// If an add-on does not go, build or install.
    pub fn showcase(&mut self) -> Result<(), String> {
        let list = self.store.call("addon.list", &json!({}))?;
        for item in list.as_array().into_iter().flatten() {
            self.store
                .call("addon.remove", &json!({ "name": item["name"] }))?;
        }
        let packages = self.store.root.with_file_name("packages");
        for (name, version) in [
            ("match-recorder", "2.0.1"),
            ("pipeline-slots", "1.2.0"),
            ("tag-logger", "1.0.3"),
        ] {
            self.install_bytes(&build(&packages, name, version, &SEED)?)
                .map_err(|e| format!("{name} {version}: {e}"))?;
        }
        self.parts = Parts::showcase();
        Ok(())
    }

    fn install_bytes(&self, bytes: &[u8]) -> Result<Value, String> {
        let sha = package::hex(&package::sha256(bytes));
        let incoming = self.store.root.join(".incoming");
        fs::create_dir_all(&incoming).map_err(|e| e.to_string())?;
        fs::write(incoming.join(format!("{sha}.addon")), bytes).map_err(|e| e.to_string())?;
        self.store.call("addon.install", &json!({ "sha256": sha }))
    }

    /// Answers board call `name` (an `addon.*` call) as helios-api does, through the store.
    ///
    /// # Errors
    ///
    /// The store's words.
    pub fn call(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        let mut answer = self.store.call(name, args);
        if name == "addon.list"
            && let Ok(Value::Array(items)) = &mut answer
        {
            for item in items.iter_mut() {
                let Some(obj) = item.as_object_mut() else {
                    continue;
                };
                if obj.contains_key("takes_cameras") {
                    continue;
                }
                let takes = obj
                    .get("name")
                    .and_then(Value::as_str)
                    .zip(obj.get("version").and_then(Value::as_str))
                    .is_some_and(|(addon_name, version)| {
                        self.addon_takes_cameras(addon_name, version)
                    });
                obj.insert("takes_cameras".into(), Value::Bool(takes));
            }
        }
        if CHANGES.contains(&name) {
            self.follow();
        }
        answer
    }

    fn addon_takes_cameras(&self, addon_name: &str, version: &str) -> bool {
        let manifest_path = self
            .store
            .root
            .join(addon_name)
            .join("package")
            .join(version)
            .join("addon.toml");
        let Ok(raw) = fs::read_to_string(manifest_path) else {
            return false;
        };
        let Ok(parsed) = toml::from_str::<toml::Value>(&raw) else {
            return false;
        };
        parsed
            .get("account")
            .and_then(|a| a.get("groups"))
            .and_then(toml::Value::as_array)
            .is_some_and(|groups| groups.iter().any(|g| g.as_str() == Some("styx")))
    }

    /// The cameras the enabled add-ons hold, by Styx's id, and the add-on each is held for: what helios-addond claims
    /// of Styx.
    #[must_use]
    pub fn held_cameras(&self) -> BTreeMap<String, String> {
        let held = self.store.held_cameras();
        held.into_iter()
            .map(|(camera, holder)| (camera, holder.name))
            .collect()
    }

    /// Makes add-on `name`'s running units fail, as a program that keeps crashing does: nobody asked, so only the
    /// board's `addons` topic says so.
    pub fn fail(&mut self, name: &str) {
        let prefix = format!("helios-addon@{name}_");
        let active: Vec<String> = self
            .store
            .sys
            .active
            .borrow()
            .iter()
            .filter(|unit| unit.starts_with(&prefix))
            .cloned()
            .collect();
        for unit in active {
            self.store.sys.active.borrow_mut().remove(&unit);
            self.store.sys.failed.borrow_mut().insert(unit);
        }
        self.follow();
    }

    /// Opens a session for each running add-on that declares calls, and ends the others'.
    pub fn follow(&mut self) {
        let list = self
            .store
            .call("addon.list", &json!({}))
            .unwrap_or_else(|_| json!([]));
        let mut want = BTreeMap::new();
        for item in list.as_array().into_iter().flatten() {
            let Some(name) = item["name"].as_str() else {
                continue;
            };
            if item["state"] != "running" {
                continue;
            }
            let Ok(described) = self.store.call("addon.describe", &json!({ "name": name })) else {
                continue;
            };
            let calls: Vec<String> = described["calls"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|call| call["name"].as_str().map(str::to_owned))
                .collect();
            if !calls.is_empty() {
                want.insert(name.to_owned(), calls);
            }
        }
        self.providers
            .retain(|name, provider| want.get(name) == Some(&provider.calls));
        for (name, calls) in want {
            if self.providers.contains_key(&name) {
                continue;
            }
            match Provider::open(&self.socket, &name, calls) {
                Ok(provider) => {
                    self.providers.insert(name, provider);
                }
                Err(error) => eprintln!("sim add-on {name}: {error}"),
            }
        }
    }

    /// Answers each call waiting on a running add-on's session.
    pub fn serve(&mut self) {
        let mut gone = Vec::new();
        for (name, provider) in &mut self.providers {
            loop {
                match provider.requests.poll() {
                    Ok(Some(Request::Run {
                        call,
                        name: action,
                        args,
                        ..
                    })) => {
                        let prefix = format!("addon-{name}.");
                        let local = action.strip_prefix(&prefix).unwrap_or(&action);
                        let answered = if name == "every-part" || name == "pipeline-slots" {
                            self.parts.answer(local, &args)
                        } else {
                            Err(format!("the simulated add-on {name} serves no {action}"))
                        };
                        let (outcome, output, detail) = match answered {
                            Ok(value) => (Outcome::Succeeded, value.to_string(), String::new()),
                            Err(detail) => (Outcome::Failed, String::new(), detail),
                        };
                        let _ = provider.requests.finish_with_code(
                            call,
                            outcome,
                            0,
                            output.as_bytes(),
                            &detail,
                        );
                    }
                    Ok(Some(_)) => {}
                    Ok(None) => break,
                    Err(_) => {
                        gone.push(name.clone());
                        break;
                    }
                }
            }
        }
        for name in gone {
            self.providers.remove(&name);
        }
    }
}

/// A running add-on's own Orion session: its declared calls as actions of `addon-<name>`.
struct Provider {
    _orion: Orion,
    requests: Registration,
    calls: Vec<String>,
}

impl Provider {
    fn open(socket: &Path, name: &str, calls: Vec<String>) -> Result<Self, String> {
        let resource = format!("addon-{name}");
        let orion = Orion::connect(&Address::Local(socket.to_path_buf()), &resource)
            .map_err(|e| e.to_string())?;
        let target: ResourceName = resource
            .parse()
            .map_err(|e| format!("{resource:?} is not a resource name: {e}"))?;
        let mut requests = None;
        for call in &calls {
            let full = format!("{resource}.{call}");
            requests = Some(
                orion
                    .register_action(
                        &ActionDecl {
                            name: &full,
                            target: Target::Resource(target.clone()),
                            description: "simulated add-on",
                        },
                        crate::bridge::policy(),
                    )
                    .map_err(|e| format!("{full}: {e}"))?,
            );
        }
        Ok(Self {
            _orion: orion,
            requests: requests.ok_or("no calls")?,
            calls,
        })
    }
}

/// What `every-part`'s calls answer: per camera, ten slots and the camera's own values.
struct Parts {
    cameras: BTreeMap<String, Camera>,
    led: bool,
    reads: u64,
}

struct Camera {
    slots: Vec<Value>,
    exposure_ms: f64,
    mode: String,
    label: String,
}

/// The graphs each camera can run, as `graphs.list` answers.
fn graphs(camera: &str) -> Vec<&'static str> {
    if camera == "cam0" {
        vec!["apriltag-live", "color-live", "mono-depth-live"]
    } else {
        vec!["apriltag-live", "color-live"]
    }
}

/// The exposure the simulated camera refuses above, in milliseconds.
pub const EXPOSURE_MAX_MS: f64 = 50.0;

impl Parts {
    fn new() -> Self {
        let cameras = CAMERAS
            .iter()
            .map(|camera| {
                let slots = (0..10_u32)
                    .map(|slot| {
                        json!({
                            "slot": slot,
                            "name": format!("slot {slot}"),
                            "graph": if slot == 0 { json!("apriltag-live") } else { Value::Null },
                            "mark": if slot == 0 { "manual" } else { "auto" },
                            "json": false,
                            "gain": 1.0,
                            "state": if slot == 0 {
                                json!({ "tone": "ok", "text": "running" })
                            } else {
                                json!({ "tone": "off", "text": "empty" })
                            },
                        })
                    })
                    .collect();
                (
                    (*camera).to_owned(),
                    Camera {
                        slots,
                        exposure_ms: 10.0,
                        mode: "auto".to_owned(),
                        label: String::new(),
                    },
                )
            })
            .collect();
        Self {
            cameras,
            led: false,
            reads: 0,
        }
    }

    /// The showcase's slots: three named and holding a pipeline, the first of them running.
    fn showcase() -> Self {
        let mut parts = Self::new();
        for camera in parts.cameras.values_mut() {
            for (slot, (name, graph, state)) in [
                ("Field tags", "apriltag-live", "running"),
                ("Fuel", "color-live", "ready"),
                ("Obstacles", "mono-depth-live", "ready"),
            ]
            .into_iter()
            .enumerate()
            {
                let tone = if state == "running" { "ok" } else { "info" };
                camera.slots[slot]["name"] = json!(name);
                camera.slots[slot]["graph"] = json!(graph);
                camera.slots[slot]["state"] = json!({ "tone": tone, "text": state });
            }
        }
        parts
    }

    fn answer(&mut self, call: &str, args: &[u8]) -> Result<Value, String> {
        let args: Value = if args.is_empty() {
            json!({})
        } else {
            serde_json::from_slice(args).map_err(|e| format!("the arguments are not JSON: {e}"))?
        };
        let text = |key: &str| {
            args.get(key)
                .and_then(Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| format!("{call}: `{key}` is required"))
        };
        if call == "cameras.list" {
            return Ok(json!(CAMERAS));
        }
        if call == "led.set" {
            self.led = args["on"].as_bool().ok_or("led.set: `on` is a bool")?;
            return Ok(json!({ "led": self.led }));
        }
        let name = text("camera")?;
        let led = self.led;
        self.reads += 1;
        let reads = self.reads;
        let camera = self
            .cameras
            .get_mut(&name)
            .ok_or_else(|| format!("no camera {name} on this board"))?;
        let slot_of = |camera: &mut Camera| -> Result<usize, String> {
            let slot = args["slot"]
                .as_u64()
                .ok_or(format!("{call}: `slot` is required"))? as usize;
            if slot < camera.slots.len() {
                Ok(slot)
            } else {
                Err(format!("there is no slot {slot}; slots are 0 to 9"))
            }
        };
        match call {
            "graphs.list" => Ok(json!(graphs(&name))),
            "slots.get" => Ok(json!(camera.slots)),
            "exposure.get" => Ok(json!({
                "exposure_ms": camera.exposure_ms, "mode": camera.mode, "label": camera.label, "led": led,
            })),
            "exposure.set" => {
                let value = args["value"]
                    .as_f64()
                    .ok_or("exposure.set: `value` is a number")?;
                if value > EXPOSURE_MAX_MS {
                    return Err(format!(
                        "the camera refuses an exposure above {EXPOSURE_MAX_MS} ms"
                    ));
                }
                camera.exposure_ms = value;
                Ok(json!({ "exposure_ms": value }))
            }
            "mode.set" => {
                let mode = text("mode")?;
                if mode != "auto" && mode != "manual" {
                    return Err(format!("mode {mode}: auto or manual"));
                }
                camera.mode = mode;
                Ok(json!({ "mode": camera.mode }))
            }
            "label.set" => {
                camera.label = text("label")?;
                Ok(json!({ "label": camera.label }))
            }
            "status.get" => {
                let running = camera
                    .slots
                    .iter()
                    .filter(|s| !s["graph"].is_null())
                    .count();
                Ok(json!({
                    "tone": if running > 0 { "ok" } else { "warn" },
                    "text": format!("{running} slots hold a pipeline"),
                    "detail": format!("read {reads}"),
                    "slot": 0,
                    "nt": "connected",
                    "last": format!("pipeline 0 at read {reads}"),
                }))
            }
            "slot.set" => {
                let slot = slot_of(camera)?;
                let graph = &args["graph"];
                if let Some(g) = graph.as_str()
                    && !graphs(&name).contains(&g)
                {
                    return Err(format!("{name} has no graph {g}"));
                }
                camera.slots[slot]["graph"] = graph.clone();
                camera.slots[slot]["state"] = if graph.is_null() {
                    json!({ "tone": "off", "text": "empty" })
                } else {
                    json!({ "tone": "ok", "text": "running" })
                };
                Ok(camera.slots[slot].clone())
            }
            "slot.mark" => {
                let slot = slot_of(camera)?;
                let mark = text("mark")?;
                if !["auto", "manual", "kept_empty"].contains(&mark.as_str()) {
                    return Err(format!("mark {mark}: auto, manual or kept_empty"));
                }
                camera.slots[slot]["mark"] = json!(mark);
                Ok(camera.slots[slot].clone())
            }
            "slot.json" => {
                let slot = slot_of(camera)?;
                camera.slots[slot]["json"] =
                    json!(args["on"].as_bool().ok_or("slot.json: `on` is a bool")?);
                Ok(camera.slots[slot].clone())
            }
            "slot.gain" => {
                let slot = slot_of(camera)?;
                let gain = args["gain"]
                    .as_f64()
                    .ok_or("slot.gain: `gain` is a number")?;
                if !(0.0..=16.0).contains(&gain) {
                    return Err(format!("gain {gain}: 0 to 16"));
                }
                camera.slots[slot]["gain"] = json!(gain);
                Ok(camera.slots[slot].clone())
            }
            "slot.name" => {
                let slot = slot_of(camera)?;
                camera.slots[slot]["name"] = json!(text("name")?);
                Ok(camera.slots[slot].clone())
            }
            "slot.clear" => {
                let slot = slot_of(camera)?;
                camera.slots[slot]["graph"] = Value::Null;
                camera.slots[slot]["mark"] = json!("auto");
                camera.slots[slot]["state"] = json!({ "tone": "off", "text": "empty" });
                Ok(camera.slots[slot].clone())
            }
            "slot.pin" => Err("slot.pin: the simulated add-on pins nothing".into()),
            "reset.all" => {
                *camera = Parts::new()
                    .cameras
                    .remove(&name)
                    .expect("the camera is one of CAMERAS");
                Ok(json!({ "reset": name }))
            }
            other => Err(format!("`{other}` is not a call of every-part")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, SimAddons) {
        let dir = tempfile::tempdir().unwrap();
        let addons =
            SimAddons::start(&dir.path().join("no.sock"), &dir.path().join("addons")).unwrap();
        (dir, addons)
    }

    fn item<'a>(list: &'a Value, name: &str) -> &'a Value {
        list.as_array()
            .unwrap()
            .iter()
            .find(|item| item["name"] == name)
            .unwrap_or_else(|| panic!("{name} is not in {list}"))
    }

    /// Each add-on's icons are listed by hash and served; one without an icon is refused in the board's words.
    #[test]
    fn the_icons_are_listed_by_hash_and_served_by_the_board() {
        let (_dir, mut addons) = store();
        let list = addons.call("addon.list", &json!({})).unwrap();
        let every = item(&list, "every-part");
        assert_eq!(every["icon"]["type"], "svg", "{every}");
        assert_eq!(every["icon_dark"]["type"], "svg", "{every}");
        let own = item(&list, "own-ui");
        assert_eq!(own["icon"]["type"], "png", "{own}");
        assert!(own["icon_dark"].is_null(), "{own}");
        assert!(item(&list, "keys-only")["icon"].is_null());
        let dark = addons
            .call(
                "addon.icon",
                &json!({ "name": "every-part", "variant": "dark" }),
            )
            .unwrap();
        assert_eq!(dark["sha256"], every["icon_dark"]["sha256"]);
        let none = addons
            .call("addon.icon", &json!({ "name": "keys-only" }))
            .unwrap_err();
        assert!(none.contains("has no light icon"), "{none}");
    }

    /// The six test add-ons install, each in the case it stands for.
    #[test]
    fn the_test_addons_stand_for_each_case() {
        let (_dir, mut addons) = store();
        let list = addons.call("addon.list", &json!({})).unwrap();
        assert_eq!(list.as_array().unwrap().len(), 6, "{list}");
        assert_eq!(item(&list, "keys-only")["state"], "running");
        assert_eq!(item(&list, "keys-only")["page"], "none");
        assert_eq!(item(&list, "keys-only")["takes_cameras"], true);
        let every = item(&list, "every-part");
        assert_eq!(every["state"], "running");
        assert_eq!(every["version"], "0.2.0");
        assert_eq!(every["previous"], "0.1.0");
        assert_eq!(every["page"], "described");
        assert_eq!(every["takes_cameras"], true);
        let own = item(&list, "own-ui");
        assert_eq!(own["page"], "web");
        assert_eq!(own["url"], "http://sim-board.local:5801/");
        assert_eq!(own["takes_cameras"], true);
        assert_eq!(item(&list, "port-a")["state"], "running");
        assert_eq!(item(&list, "port-a")["takes_cameras"], false);
        let b = item(&list, "port-b");
        assert_eq!(b["state"], "stopped", "{b}");
        assert!(b["why"].as_str().unwrap().contains("5830"), "{b}");
        let old = item(&list, "old-api");
        assert_eq!(old["state"], "needs_update", "{old}");
        assert!(
            old["why"].as_str().unwrap().contains(&board_api()),
            "names what this board has: {old}"
        );
        let described = addons
            .call("addon.describe", &json!({ "name": "every-part" }))
            .unwrap();
        assert!(
            described["calls"].as_array().unwrap().len() >= 10,
            "{described}"
        );
        assert_eq!(described["page"]["format"], "addon-page");
    }

    /// The showcase's add-ons are all that is installed, each running with its icon.
    #[test]
    fn the_showcase_addons_run_with_icons() {
        let (_dir, mut addons) = store();
        addons.showcase().unwrap();
        let list = addons.call("addon.list", &json!({})).unwrap();
        assert_eq!(list.as_array().unwrap().len(), 3, "{list}");
        for name in ["match-recorder", "pipeline-slots", "tag-logger"] {
            let one = item(&list, name);
            assert_eq!(one["state"], "running", "{one}");
            assert_eq!(one["icon"]["type"], "svg", "{one}");
        }
        let checked = helios_addons::page::check(PIPELINE_SLOTS_PAGE).unwrap();
        for call in &checked.calls {
            if call.name.ends_with(".get") {
                addons
                    .parts
                    .answer(&call.name, br#"{"camera":"cam0"}"#)
                    .unwrap();
            }
        }
    }

    /// The package files the person can choose are what they say: the board installs the new one and the update, and
    /// refuses the others with its own words.
    #[test]
    fn the_package_files_install_or_are_refused() {
        let (dir, mut addons) = store();
        let files = dir.path().join("files");
        for (kind, refusal) in [
            ("tampered", "does not match its hash"),
            ("untrusted", "which this board does not trust"),
            ("not-a-package", "not an add-on package"),
            ("older", "is older than the installed 0.2.0; use rollback"),
        ] {
            let path = package_file(kind, &files).unwrap();
            let words = package::verify(&path, &trusted_keys())
                .err()
                .or_else(|| addons.install_bytes(&fs::read(&path).unwrap()).err())
                .unwrap_or_else(|| panic!("{kind} was taken"));
            assert!(words.contains(refusal), "{kind}: {words}");
        }
        for kind in ["new", "update"] {
            let path = package_file(kind, &files).unwrap();
            package::verify(&path, &trusted_keys()).unwrap();
            addons.install_bytes(&fs::read(&path).unwrap()).unwrap();
        }
        let list = addons.call("addon.list", &json!({})).unwrap();
        assert_eq!(item(&list, "tag-logger")["state"], "running");
        assert_eq!(item(&list, "every-part")["version"], "0.3.0");
    }

    /// The calls of `every-part` answer as its page expects, and a refused value says why.
    #[test]
    fn every_part_answers_its_calls() {
        let mut parts = Parts::new();
        let slots = parts.answer("slots.get", br#"{"camera":"cam0"}"#).unwrap();
        assert_eq!(slots.as_array().unwrap().len(), 10);
        parts
            .answer(
                "slot.set",
                br#"{"camera":"cam0","slot":3,"graph":"color-live"}"#,
            )
            .unwrap();
        let slots = parts.answer("slots.get", br#"{"camera":"cam0"}"#).unwrap();
        assert_eq!(slots[3]["graph"], "color-live");
        let refused = parts
            .answer("exposure.set", br#"{"camera":"cam0","value":80}"#)
            .unwrap_err();
        assert!(refused.contains("refuses an exposure above"), "{refused}");
        assert_eq!(
            parts
                .answer("graphs.list", br#"{"camera":"cam1"}"#)
                .unwrap(),
            json!(["apriltag-live", "color-live"])
        );
    }

    /// The page of `every-part` is a page HeliOS's reader takes, and every call it names it declares, except the one
    /// it names on purpose to show the notice.
    #[test]
    fn the_every_part_page_is_read_by_helios() {
        let checked = helios_addons::page::check(EVERY_PART_PAGE).unwrap();
        let declared: BTreeSet<&str> = checked.calls.iter().map(|c| c.name.as_str()).collect();
        let mut named = BTreeSet::new();
        fn walk<'a>(value: &'a Value, named: &mut BTreeSet<&'a str>) {
            match value {
                Value::Object(object) => {
                    for (key, v) in object {
                        if ["call", "read", "rows", "options"].contains(&key.as_str())
                            && let Some(name) = v.as_str()
                        {
                            named.insert(name);
                        }
                        walk(v, named);
                    }
                }
                Value::Array(items) => items.iter().for_each(|v| walk(v, named)),
                _ => {}
            }
        }
        walk(&checked.json["section"], &mut named);
        let undeclared: Vec<&&str> = named.iter().filter(|n| !declared.contains(**n)).collect();
        assert_eq!(undeclared, [&"not.declared"]);
    }
}
