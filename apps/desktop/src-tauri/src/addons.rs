//! A board's add-ons (HeliOS `docs/addons.md`, section 9): the `board.addon.*` calls of the Add-ons view and of each
//! add-on's entry. Atlas names no add-on and carries none of their UI: what it knows of one comes from the board's
//! `addon.list`, `addon.describe`, `addon.settings.get`, `addon.claims.get` and `addon.keys`.
//!
//! - **The manager's calls** (`board.addon.list`, `enable`, `remove`, ...) are the board's `addon.*` calls, sent as
//!   every board call is ([`crate::helios::call`], held to `helios/api/board.toml`).
//! - **Install** (`board.addon.install`): the file the person chooses is checked before anything is sent, by HeliOS's
//!   own reader (`helios_addons::package::verify`) against the keys the board trusts (`addon.keys`), so a bad file is
//!   refused with the words the board would give (section 14). Then it goes in chunks (`addon.upload`, at most 40,000 bytes
//!   each), and `addon.install` checks it again on the board. Its progress is the topic `addon_install:<board id>`.
//! - **Icons** (`board.addon.icon`): the board's `addon.icon`, kept here by its SHA-256, so an icon is fetched once per
//!   hash (`addon.list` gives each add-on's `icon`/`icon_dark` hash; an update or a rollback names another). The bytes
//!   are checked against their hash and by HeliOS's own icon rules (`helios_addons::icon::check`) before the UI draws
//!   them, as an image, never inline.
//! - **An add-on's own calls** (`board.addon.call`): only a call the installed add-on's page declares
//!   (`addon.describe`), with only its declared arguments, each of its type, every required one there: the same
//!   strictness as the board's own calls ([`crate::contract::check_described`]). It is sent as the action of that name
//!   on the add-on's resource `addon-<name>`, which exists while the add-on runs.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use helios_addons::package;
use helios_addons::page::Call as Described;
use orion::actions::Target as OrionTarget;
use orion::types::ResourceName;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::board::{connected, target};
use crate::call::{CallError, CallResult, args};
use crate::core::Core;

/// The largest chunk `addon.upload` takes, decoded (board.toml `addon.upload`).
const CHUNK: usize = 40_000;

/// The calls of the board's add-on manager Atlas passes on as they are: `board.<call>` is the board's `<call>`.
const MANAGER: [&str; 15] = [
    "addon.list",
    "addon.keys",
    "addon.enable",
    "addon.disable",
    "addon.remove",
    "addon.rollback",
    "addon.verify",
    "addon.logs",
    "addon.describe",
    "addon.settings.get",
    "addon.settings.set",
    "addon.claims.get",
    "addon.claims.set",
    "addon.cameras.set",
    "addon.nt4.set",
];

/// Each installed add-on's declared calls, by board and add-on, with the page digest they came with: read again
/// when `addon.list` names another digest.
type Declared = HashMap<(String, String), (Option<String>, Vec<Described>)>;

fn declared() -> &'static Mutex<Declared> {
    static DECLARED: OnceLock<Mutex<Declared>> = OnceLock::new();
    DECLARED.get_or_init(Mutex::default)
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[derive(Deserialize)]
struct OnBoard {
    id: String,
}

/// The `board.addon.*` calls.
pub async fn call(core: &Core, name: &str, arguments: Value) -> CallResult {
    let board_call = name.strip_prefix("board.").unwrap_or(name);
    if MANAGER.contains(&board_call) {
        let OnBoard { id } = args(name, arguments.clone())?;
        let handle = connected(core, &target(core, &id)?)?;
        core.log().breadcrumb(&format!("{board_call} on {id}"));
        let answer = crate::helios::call(&handle, &id, board_call, &arguments)
            .await
            .map_err(CallError)?;
        match board_call {
            "addon.list" => {
                forget_changed(&id, &answer);
                follow(core, &id);
            }
            "addon.describe" => remember(&id, &answer),
            _ => {}
        }
        return Ok(answer);
    }
    match name {
        "board.addon.install" => {
            #[derive(Deserialize)]
            struct Install {
                id: String,
                /// A file already chosen; none: the file dialog opens.
                #[serde(default)]
                path: Option<PathBuf>,
            }
            let Install { id, path } = args(name, arguments)?;
            let path = match path {
                Some(path) => path,
                None => {
                    let Some(picker) = core.boards().picker() else {
                        return Err(CallError("no file picker in this build".into()));
                    };
                    let chosen = tokio::task::spawn_blocking(move || {
                        picker.pick("Install an add-on", &["addon"])
                    })
                    .await
                    .map_err(|e| CallError(format!("file dialog task failed: {e}")))?;
                    let Some(path) = chosen else {
                        return Ok(json!({ "chosen": false }));
                    };
                    path
                }
            };
            core.log()
                .breadcrumb(&format!("add-on install on {id}: {}", path.display()));
            install(core, &id, path).await.map_err(CallError)
        }
        "board.addon.call" => {
            #[derive(Deserialize)]
            struct AddonCall {
                id: String,
                addon: String,
                call: String,
                #[serde(default)]
                args: Value,
            }
            let AddonCall {
                id,
                addon,
                call,
                args: call_args,
            } = args(name, arguments)?;
            let handle = connected(core, &target(core, &id)?)?;
            let calls = calls_of(&handle, &id, &addon).await.map_err(CallError)?;
            crate::contract::check_described(&addon, &calls, &call, &call_args)
                .map_err(CallError)?;
            let resource = format!("addon-{addon}");
            let resource_name: ResourceName = resource
                .parse()
                .map_err(|e| CallError(format!("{resource:?} is not a resource name: {e}")))?;
            let bytes = match &call_args {
                Value::Null => Vec::new(),
                Value::Object(object) if object.is_empty() => Vec::new(),
                other => serde_json::to_vec(other).map_err(|e| CallError(e.to_string()))?,
            };
            let output = crate::board::run_action(
                &handle,
                &call,
                OrionTarget::Resource(resource_name),
                bytes,
            )
            .await
            .map_err(|why| {
                CallError(if why == "not found" {
                    format!("{addon} is not running: its calls are answered only while it runs")
                } else {
                    why
                })
            })?;
            if output.iter().all(u8::is_ascii_whitespace) {
                return Ok(Value::Null);
            }
            serde_json::from_slice(&output)
                .map_err(|e| CallError(format!("{call}: {addon}'s answer is not JSON: {e}")))
        }
        "board.addon.icon" => {
            #[derive(Deserialize)]
            struct Icon {
                id: String,
                addon: String,
                #[serde(default = "light")]
                variant: String,
                /// The hash `addon.list` gave: an icon kept under it is answered without asking the board.
                #[serde(default)]
                sha256: Option<String>,
            }
            fn light() -> String {
                "light".into()
            }
            let Icon {
                id,
                addon,
                variant,
                sha256,
            } = args(name, arguments)?;
            if let Some(kept) = sha256
                .as_deref()
                .and_then(|hash| lock(icons()).get(hash).cloned())
            {
                return Ok(kept);
            }
            let handle = connected(core, &target(core, &id)?)?;
            let answer = crate::helios::call(
                &handle,
                &id,
                "addon.icon",
                &json!({ "name": addon, "variant": variant }),
            )
            .await
            .map_err(CallError)?;
            let icon = checked_icon(&addon, &answer).map_err(CallError)?;
            lock(icons()).insert(
                icon["sha256"].as_str().unwrap_or_default().to_owned(),
                icon.clone(),
            );
            Ok(icon)
        }
        _ => Err(CallError(format!("{name} is not a call of Atlas"))),
    }
}

/// The icons read so far, by SHA-256: an icon's bytes are its hash's, whichever board or add-on gave them.
fn icons() -> &'static Mutex<HashMap<String, Value>> {
    static ICONS: OnceLock<Mutex<HashMap<String, Value>>> = OnceLock::new();
    ICONS.get_or_init(Mutex::default)
}

/// The board's `addon.icon` answer, taken only when its bytes have the hash it names and pass HeliOS's icon rules
/// (the board checked them at install; the UI draws only what is checked here too).
fn checked_icon(addon: &str, answer: &Value) -> Result<Value, String> {
    use base64::Engine as _;
    let text = |key: &str| {
        answer[key]
            .as_str()
            .ok_or_else(|| format!("{addon}'s icon: the board's answer has no {key}"))
    };
    let (kind, hash, data) = (text("type")?, text("sha256")?, text("data_base64")?);
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|e| format!("{addon}'s icon is not base64: {e}"))?;
    let got = package::hex(&package::sha256(&bytes));
    if got != hash {
        return Err(format!(
            "{addon}'s icon does not have the hash the board names ({hash}; its bytes are {got})"
        ));
    }
    let checked = helios_addons::icon::check(&format!("icon.{kind}"), &bytes)?;
    Ok(json!({ "type": checked, "sha256": hash, "data_base64": data }))
}

/// How often the board's `addons` topic is looked at: a read of the newest sample Orion already holds here, no
/// board traffic, so a change shows as soon as the board says it.
const LOOK: std::time::Duration = std::time::Duration::from_millis(250);

/// The boards whose `addons` topic is followed.
fn following() -> &'static Mutex<std::collections::HashSet<String>> {
    static FOLLOWING: OnceLock<Mutex<std::collections::HashSet<String>>> = OnceLock::new();
    FOLLOWING.get_or_init(Mutex::default)
}

/// Follows board `id`'s `<resource>.addons` topic (HeliOS a9dea729, board.toml `[[topic]] addons`) from the first
/// list read on until the board is no longer connected: each new list, also one nobody here asked for (an add-on
/// that stopped or failed by itself), is published as `addons:<id>`. A board that does not publish the topic
/// leaves it unsaid, and the view shows the lists it reads after its own changes.
fn follow(core: &Core, id: &str) {
    if !lock(following()).insert(id.to_owned()) {
        return;
    }
    let core = core.clone();
    let id = id.to_owned();
    tokio::spawn(async move {
        let topic = format!("{}.addons", crate::helios::resource_name(&id));
        let mut last: Option<Vec<u8>> = None;
        loop {
            let Ok(handle) = target(&core, &id).and_then(|at| connected(&core, &at)) else {
                break;
            };
            if let Some(bytes) = crate::board::helios_sample(&handle, topic.clone()).await
                && last.as_ref() != Some(&bytes)
            {
                if let Ok(list) = serde_json::from_slice::<Value>(&bytes)
                    && list.is_array()
                {
                    forget_changed(&id, &list);
                    core.publish(&format!("addons:{id}"), list);
                }
                last = Some(bytes);
            }
            tokio::time::sleep(LOOK).await;
        }
        lock(following()).remove(&id);
    });
}

/// Keeps the declared calls an `addon.describe` answer gives.
fn remember(id: &str, described: &Value) {
    let Some(name) = described["name"].as_str() else {
        return;
    };
    let calls: Vec<Described> =
        serde_json::from_value(described["calls"].clone()).unwrap_or_default();
    let digest = described["page_sha256"].as_str().map(str::to_owned);
    lock(declared()).insert((id.to_owned(), name.to_owned()), (digest, calls));
}

/// Forgets the declared calls of add-ons whose page changed or that are gone, from an `addon.list` answer.
fn forget_changed(id: &str, list: &Value) {
    let now: HashMap<&str, Option<&str>> = list
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| Some((item["name"].as_str()?, item["page_sha256"].as_str())))
        .collect();
    lock(declared()).retain(|(board, addon), (digest, _)| {
        board != id
            || now
                .get(addon.as_str())
                .is_some_and(|d| *d == digest.as_deref())
    });
}

/// The calls add-on `addon` of board `id` declares, read with `addon.describe` when not kept.
async fn calls_of(
    handle: &atlas_session::Handle,
    id: &str,
    addon: &str,
) -> Result<Vec<Described>, String> {
    if let Some((_, calls)) = lock(declared()).get(&(id.to_owned(), addon.to_owned())) {
        return Ok(calls.clone());
    }
    let described =
        crate::helios::call(handle, id, "addon.describe", &json!({ "name": addon })).await?;
    remember(id, &described);
    Ok(lock(declared())
        .get(&(id.to_owned(), addon.to_owned()))
        .map(|(_, calls)| calls.clone())
        .unwrap_or_default())
}

/// Checks the package at `path` against the keys board `id` trusts, sends it and installs it. Its progress goes out
/// as the topic `addon_install:<id>`.
async fn install(core: &Core, id: &str, path: PathBuf) -> Result<Value, String> {
    let topic = format!("addon_install:{id}");
    core.publish(
        &topic,
        json!({ "phase": "checking", "sent": 0, "total": 0 }),
    );
    let handle = connected(core, &target(core, id).map_err(|e| e.0)?).map_err(|e| e.0)?;
    let keys = crate::helios::call(&handle, id, "addon.keys", &json!({})).await?;
    let trusted = package::parse_keys(
        &keys["keys"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|key| {
                Some(format!(
                    "{} {}",
                    key["public_key"].as_str()?,
                    key["owner"].as_str().unwrap_or("")
                ))
            })
            .collect::<Vec<_>>()
            .join("\n"),
    );
    // HeliOS's own check (docs/addons.md section 14), so a refusal here says what the board would.
    let checked = {
        let path = path.clone();
        tokio::task::spawn_blocking(
            move || -> Result<(helios_addons::manifest::Addon, Vec<u8>), String> {
                let verified = package::verify(&path, &trusted)?;
                let manifest: helios_addons::manifest::Manifest =
                    toml::from_str(&verified.manifest_text)
                        .map_err(|e| format!("addon.toml: {}", e.message()))?;
                package::check_signed_identity(
                    &verified,
                    &manifest.addon.name,
                    &manifest.addon.version,
                )?;
                let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                Ok((manifest.addon, bytes))
            },
        )
        .await
        .map_err(|e| format!("the package check did not finish: {e}"))
        .and_then(|checked| checked)
    };
    let (addon, bytes) = match checked {
        Ok(checked) => checked,
        Err(words) => {
            core.publish(&topic, json!({ "phase": "refused", "sent": 0, "total": 0 }));
            return Err(words);
        }
    };
    let progress = |phase: &str, sent: u64, total: u64| {
        core.publish(
            &topic,
            json!({ "phase": phase, "sent": sent, "total": total, "title": addon.title, "version": addon.version }),
        );
    };
    let sha256 = package::hex(&package::sha256(&bytes));
    let total = bytes.len() as u64;
    let mut offset = 0_u64;
    loop {
        progress("sending", offset, total);
        let start = usize::try_from(offset)
            .unwrap_or(usize::MAX)
            .min(bytes.len());
        let end = (start + CHUNK).min(bytes.len());
        let answer = crate::helios::call(
            &handle,
            id,
            "addon.upload",
            &json!({
                "sha256": sha256,
                "offset": offset,
                "total": total,
                "data_base64": helios_addons::b64::encode(&bytes[start..end]),
            }),
        )
        .await?;
        if answer["done"] == true {
            break;
        }
        let next = answer["next"]
            .as_u64()
            .ok_or_else(|| format!("addon.upload answered {answer}, with no `next`"))?;
        if next <= offset && end > start {
            return Err(format!(
                "addon.upload did not move on from byte {offset} of {total}"
            ));
        }
        offset = next;
    }
    progress("installing", total, total);
    let installed =
        crate::helios::call(&handle, id, "addon.install", &json!({ "sha256": sha256 })).await;
    progress(
        if installed.is_ok() { "done" } else { "refused" },
        total,
        total,
    );
    let installed = installed?;
    lock(declared()).remove(&(id.to_owned(), addon.name.clone()));
    Ok(json!({
        "chosen": true, "name": addon.name, "title": addon.title, "version": addon.version, "installed": installed,
    }))
}
