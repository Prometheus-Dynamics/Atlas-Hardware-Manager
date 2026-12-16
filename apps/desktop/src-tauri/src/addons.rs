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
use std::time::{Duration, Instant};

use helios_addons::package;
use helios_addons::page::Call as Described;
use orion::actions::Target as OrionTarget;
use orion::types::ResourceName;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::board::{connected, target};
use crate::call::{CallError, CallResult, args};
use crate::core::Core;

/// The largest chunk `addon.upload` takes, decoded (board.toml `addon.upload`).
const CHUNK: usize = 40_000;
/// Streaming chunk size for fast HTTP binary upload (`PUT /api/addons/upload/<sha256>`).
const HTTP_UPLOAD_CHUNK: usize = 64 * 1024;
/// Default board HTTP API port serving `/api/addons/upload/<sha256>`.
const BOARD_HTTP_PORT: u16 = 5800;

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
        "board.addon.releases" => fetch_addon_releases(core, arguments).await,
        "board.addon.install_url" => {
            #[derive(Deserialize)]
            struct InstallUrl {
                id: String,
                url: String,
                #[serde(default)]
                name: Option<String>,
            }
            let InstallUrl {
                id,
                url,
                name: asset_name,
            } = args(name, arguments)?;
            core.log()
                .breadcrumb(&format!("add-on install from url on {id}: {url}"));
            install_from_url(core, &id, &url, asset_name.as_deref())
                .await
                .map_err(CallError)
        }
        "board.addon.install" => {
            #[derive(Deserialize)]
            struct Install {
                id: String,
                /// A file already chosen; none: the file dialog opens (unless `drop` is true).
                #[serde(default)]
                path: Option<PathBuf>,
                /// True when the user dragged and dropped a local `.addon` file onto Atlas.
                #[serde(default)]
                drop: bool,
            }
            let Install {
                id,
                path,
                drop: from_drop,
            } = args(name, arguments)?;
            let path = if from_drop {
                core.take_drop()?
            } else {
                match path {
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
            let action = format!("{resource}.{call}");
            let output = crate::board::run_action(
                &handle,
                &action,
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
    let at = target(core, id).map_err(|e| e.0)?;
    let handle = connected(core, &at).map_err(|e| e.0)?;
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
    let mut uploaded_fast = false;
    if *core.mode() != crate::core::Mode::Sim
        && let Some(host) = extract_board_host(&at.address)
    {
        match try_http_addon_upload(&host, BOARD_HTTP_PORT, &sha256, &bytes, |sent| {
            progress("sending", sent, total);
        })
        .await
        {
            Ok(()) => {
                uploaded_fast = true;
                core.log().breadcrumb(&format!(
                    "add-on fast HTTP upload complete on {id} ({host}:{BOARD_HTTP_PORT}, {total} B)"
                ));
            }
            Err(why) => {
                core.log().breadcrumb(&format!(
                    "add-on fast HTTP upload unavailable on {id} ({host}:{BOARD_HTTP_PORT}: {why}); falling back to addon.upload"
                ));
            }
        }
    }
    if !uploaded_fast {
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

const DEFAULT_ADDON_RELEASE_REPO: &str = "Prometheus-Dynamics/HeliOS";

#[derive(Deserialize)]
struct AddonReleasesArgs {
    #[serde(default)]
    repo: Option<String>,
    #[serde(default)]
    channel: Option<String>,
}

#[derive(Deserialize)]
struct GhAddonRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    assets: Vec<GhAddonAsset>,
}

#[derive(Deserialize)]
struct GhAddonAsset {
    name: String,
    size: u64,
    browser_download_url: String,
}

fn parse_addon_asset_meta(asset_name: &str, tag: &str) -> (String, String) {
    let stem = asset_name
        .strip_suffix(".addon")
        .unwrap_or(asset_name)
        .trim();
    // Common release filename forms: `photonvision-1.2.3.addon`, `every-part_0.4.0.addon`, `tag-logger-v0.4.0.addon`
    let mut split_at: Option<usize> = None;
    for (idx, ch) in stem.char_indices() {
        if (ch == '-' || ch == '_') && idx > 0 {
            let rest = &stem[idx + 1..];
            let rest_no_v = rest.strip_prefix('v').unwrap_or(rest);
            if rest_no_v.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                split_at = Some(idx);
                break;
            }
        }
    }
    if let Some(idx) = split_at {
        let pkg = stem[..idx].to_owned();
        let ver = stem[idx + 1..].trim_start_matches('v').to_owned();
        (pkg, ver)
    } else {
        (stem.to_owned(), tag.trim_start_matches('v').to_owned())
    }
}

async fn fetch_addon_releases(core: &Core, arguments: Value) -> CallResult {
    let parsed: AddonReleasesArgs = if arguments.is_null() {
        AddonReleasesArgs {
            repo: None,
            channel: None,
        }
    } else {
        args("board.addon.releases", arguments)?
    };
    let channel = parsed
        .channel
        .filter(|c| !c.trim().is_empty())
        .unwrap_or_else(|| core.settings().channel);
    let repo = parsed
        .repo
        .filter(|r| !r.trim().is_empty())
        .or_else(|| std::env::var("ATLAS_ADDON_RELEASE_REPO").ok())
        .or_else(|| std::env::var("ATLAS_RELEASE_REPO").ok())
        .unwrap_or_else(|| DEFAULT_ADDON_RELEASE_REPO.to_owned());

    if *core.mode() == crate::core::Mode::Sim {
        return Ok(json!({
            "repo": repo,
            "channel": channel,
            "releases": [
                {
                    "tag": "v0.4.0",
                    "name": "Add-ons Release 0.4.0",
                    "prerelease": channel != "stable",
                    "published_at": "2026-12-10T18:00:00Z",
                    "notes": "Updated signed add-on packages with camera claim support and performance improvements.",
                    "html_url": format!("https://github.com/{repo}/releases/tag/v0.4.0"),
                    "assets": [
                        {
                            "name": "every-part-0.4.0.addon",
                            "addon": "every-part",
                            "version": "0.4.0",
                            "size": 1_842_112u64,
                            "url": "sim://addon-release/every-part-0.4.0.addon",
                        },
                        {
                            "name": "tag-logger-0.4.0.addon",
                            "addon": "tag-logger",
                            "version": "0.4.0",
                            "size": 612_480u64,
                            "url": "sim://addon-release/tag-logger-0.4.0.addon",
                        }
                    ]
                }
            ]
        }));
    }

    let url = format!("https://api.github.com/repos/{repo}/releases?per_page=15");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .user_agent(format!("atlas-app/{}", crate::VERSION))
        .build()
        .map_err(|e| CallError(format!("HTTP client error: {e}")))?;
    let resp = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| CallError(format!("Could not reach GitHub Releases ({repo}): {e}")))?;
    if !resp.status().is_success() {
        return Err(CallError(format!(
            "GitHub Releases returned HTTP {} for {repo}",
            resp.status()
        )));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| CallError(format!("Failed to read GitHub Releases response: {e}")))?;
    let raw: Vec<GhAddonRelease> = serde_json::from_slice(&bytes)
        .map_err(|e| CallError(format!("Invalid GitHub Releases response: {e}")))?;

    let mut releases = Vec::new();
    for rel in raw {
        if channel == "stable" && rel.prerelease {
            continue;
        }
        let assets: Vec<Value> = rel
            .assets
            .into_iter()
            .filter(|a| a.name.to_ascii_lowercase().ends_with(".addon"))
            .map(|a| {
                let (addon_name, ver) = parse_addon_asset_meta(&a.name, &rel.tag_name);
                json!({
                    "name": a.name,
                    "addon": addon_name,
                    "version": ver,
                    "size": a.size,
                    "url": a.browser_download_url,
                })
            })
            .collect();
        if assets.is_empty() {
            continue;
        }
        releases.push(json!({
            "tag": rel.tag_name,
            "name": rel.name.unwrap_or_else(|| rel.tag_name.clone()),
            "prerelease": rel.prerelease,
            "published_at": rel.published_at,
            "notes": rel.body.unwrap_or_default(),
            "html_url": rel.html_url,
            "assets": assets,
        }));
    }
    Ok(json!({
        "repo": repo,
        "channel": channel,
        "releases": releases,
    }))
}

async fn install_from_url(
    core: &Core,
    id: &str,
    url: &str,
    asset_name: Option<&str>,
) -> Result<Value, String> {
    let topic = format!("addon_install:{id}");
    if url.starts_with("sim://") {
        core.publish(&topic, json!({ "phase": "refused", "sent": 0, "total": 0 }));
        return Err(
            "Simulated release URL cannot be downloaded without a local .addon package.".into(),
        );
    }
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err(format!("Unsupported add-on download URL: {url}"));
    }
    let label = asset_name.unwrap_or("package.addon");
    core.publish(
        &topic,
        json!({ "phase": "downloading", "sent": 0, "total": 0, "title": label }),
    );
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .user_agent(format!("atlas-app/{}", crate::VERSION))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;
    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Download failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Download failed: HTTP {}", resp.status()));
    }
    let total = resp.content_length().unwrap_or(0);
    let mut bytes = Vec::with_capacity(usize::try_from(total).unwrap_or(0).min(64 * 1024 * 1024));
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Download interrupted: {e}"))?
    {
        bytes.extend_from_slice(&chunk);
        core.publish(
            &topic,
            json!({ "phase": "downloading", "sent": bytes.len() as u64, "total": total.max(bytes.len() as u64), "title": label }),
        );
    }
    let tmp_name = format!(
        "atlas-addon-{}-{}.addon",
        std::process::id(),
        crate::core::now_ms()
    );
    let tmp_path = std::env::temp_dir().join(tmp_name);
    std::fs::write(&tmp_path, &bytes).map_err(|e| format!("Temp file write failed: {e}"))?;
    let res = install(core, id, tmp_path.clone()).await;
    let _ = std::fs::remove_file(&tmp_path);
    res
}

/// Extracts the bare IP or hostname from a connected board target address (e.g. `172.31.209.217:4840`,
/// `http://172.31.12.81:5800`, `[fd00::1]:4840`, or `raze-1.local`).
fn extract_board_host(address: &str) -> Option<String> {
    let trimmed = address.trim();
    if trimmed.is_empty() {
        return None;
    }
    let no_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .or_else(|| trimmed.strip_prefix("orion://"))
        .or_else(|| trimmed.strip_prefix("tcp://"))
        .unwrap_or(trimmed);
    let authority = no_scheme.split('/').next().unwrap_or(no_scheme).trim();
    if authority.is_empty() {
        return None;
    }
    if let Some(rest) = authority.strip_prefix('[') {
        let end = rest.find(']')?;
        let host = &rest[..end];
        return (!host.is_empty()).then(|| host.to_owned());
    }
    let host = match authority.rsplit_once(':') {
        Some((h, port)) if !h.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => h,
        _ => authority,
    };
    if host.is_empty() || host.contains(char::is_whitespace) || host.starts_with('/') {
        return None;
    }
    Some(host.to_owned())
}

/// Streams a verified `.addon` package directly to HeliOS's `PUT /api/addons/upload/<sha256>` endpoint
/// over HTTP/1.1 without base64 bloat, emitting progress updates roughly every 200 ms.
async fn try_http_addon_upload<F>(
    host: &str,
    port: u16,
    sha256: &str,
    bytes: &[u8],
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(u64),
{
    let total = bytes.len() as u64;
    let connect_addr = if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    let mut stream =
        tokio::time::timeout(Duration::from_secs(2), TcpStream::connect(&connect_addr))
            .await
            .map_err(|_| format!("connect timed out to {connect_addr}"))?
            .map_err(|e| format!("connect failed: {e}"))?;
    let _ = stream.set_nodelay(true);

    let host_header = if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    let header = format!(
        "PUT /api/addons/upload/{sha256} HTTP/1.1\r\n\
         Host: {host_header}\r\n\
         Content-Type: application/octet-stream\r\n\
         Content-Length: {total}\r\n\
         Connection: close\r\n\r\n"
    );
    tokio::time::timeout(Duration::from_secs(5), stream.write_all(header.as_bytes()))
        .await
        .map_err(|_| "write header timed out".to_owned())?
        .map_err(|e| format!("write header failed: {e}"))?;

    let mut sent = 0_u64;
    let mut last_emit = Instant::now();
    on_progress(0);
    for chunk in bytes.chunks(HTTP_UPLOAD_CHUNK) {
        tokio::time::timeout(Duration::from_secs(15), stream.write_all(chunk))
            .await
            .map_err(|_| "upload stream timed out".to_owned())?
            .map_err(|e| format!("upload stream write failed: {e}"))?;
        sent += chunk.len() as u64;
        if sent == total || last_emit.elapsed() >= Duration::from_millis(200) {
            on_progress(sent);
            last_emit = Instant::now();
        }
    }
    let _ = stream.flush().await;

    let mut resp = Vec::with_capacity(512);
    let mut buf = [0_u8; 1024];
    let read_res = tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            match stream.read(&mut buf).await {
                Ok(0) => break,
                Ok(n) => {
                    resp.extend_from_slice(&buf[..n]);
                    if resp.len() >= 16 * 1024 {
                        break;
                    }
                }
                Err(e) => return Err(format!("read response failed: {e}")),
            }
        }
        Ok::<(), String>(())
    })
    .await
    .map_err(|_| "upload response timed out".to_owned())?;
    read_res?;

    let text = String::from_utf8_lossy(&resp);
    let status_line = text.lines().next().unwrap_or("");
    let code = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    if (200..300).contains(&code) {
        Ok(())
    } else {
        Err(format!("HTTP {code} ({status_line})"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[test]
    fn extract_board_host_handles_addresses() {
        assert_eq!(
            extract_board_host("172.31.209.217:4840").as_deref(),
            Some("172.31.209.217")
        );
        assert_eq!(
            extract_board_host("http://172.31.12.81:5800/api").as_deref(),
            Some("172.31.12.81")
        );
        assert_eq!(
            extract_board_host("[fd00::1]:4840").as_deref(),
            Some("fd00::1")
        );
        assert_eq!(
            extract_board_host("raze-1.local").as_deref(),
            Some("raze-1.local")
        );
        assert_eq!(extract_board_host(""), None);
    }

    #[tokio::test]
    async fn try_http_addon_upload_streams_bytes_and_reports_progress() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let payload = vec![0x5Au8; 192 * 1024];
        let sha = "a".repeat(64);
        let expected_len = payload.len();
        let expected_sha = sha.clone();

        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.expect("accept");
            let mut all = Vec::new();
            let mut tmp = [0u8; 8192];
            loop {
                let n = sock.read(&mut tmp).await.expect("read");
                if n == 0 {
                    break;
                }
                all.extend_from_slice(&tmp[..n]);
                if let Some(pos) = all.windows(4).position(|w| w == b"\r\n\r\n") {
                    let body_len = all.len() - (pos + 4);
                    if body_len >= expected_len {
                        let head = String::from_utf8_lossy(&all[..pos]);
                        assert!(head.starts_with(&format!(
                            "PUT /api/addons/upload/{expected_sha} HTTP/1.1"
                        )));
                        assert_eq!(body_len, expected_len);
                        break;
                    }
                }
            }
            sock.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\n\r\n{\"ok\":true}")
                .await
                .expect("write");
        });

        let mut progress = Vec::new();
        try_http_addon_upload("127.0.0.1", port, &sha, &payload, |sent| {
            progress.push(sent)
        })
        .await
        .expect("upload ok");
        server.await.expect("server ok");
        assert_eq!(progress.first().copied(), Some(0));
        assert_eq!(progress.last().copied(), Some(payload.len() as u64));
    }
}
