//! Gaia-bundled virtual camera device manager (`helios-sim`).
//!
//! Manages signed Gaia `.simbundle` archives (`sim-bundle.toml`, `payload.tar.zst`,
//! `SHA256SUMS`, `sim.sig` using `LMNSSIG1` Ed25519 under domain `"helios-sim\0"`),
//! spawns and stops `helios-sim` processes, scans external runtime discovery descriptors
//! under `${XDG_RUNTIME_DIR:-/tmp}/helios-sim/*.json`, and forwards live configuration,
//! pose, and GPU frame pushes to each virtual camera's HTTP control endpoint.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

use base64::Engine as _;
use ed25519_dalek::{Signature, VerifyingKey};
use orion::Address;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::call::{CallError, CallResult, args};
use crate::core::Core;

/// Gaia signed-archive domain for `helios-sim` bundles (includes trailing NUL).
pub const SIM_BUNDLE_DOMAIN: &[u8] = b"helios-sim\0";
/// Size of a `LMNSSIG1` Ed25519 signature record in bytes.
pub const SIG_LEN: usize = 108;
/// Default trusted bench Ed25519 public key (hex) for Gaia `.simbundle` archives.
/// Its SHA-256 `key_id` (stored in bytes `12..44` of `LMNSSIG1`) is
/// `9af003d92992f9c2211a1f5b8d33a08f610c5bae45c61f9f9f6c3a10442fdd64`.
pub const TRUSTED_BENCH_PUBKEY_HEX: &str =
    "2dc0119c392164f6d52552e31673abfa321f46e739c16c097499168c534ed485";

const SMALL_MEMBER_MAX: u64 = 4 * 1024 * 1024;
const PAYLOAD_MEMBER_MAX: u64 = 512 * 1024 * 1024;

/// A trusted Ed25519 verifying key for `.simbundle` verification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrustedKey {
    pub id: [u8; 32],
    pub public: [u8; 32],
    pub label: String,
}

impl TrustedKey {
    pub fn from_hex(hex_str: &str, label: impl Into<String>) -> Option<Self> {
        let public = unhex32(hex_str.trim())?;
        Some(Self {
            id: sha256_bytes(&public),
            public,
            label: label.into(),
        })
    }
}

/// Discovery JSON written by every running `helios-sim` instance under
/// `${XDG_RUNTIME_DIR:-/tmp}/helios-sim/<name>.json`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SimDiscoveryEntry {
    pub name: String,
    #[serde(default)]
    pub serial: String,
    pub pid: u32,
    pub orion_addr: String,
    #[serde(default)]
    pub http_url: String,
    pub sim_url: String,
    #[serde(default)]
    pub config: Value,
}

#[derive(Debug)]
struct OwnedProcess {
    name: String,
    pid: u32,
    sim_url: String,
    orion_addr: String,
    child: Child,
}

/// Manages Atlas-spawned `helios-sim` processes and reusable HTTP client.
#[derive(Clone)]
pub struct SimCamManager {
    owned: Arc<Mutex<BTreeMap<u32, OwnedProcess>>>,
    http: reqwest::Client,
}

impl std::fmt::Debug for SimCamManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let count = self.owned.lock().map(|m| m.len()).unwrap_or(0);
        f.debug_struct("SimCamManager")
            .field("owned_count", &count)
            .finish_non_exhaustive()
    }
}

impl Default for SimCamManager {
    fn default() -> Self {
        Self::new()
    }
}

impl SimCamManager {
    #[must_use]
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_millis(600))
            .timeout(Duration::from_secs(4))
            .pool_max_idle_per_host(4)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            owned: Arc::new(Mutex::new(BTreeMap::new())),
            http,
        }
    }

    /// Returns Orion addresses of all live Atlas-spawned `helios-sim` processes.
    #[must_use]
    pub fn owned_orion_addresses(&self) -> Vec<Address> {
        let mut guard = self.owned.lock().unwrap_or_else(|e| e.into_inner());
        reap_exited(&mut guard);
        guard
            .values()
            .filter_map(|p| p.orion_addr.parse::<Address>().ok())
            .collect()
    }

    /// Returns whether `pid` was spawned by this Atlas instance.
    #[must_use]
    pub fn is_owned(&self, pid: u32) -> bool {
        let mut guard = self.owned.lock().unwrap_or_else(|e| e.into_inner());
        reap_exited(&mut guard);
        guard.contains_key(&pid)
    }

    /// Gracefully stops and reaps every `helios-sim` process spawned by Atlas.
    pub async fn shutdown_all(&self) {
        let targets: Vec<(u32, String)> = {
            let mut guard = self.owned.lock().unwrap_or_else(|e| e.into_inner());
            reap_exited(&mut guard);
            guard.values().map(|p| (p.pid, p.sim_url.clone())).collect()
        };
        for (pid, sim_url) in targets {
            if !sim_url.is_empty() {
                let url = format!("{}/v1/sim/stop", sim_url.trim_end_matches('/'));
                let _ = self
                    .http
                    .post(&url)
                    .timeout(Duration::from_millis(800))
                    .send()
                    .await;
            }
            let _ = self.reap_owned(pid, Duration::from_millis(600)).await;
        }
    }

    async fn reap_owned(&self, pid: u32, grace: Duration) -> bool {
        let owned = {
            let mut guard = self.owned.lock().unwrap_or_else(|e| e.into_inner());
            guard.remove(&pid)
        };
        let Some(mut proc) = owned else {
            return false;
        };
        let _ = tokio::task::spawn_blocking(move || {
            let deadline = Instant::now() + grace;
            loop {
                match proc.child.try_wait() {
                    Ok(Some(_)) => return,
                    Ok(None) if Instant::now() < deadline => {
                        std::thread::sleep(Duration::from_millis(40));
                    }
                    _ => {
                        let _ = proc.child.kill();
                        let _ = proc.child.wait();
                        return;
                    }
                }
            }
        })
        .await;
        true
    }
}

fn reap_exited(owned: &mut BTreeMap<u32, OwnedProcess>) {
    owned.retain(|_, proc| matches!(proc.child.try_wait(), Ok(None)));
}

/// Root directory where extracted `.simbundle` versions and the `current` symlink live.
#[must_use]
pub fn bundles_root(core: &Core) -> PathBuf {
    if let Some(dirs) = core.dirs() {
        return dirs.data.join("sim-bundles");
    }
    default_bundles_root()
}

#[must_use]
pub fn default_bundles_root() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(xdg).join("atlas").join("sim-bundles");
    }
    if let Some(home) = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|v| !v.is_empty())
    {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("atlas")
            .join("sim-bundles");
    }
    std::env::temp_dir().join("atlas").join("sim-bundles")
}

/// Directory scanned for running `helios-sim` discovery JSON files.
#[must_use]
pub fn runtime_discovery_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("ATLAS_HELIOS_SIM_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    if let Some(xdg) = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(xdg).join("helios-sim");
    }
    #[cfg(unix)]
    {
        PathBuf::from("/tmp/helios-sim")
    }
    #[cfg(not(unix))]
    {
        std::env::temp_dir().join("helios-sim")
    }
}

/// Checks whether a local OS process PID is currently alive (and not a zombie on Linux).
#[must_use]
pub fn is_pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(target_os = "linux")]
    {
        let stat_path = format!("/proc/{pid}/stat");
        let Ok(stat) = fs::read_to_string(&stat_path) else {
            return false;
        };
        // Format: "pid (comm) state ..." — find the last ')' so comm spaces/parens never confuse us.
        if let Some(rest) = stat.rsplit_once(')').map(|(_, r)| r.trim_start())
            && let Some(state) = rest.chars().next()
        {
            return state != 'Z' && state != 'X';
        }
        true
    }
    #[cfg(all(unix, not(target_os = "linux")))]
    {
        Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }
    #[cfg(windows)]
    {
        // Best-effort check without extra Win32 crate dependencies.
        Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .is_ok_and(|out| {
                let text = String::from_utf8_lossy(&out.stdout);
                text.contains(&pid.to_string())
            })
    }
}

/// Scans `dir` for live `helios-sim` discovery JSON descriptors, filtering out dead PIDs.
#[must_use]
pub fn scan_discovery_dir(dir: &Path) -> Vec<SimDiscoveryEntry> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(parsed) = serde_json::from_str::<SimDiscoveryEntry>(&raw) else {
            continue;
        };
        if parsed.orion_addr.trim().is_empty() || !is_pid_alive(parsed.pid) {
            continue;
        }
        out.push(parsed);
    }
    out.sort_by(|a, b| a.name.cmp(&b.name).then(a.pid.cmp(&b.pid)));
    out
}

/// Scans the default runtime discovery directory for live `helios-sim` Orion addresses.
#[must_use]
pub fn discover_orion_addresses(manager: Option<&SimCamManager>) -> Vec<Address> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    let mut push = |addr: Address| {
        if seen.insert(addr.to_string()) {
            out.push(addr);
        }
    };
    if let Some(mgr) = manager {
        for addr in mgr.owned_orion_addresses() {
            push(addr);
        }
    }
    for entry in scan_discovery_dir(&runtime_discovery_dir()) {
        if let Ok(addr) = entry.orion_addr.parse::<Address>() {
            push(addr);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Gaia `.simbundle` Signed-Archive Verification & Extraction
// ---------------------------------------------------------------------------

/// Build the exact Gaia `signed-archive` signing message under domain `"helios-sim\0"`.
#[must_use]
pub fn sim_bundle_signed_message(name: &str, version: &str, sums: &[u8]) -> Vec<u8> {
    let mut m = Vec::with_capacity(64 + name.len() + version.len());
    m.extend_from_slice(SIM_BUNDLE_DOMAIN);
    m.extend_from_slice(&1u32.to_le_bytes());
    m.extend_from_slice(&(name.len() as u32).to_le_bytes());
    m.extend_from_slice(name.as_bytes());
    m.extend_from_slice(&(version.len() as u32).to_le_bytes());
    m.extend_from_slice(version.as_bytes());
    m.extend_from_slice(&sha256_bytes(sums));
    m
}

/// Default trusted keys (bench key + optional `ATLAS_SIM_TRUSTED_PUBKEYS` comma-separated hex).
#[must_use]
pub fn default_trusted_keys() -> Vec<TrustedKey> {
    let mut keys = Vec::new();
    if let Some(k) = TrustedKey::from_hex(TRUSTED_BENCH_PUBKEY_HEX, "prometheus-bench") {
        keys.push(k);
    }
    if let Ok(extra) = std::env::var("ATLAS_SIM_TRUSTED_PUBKEYS") {
        for (idx, part) in extra.split(',').enumerate() {
            if let Some(k) = TrustedKey::from_hex(part, format!("env-key-{idx}"))
                && !keys.iter().any(|existing| existing.id == k.id)
            {
                keys.push(k);
            }
        }
    }
    keys
}

/// Result of verifying & installing a `.simbundle`.
#[derive(Clone, Debug, Serialize)]
pub struct InstalledBundle {
    pub name: String,
    pub version: String,
    pub bundle_dir: PathBuf,
    pub manifest: Value,
    pub signed_by: String,
    pub archive_sha256: String,
}

/// Extracts `(name, version)` from `sim-bundle.toml` regardless of whether fields sit under
/// `[bundle]`, `[sim]`, `[sim_bundle]`, `[package]`, or top-level.
fn parse_sim_bundle_identity(manifest: &toml::Value) -> Result<(String, String), String> {
    let get_str = |table: &toml::Value, key: &str| -> Option<String> {
        table
            .get(key)
            .and_then(toml::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let tables = [
        manifest.get("bundle"),
        manifest.get("sim"),
        manifest.get("sim_bundle"),
        manifest.get("package"),
        Some(manifest),
    ];
    let mut name = None;
    let mut version = None;
    for tbl in tables.into_iter().flatten() {
        if name.is_none() {
            name = get_str(tbl, "name");
        }
        if version.is_none() {
            version = get_str(tbl, "version");
        }
    }
    let version = version.ok_or_else(|| "sim-bundle.toml is missing a version field".to_owned())?;
    let name = name.unwrap_or_else(|| "helios-sim".to_owned());
    // Reject path traversal in version directory name.
    if version.contains('/')
        || version.contains('\\')
        || version.contains("..")
        || version == "current"
    {
        return Err(format!(
            "sim-bundle.toml has an invalid version `{version}`"
        ));
    }
    Ok((name, version))
}

/// Verifies a `.simbundle` tar archive against `trusted_keys`, unpacks `payload.tar.zst` into
/// `<dest_root>/<version>/`, checks `files.sha256` if present, and updates `<dest_root>/current`.
pub fn verify_and_install_bundle(
    archive_path: &Path,
    dest_root: &Path,
    trusted_keys: &[TrustedKey],
) -> Result<InstalledBundle, String> {
    if !archive_path.is_file() {
        return Err(format!(
            "bundle file does not exist: {}",
            archive_path.display()
        ));
    }

    // 1. Read outer tar members in order and compute each member's SHA-256 + overall archive hash.
    let archive_bytes = fs::read(archive_path)
        .map_err(|e| format!("could not read {}: {e}", archive_path.display()))?;
    let archive_sha256 = hex_encode(&sha256_bytes(&archive_bytes));

    let mut outer = tar::Archive::new(io::Cursor::new(&archive_bytes));
    let mut member_hashes: Vec<(String, [u8; 32])> = Vec::new();
    let mut manifest_bytes: Option<Vec<u8>> = None;
    let mut payload_bytes: Option<Vec<u8>> = None;
    let mut sums_bytes: Option<Vec<u8>> = None;
    let mut sig_bytes: Option<Vec<u8>> = None;

    let entries = outer
        .entries()
        .map_err(|e| format!("not a valid .simbundle tar archive: {e}"))?;
    for entry_res in entries {
        let mut entry = entry_res.map_err(|e| format!("corrupt tar entry in .simbundle: {e}"))?;
        let raw_name = entry
            .path()
            .map_err(|e| format!("invalid tar path in .simbundle: {e}"))?
            .to_string_lossy()
            .trim_start_matches("./")
            .to_owned();
        let size = entry.size();
        match raw_name.as_str() {
            "sim-bundle.toml" => {
                if size > SMALL_MEMBER_MAX {
                    return Err("sim-bundle.toml exceeds maximum allowed size".into());
                }
                let mut buf = Vec::with_capacity(size as usize);
                entry
                    .read_to_end(&mut buf)
                    .map_err(|e| format!("reading sim-bundle.toml: {e}"))?;
                member_hashes.push((raw_name, sha256_bytes(&buf)));
                manifest_bytes = Some(buf);
            }
            "payload.tar.zst" => {
                if size > PAYLOAD_MEMBER_MAX {
                    return Err("payload.tar.zst exceeds maximum allowed size (512 MiB)".into());
                }
                let mut buf = Vec::with_capacity(size as usize);
                entry
                    .read_to_end(&mut buf)
                    .map_err(|e| format!("reading payload.tar.zst: {e}"))?;
                member_hashes.push((raw_name, sha256_bytes(&buf)));
                payload_bytes = Some(buf);
            }
            "SHA256SUMS" => {
                if size > SMALL_MEMBER_MAX {
                    return Err("SHA256SUMS exceeds maximum allowed size".into());
                }
                let mut buf = Vec::with_capacity(size as usize);
                entry
                    .read_to_end(&mut buf)
                    .map_err(|e| format!("reading SHA256SUMS: {e}"))?;
                sums_bytes = Some(buf);
            }
            "sim.sig" => {
                if size > SMALL_MEMBER_MAX {
                    return Err("sim.sig exceeds maximum allowed size".into());
                }
                let mut buf = Vec::with_capacity(size as usize);
                entry
                    .read_to_end(&mut buf)
                    .map_err(|e| format!("reading sim.sig: {e}"))?;
                sig_bytes = Some(buf);
            }
            other => {
                // Hash any other declared member before SHA256SUMS, or refuse trailing unknown files.
                if sums_bytes.is_some() {
                    return Err(format!(
                        "unexpected trailing member `{other}` after SHA256SUMS in .simbundle"
                    ));
                }
                if size > SMALL_MEMBER_MAX {
                    return Err(format!("member `{other}` exceeds allowed size"));
                }
                let mut buf = Vec::with_capacity(size as usize);
                entry
                    .read_to_end(&mut buf)
                    .map_err(|e| format!("reading {other}: {e}"))?;
                member_hashes.push((raw_name, sha256_bytes(&buf)));
            }
        }
    }

    let manifest_raw =
        manifest_bytes.ok_or_else(|| "missing sim-bundle.toml in .simbundle".to_owned())?;
    let payload_raw =
        payload_bytes.ok_or_else(|| "missing payload.tar.zst in .simbundle".to_owned())?;
    let sums_raw = sums_bytes.ok_or_else(|| "missing SHA256SUMS in .simbundle".to_owned())?;
    let sig_raw = sig_bytes.ok_or_else(|| "missing sim.sig in .simbundle".to_owned())?;

    // 2. Parse manifest identity.
    let manifest_text = String::from_utf8(manifest_raw.clone())
        .map_err(|_| "sim-bundle.toml is not valid UTF-8".to_owned())?;
    let manifest_toml: toml::Value = toml::from_str(&manifest_text)
        .map_err(|e| format!("sim-bundle.toml is not valid TOML: {e}"))?;
    let (name, version) = parse_sim_bundle_identity(&manifest_toml)?;
    let manifest_json = serde_json::to_value(&manifest_toml).unwrap_or(Value::Null);

    // 3. Verify LMNSSIG1 Ed25519 signature BEFORE trusting hashes or unpacking anything.
    if sig_raw.len() != SIG_LEN {
        return Err(format!(
            "sim.sig is malformed: {} bytes, expected {SIG_LEN}",
            sig_raw.len()
        ));
    }
    if &sig_raw[0..8] != b"LMNSSIG1" {
        return Err("sim.sig is malformed: missing LMNSSIG1 magic".into());
    }
    if sig_raw[8] != 1 || sig_raw[9..12] != [0, 0, 0] {
        return Err(format!(
            "sim.sig uses unsupported algorithm {} (expected 1 = Ed25519)",
            sig_raw[8]
        ));
    }
    let key_id = &sig_raw[12..44];
    let trusted = trusted_keys
        .iter()
        .find(|k| k.id.as_slice() == key_id)
        .ok_or_else(|| {
            format!(
                "sim.sig is signed by untrusted key {} (expected Prometheus bench/release key)",
                &hex_encode(key_id)[..16]
            )
        })?;
    let vk = VerifyingKey::from_bytes(&trusted.public)
        .map_err(|_| "trusted verifying key is invalid".to_owned())?;
    let sig_arr: [u8; 64] = sig_raw[44..108]
        .try_into()
        .map_err(|_| "sim.sig signature slice malformed".to_owned())?;
    let signature = Signature::from_bytes(&sig_arr);
    let msg = sim_bundle_signed_message(&name, &version, &sums_raw);
    vk.verify_strict(&msg, &signature).map_err(|_| {
        "sim.sig Ed25519 verification failed (signature does not match bundle)".to_owned()
    })?;

    // 4. Verify SHA256SUMS covers every preceding member exactly.
    let sums_text =
        std::str::from_utf8(&sums_raw).map_err(|_| "SHA256SUMS is not UTF-8".to_owned())?;
    let lines: Vec<&str> = sums_text.lines().collect();
    if lines.len() != member_hashes.len() || !sums_text.ends_with('\n') {
        return Err(format!(
            "SHA256SUMS lists {} entries but archive contains {} members",
            lines.len(),
            member_hashes.len()
        ));
    }
    for ((member, actual_hash), line) in member_hashes.iter().zip(&lines) {
        let (expected_hex, listed_name) = line
            .split_once("  ")
            .ok_or_else(|| format!("malformed line in SHA256SUMS: `{line}`"))?;
        if listed_name != member {
            return Err(format!(
                "SHA256SUMS lists `{listed_name}` where `{member}` was found"
            ));
        }
        let actual_hex = hex_encode(actual_hash);
        if expected_hex != actual_hex {
            return Err(format!(
                "SHA-256 mismatch for `{member}` (expected {expected_hex}, got {actual_hex})"
            ));
        }
    }

    // 5. Unpack payload.tar.zst into a fresh staging directory, rejecting unsafe paths/links.
    fs::create_dir_all(dest_root)
        .map_err(|e| format!("could not create {}: {e}", dest_root.display()))?;
    let staging = dest_root.join(format!(".staging-{version}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging)
        .map_err(|e| format!("could not create staging dir {}: {e}", staging.display()))?;

    let unpack_result = unpack_payload_zst(&payload_raw, &staging, &manifest_raw);
    if let Err(err) = unpack_result {
        let _ = fs::remove_dir_all(&staging);
        return Err(err);
    }

    // 6. Atomically move staging into `<dest_root>/<version>` and update `current` symlink.
    let target_dir = dest_root.join(&version);
    if target_dir.exists() {
        fs::remove_dir_all(&target_dir)
            .map_err(|e| format!("could not replace existing {}: {e}", target_dir.display()))?;
    }
    fs::rename(&staging, &target_dir).map_err(|e| {
        let _ = fs::remove_dir_all(&staging);
        format!(
            "could not install bundle into {}: {e}",
            target_dir.display()
        )
    })?;
    update_current_link(dest_root, &version, &target_dir)?;

    Ok(InstalledBundle {
        name,
        version,
        bundle_dir: target_dir,
        manifest: manifest_json,
        signed_by: trusted.label.clone(),
        archive_sha256,
    })
}

fn unpack_payload_zst(
    payload_zst: &[u8],
    staging: &Path,
    manifest_raw: &[u8],
) -> Result<(), String> {
    let decoder = ruzstd::decoding::StreamingDecoder::new(io::Cursor::new(payload_zst))
        .map_err(|e| format!("could not decode payload.tar.zst: {e}"))?;
    let mut inner = tar::Archive::new(BufReader::new(decoder));
    let mut files_sha256: Option<String> = None;

    let entries = inner
        .entries()
        .map_err(|e| format!("corrupt tar inside payload.tar.zst: {e}"))?;
    for entry_res in entries {
        let mut entry = entry_res.map_err(|e| format!("corrupt entry in payload.tar.zst: {e}"))?;
        let rel = entry
            .path()
            .map_err(|e| format!("invalid path in payload.tar.zst: {e}"))?
            .into_owned();
        let clean_rel = sanitize_relative_path(&rel)?;
        if clean_rel.as_os_str().is_empty() {
            continue;
        }
        let dest = staging.join(&clean_rel);
        let entry_type = entry.header().entry_type();
        let mode = entry.header().mode().unwrap_or(0o644);

        if entry_type.is_dir() {
            fs::create_dir_all(&dest)
                .map_err(|e| format!("creating dir {}: {e}", clean_rel.display()))?;
        } else if entry_type.is_file() {
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("creating parent for {}: {e}", clean_rel.display()))?;
            }
            if clean_rel == Path::new("files.sha256") {
                let mut text = String::new();
                entry
                    .read_to_string(&mut text)
                    .map_err(|e| format!("reading files.sha256: {e}"))?;
                files_sha256 = Some(text);
                continue;
            }
            let mut out = File::create(&dest)
                .map_err(|e| format!("creating file {}: {e}", clean_rel.display()))?;
            io::copy(&mut entry, &mut out)
                .map_err(|e| format!("writing file {}: {e}", clean_rel.display()))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                // Preserve execute bits without allowing setuid/setgid.
                let safe_mode = mode & 0o777;
                let _ = fs::set_permissions(&dest, fs::Permissions::from_mode(safe_mode));
            }
            #[cfg(not(unix))]
            let _ = mode;
        } else if entry_type.is_symlink() {
            let link_target = entry
                .link_name()
                .map_err(|e| format!("reading symlink target for {}: {e}", clean_rel.display()))?
                .ok_or_else(|| format!("symlink {} missing target", clean_rel.display()))?
                .into_owned();
            validate_symlink_inside_tree(&clean_rel, &link_target)?;
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("creating parent for {}: {e}", clean_rel.display()))?;
            }
            #[cfg(unix)]
            {
                std::os::unix::fs::symlink(&link_target, &dest)
                    .map_err(|e| format!("creating symlink {}: {e}", clean_rel.display()))?;
            }
            #[cfg(not(unix))]
            {
                let _ = link_target;
            }
        } else {
            return Err(format!(
                "refused unsupported tar entry `{}` ({entry_type:?}) in payload.tar.zst",
                clean_rel.display()
            ));
        }
    }

    // Verify files.sha256 if present inside the payload tree.
    if let Some(list) = files_sha256 {
        for line in list.lines().filter(|l| !l.trim().is_empty()) {
            let (expected_hex, rel_str) = line
                .split_once("  ")
                .ok_or_else(|| format!("malformed line in files.sha256: `{line}`"))?;
            let clean = sanitize_relative_path(Path::new(rel_str))?;
            let file_path = staging.join(&clean);
            let data = fs::read(&file_path).map_err(|e| {
                format!(
                    "files.sha256 lists `{}` which could not be read: {e}",
                    clean.display()
                )
            })?;
            let actual_hex = hex_encode(&sha256_bytes(&data));
            if actual_hex != expected_hex {
                return Err(format!(
                    "payload file `{}` failed files.sha256 check (expected {expected_hex}, got {actual_hex})",
                    clean.display()
                ));
            }
        }
    }

    // Always store sim-bundle.toml inside the extracted bundle dir for status queries.
    let manifest_dest = staging.join("sim-bundle.toml");
    if !manifest_dest.exists() {
        fs::write(&manifest_dest, manifest_raw)
            .map_err(|e| format!("writing sim-bundle.toml: {e}"))?;
    }

    // Ensure bin/helios-sim is executable on Unix if present.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let bin_dir = staging.join("bin");
        if let Ok(entries) = fs::read_dir(&bin_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file()
                    && let Ok(md) = fs::metadata(&p)
                {
                    let m = md.permissions().mode();
                    if m & 0o111 == 0 {
                        let _ = fs::set_permissions(&p, fs::Permissions::from_mode(m | 0o755));
                    }
                }
            }
        }
    }

    Ok(())
}

fn sanitize_relative_path(path: &Path) -> Result<PathBuf, String> {
    let mut clean = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::Normal(part) => clean.push(part),
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!(
                    "refused unsafe path `{}` inside .simbundle payload",
                    path.display()
                ));
            }
        }
    }
    Ok(clean)
}

fn validate_symlink_inside_tree(link_rel: &Path, target: &Path) -> Result<(), String> {
    if target.is_absolute() {
        return Err(format!(
            "refused absolute symlink `{}` -> `{}` inside payload",
            link_rel.display(),
            target.display()
        ));
    }
    let mut depth: i32 = link_rel
        .parent()
        .map(|p| p.components().count() as i32)
        .unwrap_or(0);
    for comp in target.components() {
        match comp {
            Component::CurDir => {}
            Component::Normal(_) => depth += 1,
            Component::ParentDir => {
                depth -= 1;
                if depth < 0 {
                    return Err(format!(
                        "refused escaping symlink `{}` -> `{}` inside payload",
                        link_rel.display(),
                        target.display()
                    ));
                }
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(format!(
                    "refused unsafe symlink `{}` -> `{}`",
                    link_rel.display(),
                    target.display()
                ));
            }
        }
    }
    Ok(())
}

fn update_current_link(dest_root: &Path, version: &str, target_dir: &Path) -> Result<(), String> {
    let current = dest_root.join("current");
    if current.symlink_metadata().is_ok() {
        if current.is_dir() && !current.is_symlink() {
            let _ = fs::remove_dir_all(&current);
        } else {
            let _ = fs::remove_file(&current);
        }
    }
    #[cfg(unix)]
    {
        let _ = target_dir;
        std::os::unix::fs::symlink(version, &current)
            .map_err(|e| format!("could not update current symlink: {e}"))?;
    }
    #[cfg(windows)]
    {
        let _ = version;
        // On Windows without Developer Mode symlink privileges, write a small pointer file fallback.
        if std::os::windows::fs::symlink_dir(target_dir, &current).is_err() {
            fs::write(
                dest_root.join("current.txt"),
                target_dir.to_string_lossy().as_bytes(),
            )
            .map_err(|e| format!("could not record current bundle path: {e}"))?;
        }
    }
    Ok(())
}

/// Resolves the currently installed bundle directory, version, and parsed `sim-bundle.toml`.
#[must_use]
pub fn resolve_installed_bundle(root: &Path) -> Option<(String, PathBuf, Value)> {
    let current_link = root.join("current");
    let resolved = if current_link.exists() {
        fs::canonicalize(&current_link).unwrap_or(current_link)
    } else if let Ok(text) = fs::read_to_string(root.join("current.txt")) {
        let p = PathBuf::from(text.trim());
        if p.is_dir() {
            p
        } else {
            return None;
        }
    } else {
        return None;
    };
    if !resolved.is_dir() {
        return None;
    }
    let manifest_path = resolved.join("sim-bundle.toml");
    let (version, manifest) = if let Ok(text) = fs::read_to_string(&manifest_path)
        && let Ok(val) = toml::from_str::<toml::Value>(&text)
    {
        let ver = parse_sim_bundle_identity(&val)
            .map(|(_, v)| v)
            .unwrap_or_else(|_| {
                resolved
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("unknown")
                    .to_owned()
            });
        (ver, serde_json::to_value(&val).unwrap_or(Value::Null))
    } else {
        let ver = resolved
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
            .to_owned();
        (ver, Value::Null)
    };
    Some((version, resolved, manifest))
}

/// Candidate directories where a built-in `helios-sim` runtime or `.simbundle` may be staged
/// alongside the Atlas executable or installed system package.
fn bundled_sim_candidates() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(env_dir) = std::env::var_os("ATLAS_SIM_BUNDLE_DIR").filter(|v| !v.is_empty()) {
        dirs.push(PathBuf::from(env_dir));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        dirs.push(exe_dir.join("sim"));
        dirs.push(exe_dir.join("bundle").join("sim"));
        dirs.push(exe_dir.join("resources").join("sim"));
        if let Some(prefix) = exe_dir.parent() {
            dirs.push(
                prefix
                    .join("lib")
                    .join("atlas-hardware-manager")
                    .join("sim"),
            );
            dirs.push(
                prefix
                    .join("share")
                    .join("atlas-hardware-manager")
                    .join("sim"),
            );
            dirs.push(prefix.join("Resources").join("sim"));
        }
    }
    #[cfg(target_os = "linux")]
    dirs.push(PathBuf::from("/usr/lib/atlas-hardware-manager/sim"));
    // Never embed the builder's repo checkout path into shipped release binaries (SHIPPED-PATHS).
    #[cfg(debug_assertions)]
    dirs.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("bundle")
            .join("sim"),
    );
    dirs
}

fn read_bundle_dir_meta(dir: &Path) -> (String, Value) {
    let manifest_path = dir.join("sim-bundle.toml");
    if let Ok(text) = fs::read_to_string(&manifest_path)
        && let Ok(val) = toml::from_str::<toml::Value>(&text)
    {
        let ver = parse_sim_bundle_identity(&val)
            .map(|(_, v)| v)
            .unwrap_or_else(|_| {
                dir.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("builtin")
                    .to_owned()
            });
        return (ver, serde_json::to_value(&val).unwrap_or(Value::Null));
    }
    let ver = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("builtin")
        .to_owned();
    (ver, Value::Null)
}

fn find_latest_builtin_simbundle(candidates: &[PathBuf]) -> Option<PathBuf> {
    for dir in candidates {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        let mut archives: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("simbundle"))
            .collect();
        archives.sort();
        if let Some(archive) = archives.pop() {
            return Some(archive);
        }
    }
    None
}

fn has_builtin_bundle_in(candidates: &[PathBuf]) -> bool {
    candidates
        .iter()
        .any(|dir| dir.join("bin").join(sim_binary_name()).is_file())
        || find_latest_builtin_simbundle(candidates).is_some()
}

/// Resolves the active `helios-sim` bundle: prefers a user-installed override in `root`,
/// otherwise automatically discovers a built-in extracted runtime dir (e.g. `/usr/lib/atlas-hardware-manager/sim`)
/// or verifies and extracts a bundled `.simbundle` archive on first use (and refreshes automatically
/// when a previously auto-extracted built-in archive is updated by a newer Atlas package).
/// Returns `(version, bundle_dir, manifest, is_builtin)`.
fn resolve_or_extract_builtin_bundle(root: &Path) -> Option<(String, PathBuf, Value, bool)> {
    let candidates = bundled_sim_candidates();
    let builtin_marker = root.join(".builtin-sha256");

    // 1. Existing bundle in `bundles_root` (valid if bin/helios-sim exists).
    if let Some((version, dir, manifest)) = resolve_installed_bundle(root)
        && dir.join("bin").join(sim_binary_name()).is_file()
    {
        if let Ok(prev_hash) = fs::read_to_string(&builtin_marker) {
            let prev_hash = prev_hash.trim();
            if let Some(archive) = find_latest_builtin_simbundle(&candidates)
                && let Ok(curr_hash) = sha256_file(&archive)
                && curr_hash != prev_hash
            {
                let keys = default_trusted_keys();
                if let Ok(installed) = verify_and_install_bundle(&archive, root, &keys)
                    && installed
                        .bundle_dir
                        .join("bin")
                        .join(sim_binary_name())
                        .is_file()
                {
                    let _ = fs::write(&builtin_marker, &curr_hash);
                    return Some((
                        installed.version,
                        installed.bundle_dir,
                        installed.manifest,
                        true,
                    ));
                }
            }
            return Some((version, dir, manifest, true));
        }
        return Some((version, dir, manifest, false));
    }

    // 2. Built-in pre-extracted runtime directory shipped with Atlas.
    for dir in &candidates {
        if dir.join("bin").join(sim_binary_name()).is_file() {
            let (version, manifest) = read_bundle_dir_meta(dir);
            return Some((version, dir.clone(), manifest, true));
        }
    }

    // 3. Built-in signed `.simbundle` archive shipped in a resource dir: verify & unpack automatically.
    let keys = default_trusted_keys();
    if let Some(archive) = find_latest_builtin_simbundle(&candidates)
        && let Ok(installed) = verify_and_install_bundle(&archive, root, &keys)
        && installed
            .bundle_dir
            .join("bin")
            .join(sim_binary_name())
            .is_file()
    {
        if let Ok(hash) = sha256_file(&archive) {
            let _ = fs::write(&builtin_marker, hash);
        }
        return Some((
            installed.version,
            installed.bundle_dir,
            installed.manifest,
            true,
        ));
    }

    None
}

fn scan_available_bundles(root: &Path, extra_dirs: &[PathBuf]) -> Vec<Value> {
    let mut dirs = Vec::new();
    if let Some(scan_dir) = std::env::var_os("ATLAS_SIM_SCAN_DIR").filter(|v| !v.is_empty()) {
        dirs.push(PathBuf::from(scan_dir));
    }
    dirs.extend(bundled_sim_candidates());
    if let Some(home) = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|v| !v.is_empty())
    {
        dirs.push(PathBuf::from(&home).join("Downloads"));
    }
    dirs.push(root.to_path_buf());
    dirs.extend(extra_dirs.iter().cloned());

    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    for dir in dirs {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("simbundle") || !path.is_file() {
                continue;
            }
            let canon = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if !seen.insert(canon) {
                continue;
            }
            let md = fs::metadata(&path).ok();
            let size_bytes = md.as_ref().map_or(0, fs::Metadata::len);
            let modified_ms = md
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0u64, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
            let filename = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("bundle.simbundle")
                .to_owned();
            found.push(json!({
                "path": path.display().to_string(),
                "filename": filename,
                "size_bytes": size_bytes,
                "modified_ms": modified_ms,
            }));
        }
    }
    found.sort_by(|a, b| {
        b.get("modified_ms")
            .and_then(Value::as_u64)
            .cmp(&a.get("modified_ms").and_then(Value::as_u64))
    });
    found
}

// ---------------------------------------------------------------------------
// RPC Router (`sim_cam.*`)
// ---------------------------------------------------------------------------

pub async fn call(core: &Core, name: &str, arguments: Value) -> CallResult {
    match name {
        "sim_cam.bundle_status" => bundle_status(core, arguments).await,
        "sim_cam.install_bundle" => install_bundle(core, arguments).await,
        "sim_cam.remote_releases" => remote_releases(arguments).await,
        "sim_cam.install_remote" => install_remote(core, arguments).await,
        "sim_cam.revert_builtin" => revert_builtin(core).await,
        "sim_cam.list" => list_instances(core).await,
        "sim_cam.spawn" => spawn_instance(core, arguments).await,
        "sim_cam.configure" => configure_instance(core, arguments).await,
        "sim_cam.set_pose" => set_pose_instance(core, arguments).await,
        "sim_cam.push_frame" => push_frame_instance(core, arguments).await,
        "sim_cam.stop" => stop_instance(core, arguments).await,
        _ => Err(CallError(format!("no call named `{name}` in this build"))),
    }
}

async fn bundle_status(core: &Core, arguments: Value) -> CallResult {
    #[derive(Deserialize, Default)]
    struct StatusArgs {
        #[serde(default)]
        search_dirs: Vec<String>,
    }
    let req: StatusArgs = if arguments.is_null() {
        StatusArgs::default()
    } else {
        args("sim_cam.bundle_status", arguments)?
    };
    let root = bundles_root(core);
    let extra: Vec<PathBuf> = req.search_dirs.into_iter().map(PathBuf::from).collect();
    let res = tokio::task::spawn_blocking(move || {
        let has_builtin = has_builtin_bundle_in(&bundled_sim_candidates());
        let installed = resolve_or_extract_builtin_bundle(&root);
        let available = scan_available_bundles(&root, &extra);
        match installed {
            Some((version, dir, manifest, builtin)) => {
                let bin_exists = dir.join("bin").join(sim_binary_name()).is_file();
                json!({
                    "installed": bin_exists,
                    "builtin": builtin,
                    "has_builtin": has_builtin,
                    "version": version,
                    "bundle_dir": dir.display().to_string(),
                    "manifest": manifest,
                    "available_bundles": available,
                    "runtime_dir": runtime_discovery_dir().display().to_string(),
                })
            }
            None => json!({
                "installed": false,
                "builtin": false,
                "has_builtin": has_builtin,
                "version": Value::Null,
                "bundle_dir": Value::Null,
                "manifest": Value::Null,
                "available_bundles": available,
                "runtime_dir": runtime_discovery_dir().display().to_string(),
            }),
        }
    })
    .await
    .map_err(|e| CallError(format!("bundle_status task failed: {e}")))?;
    Ok(res)
}

async fn install_bundle(core: &Core, arguments: Value) -> CallResult {
    #[derive(Deserialize, Default)]
    struct InstallArgs {
        #[serde(default)]
        path: Option<String>,
        #[serde(default)]
        pick: bool,
    }
    let req: InstallArgs = if arguments.is_null() {
        InstallArgs::default()
    } else {
        args("sim_cam.install_bundle", arguments)?
    };

    let chosen_path: PathBuf = match req.path.filter(|p| !p.trim().is_empty()) {
        Some(p) => PathBuf::from(p.trim()),
        None if req.pick => {
            let Some(picker) = core.boards().picker() else {
                return Err(CallError("native file picker is unavailable".into()));
            };
            let picked = tokio::task::spawn_blocking(move || {
                picker.pick("Select Gaia .simbundle Archive", &["simbundle"])
            })
            .await
            .map_err(|e| CallError(format!("file picker failed: {e}")))?;
            match picked {
                Some(p) => p,
                None => return Ok(json!({ "installed": false, "cancelled": true })),
            }
        }
        None => {
            return Err(CallError(
                "sim_cam.install_bundle requires `path` or `pick: true`".into(),
            ));
        }
    };

    let root = bundles_root(core);
    let keys = default_trusted_keys();
    let installed = tokio::task::spawn_blocking(move || {
        let res = verify_and_install_bundle(&chosen_path, &root, &keys);
        if res.is_ok() {
            let _ = fs::remove_file(root.join(".builtin-sha256"));
        }
        res
    })
    .await
    .map_err(|e| CallError(format!("install task failed: {e}")))?
    .map_err(CallError)?;

    core.log().breadcrumb(&format!(
        "installed helios-sim bundle {} ({}) into {}",
        installed.version,
        installed.signed_by,
        installed.bundle_dir.display()
    ));

    Ok(json!({
        "installed": true,
        "name": installed.name,
        "version": installed.version,
        "bundle_dir": installed.bundle_dir.display().to_string(),
        "manifest": installed.manifest,
        "signed_by": installed.signed_by,
        "archive_sha256": installed.archive_sha256,
    }))
}

const DEFAULT_SIM_RELEASE_URLS: &[(&str, &str)] = &[
    (
        "Prometheus-Dynamics/HeliOS",
        "https://api.github.com/repos/Prometheus-Dynamics/HeliOS/releases?per_page=15",
    ),
    (
        "Prometheus-Dynamics/Atlas-Hardware-Manager",
        "https://api.github.com/repos/Prometheus-Dynamics/Atlas-Hardware-Manager/releases?per_page=15",
    ),
];

fn remote_release_sources() -> Vec<(String, String)> {
    if let Ok(raw) = std::env::var("ATLAS_SIM_RELEASES_URL") {
        let urls: Vec<(String, String)> = raw
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|u| {
                let label = u
                    .split("/repos/")
                    .nth(1)
                    .and_then(|rest| rest.split("/releases").next())
                    .unwrap_or("custom")
                    .to_owned();
                (label, u.to_owned())
            })
            .collect();
        if !urls.is_empty() {
            return urls;
        }
    }
    DEFAULT_SIM_RELEASE_URLS
        .iter()
        .map(|(repo, url)| ((*repo).to_owned(), (*url).to_owned()))
        .collect()
}

fn parse_github_release_simbundle_assets(repo: &str, payload: &Value) -> Vec<Value> {
    let releases: Vec<&Value> = if let Some(arr) = payload.as_array() {
        arr.iter().collect()
    } else if payload.is_object() {
        vec![payload]
    } else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for rel in releases {
        let tag = rel
            .get("tag_name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let rel_name = rel
            .get("name")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(tag.as_str())
            .to_owned();
        let published_at = rel
            .get("published_at")
            .or_else(|| rel.get("created_at"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let prerelease = rel
            .get("prerelease")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let Some(assets) = rel.get("assets").and_then(Value::as_array) else {
            continue;
        };
        for asset in assets {
            let Some(filename) = asset.get("name").and_then(Value::as_str) else {
                continue;
            };
            let lo = filename.to_ascii_lowercase();
            if !lo.starts_with("helios-sim-") || !lo.ends_with(".simbundle") {
                continue;
            }
            let Some(url) = asset
                .get("browser_download_url")
                .or_else(|| asset.get("url"))
                .and_then(Value::as_str)
                .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
            else {
                continue;
            };
            let size_bytes = asset.get("size").and_then(Value::as_u64).unwrap_or(0);
            out.push(json!({
                "repo": repo,
                "tag": tag,
                "name": rel_name,
                "filename": filename,
                "url": url,
                "size_bytes": size_bytes,
                "published_at": published_at,
                "prerelease": prerelease,
            }));
        }
    }
    out
}

fn build_remote_http_client(timeout: Duration) -> Result<reqwest::Client, CallError> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(timeout)
        .user_agent("atlas-hardware-manager")
        .build()
        .map_err(|e| CallError(format!("could not create HTTP client: {e}")))
}

async fn remote_releases(_arguments: Value) -> CallResult {
    let client = build_remote_http_client(Duration::from_secs(15))?;
    let token = std::env::var("GITHUB_TOKEN")
        .or_else(|_| std::env::var("GH_TOKEN"))
        .ok()
        .filter(|s| !s.trim().is_empty());

    let mut releases = Vec::new();
    let mut errors = Vec::new();
    let mut seen_urls = BTreeSet::new();

    for (repo, url) in remote_release_sources() {
        let mut req = client
            .get(&url)
            .header(reqwest::header::ACCEPT, "application/vnd.github+json");
        if let Some(tok) = &token {
            req = req.header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {}", tok.trim()),
            );
        }
        match req.send().await {
            Ok(resp) if resp.status().is_success() => match resp.text().await {
                Ok(text) => match serde_json::from_str::<Value>(&text) {
                    Ok(val) => {
                        for item in parse_github_release_simbundle_assets(&repo, &val) {
                            let key = item
                                .get("url")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_owned();
                            if seen_urls.insert(key) {
                                releases.push(item);
                            }
                        }
                    }
                    Err(e) => errors.push(format!("{repo}: invalid JSON response ({e})")),
                },
                Err(e) => errors.push(format!("{repo}: failed reading response ({e})")),
            },
            Ok(resp) => {
                errors.push(format!("{repo}: HTTP {}", resp.status()));
            }
            Err(e) => {
                errors.push(format!("{repo}: {e}"));
            }
        }
    }

    releases.sort_by(|a, b| {
        let pa = a.get("published_at").and_then(Value::as_str).unwrap_or("");
        let pb = b.get("published_at").and_then(Value::as_str).unwrap_or("");
        pb.cmp(pa)
    });

    Ok(json!({
        "releases": releases,
        "errors": errors,
    }))
}

async fn install_remote(core: &Core, arguments: Value) -> CallResult {
    #[derive(Deserialize)]
    struct RemoteInstallArgs {
        url: String,
        #[serde(default)]
        filename: Option<String>,
    }
    let req: RemoteInstallArgs = args("sim_cam.install_remote", arguments)?;
    let url = req.url.trim().to_owned();
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err(CallError(
            "sim_cam.install_remote requires an http:// or https:// URL".into(),
        ));
    }

    let client = build_remote_http_client(Duration::from_secs(180))?;
    let mut http_req = client.get(&url);
    if let Ok(tok) = std::env::var("GITHUB_TOKEN").or_else(|_| std::env::var("GH_TOKEN"))
        && !tok.trim().is_empty()
        && url.contains("github.com")
    {
        http_req = http_req.header(
            reqwest::header::AUTHORIZATION,
            format!("Bearer {}", tok.trim()),
        );
    }
    let mut resp = http_req
        .send()
        .await
        .map_err(|e| CallError(format!("download failed for {url}: {e}")))?;
    if !resp.status().is_success() {
        return Err(CallError(format!(
            "download rejected ({}) for {url}",
            resp.status()
        )));
    }

    let root = bundles_root(core);
    let downloads_dir = root.join(".downloads");
    fs::create_dir_all(&downloads_dir)
        .map_err(|e| CallError(format!("could not create download staging dir: {e}")))?;
    let safe_name = req
        .filename
        .as_deref()
        .and_then(|s| Path::new(s).file_name().and_then(|n| n.to_str()))
        .unwrap_or("remote.simbundle");
    let stamp = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let tmp_path = downloads_dir.join(format!("{stamp}-{safe_name}"));

    let download_res: Result<u64, String> = async {
        let mut out = File::create(&tmp_path)
            .map_err(|e| format!("could not create {}: {e}", tmp_path.display()))?;
        let mut total = 0u64;
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| format!("download stream failed: {e}"))?
        {
            total += chunk.len() as u64;
            if total > PAYLOAD_MEMBER_MAX {
                return Err("remote .simbundle exceeded maximum allowed size".into());
            }
            use std::io::Write as _;
            out.write_all(&chunk)
                .map_err(|e| format!("failed writing downloaded bundle: {e}"))?;
        }
        Ok(total)
    }
    .await;

    if let Err(e) = download_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(CallError(e));
    }

    let keys = default_trusted_keys();
    let verify_path = tmp_path.clone();
    let root_for_verify = root.clone();
    let installed = tokio::task::spawn_blocking(move || {
        let res = verify_and_install_bundle(&verify_path, &root_for_verify, &keys);
        let _ = fs::remove_file(&verify_path);
        if res.is_ok() {
            let _ = fs::remove_file(root_for_verify.join(".builtin-sha256"));
        }
        res
    })
    .await
    .map_err(|e| CallError(format!("remote install verify task failed: {e}")))?
    .map_err(CallError)?;

    core.log().breadcrumb(&format!(
        "installed remote helios-sim bundle {} ({}) from {}",
        installed.version, installed.signed_by, url
    ));

    Ok(json!({
        "installed": true,
        "name": installed.name,
        "version": installed.version,
        "bundle_dir": installed.bundle_dir.display().to_string(),
        "manifest": installed.manifest,
        "signed_by": installed.signed_by,
        "archive_sha256": installed.archive_sha256,
    }))
}

fn revert_to_builtin_in(
    root: &Path,
    candidates: &[PathBuf],
) -> Result<(String, PathBuf, Value), String> {
    if !has_builtin_bundle_in(candidates) {
        return Err("no built-in helios-sim bundle is available to restore".into());
    }
    let current = root.join("current");
    if current.symlink_metadata().is_ok() {
        if current.is_dir() && !current.is_symlink() {
            let _ = fs::remove_dir_all(&current);
        } else {
            let _ = fs::remove_file(&current);
        }
    }
    let _ = fs::remove_file(root.join("current.txt"));
    let _ = fs::remove_file(root.join(".builtin-sha256"));

    // Restore from pre-extracted built-in dir or re-verify & unpack bundled `.simbundle`.
    for dir in candidates {
        if dir.join("bin").join(sim_binary_name()).is_file() {
            let (version, manifest) = read_bundle_dir_meta(dir);
            return Ok((version, dir.clone(), manifest));
        }
    }
    let keys = default_trusted_keys();
    if let Some(archive) = find_latest_builtin_simbundle(candidates) {
        let installed = verify_and_install_bundle(&archive, root, &keys)?;
        if let Ok(hash) = sha256_file(&archive) {
            let _ = fs::write(root.join(".builtin-sha256"), hash);
        }
        return Ok((installed.version, installed.bundle_dir, installed.manifest));
    }
    Err("built-in helios-sim bundle could not be restored".into())
}

async fn revert_builtin(core: &Core) -> CallResult {
    let root = bundles_root(core);
    let restored =
        tokio::task::spawn_blocking(move || revert_to_builtin_in(&root, &bundled_sim_candidates()))
            .await
            .map_err(|e| CallError(format!("revert task failed: {e}")))?
            .map_err(CallError)?;

    core.log().breadcrumb(&format!(
        "reverted helios-sim bundle to built-in {} ({})",
        restored.0,
        restored.1.display()
    ));

    Ok(json!({
        "reverted": true,
        "installed": true,
        "builtin": true,
        "version": restored.0,
        "bundle_dir": restored.1.display().to_string(),
        "manifest": restored.2,
    }))
}

async fn list_instances(core: &Core) -> CallResult {
    let mgr = core.sim_cams().clone();
    let runtime_dir = runtime_discovery_dir();
    let external = tokio::task::spawn_blocking(move || scan_discovery_dir(&runtime_dir))
        .await
        .map_err(|e| CallError(format!("scan runtime dir failed: {e}")))?;

    // Merge external discovery JSON with Atlas-owned processes (deduplicated by pid).
    let mut by_pid: BTreeMap<u32, (SimDiscoveryEntry, bool)> = BTreeMap::new();
    for entry in external {
        let owned = mgr.is_owned(entry.pid);
        by_pid.insert(entry.pid, (entry, owned));
    }
    {
        let mut guard = mgr.owned.lock().unwrap_or_else(|e| e.into_inner());
        reap_exited(&mut guard);
        for (pid, proc) in guard.iter() {
            by_pid.entry(*pid).or_insert_with(|| {
                (
                    SimDiscoveryEntry {
                        name: proc.name.clone(),
                        serial: String::new(),
                        pid: *pid,
                        orion_addr: proc.orion_addr.clone(),
                        http_url: String::new(),
                        sim_url: proc.sim_url.clone(),
                        config: Value::Null,
                    },
                    true,
                )
            });
        }
    }

    // Build inventory lookup map (serial & Orion addresses -> Atlas DeviceKey string).
    let inv_devices: Vec<(String, String, Vec<String>)> = core.with_inventory(|inv| {
        inv.all()
            .into_iter()
            .map(|rec| {
                let key = rec.key.to_string();
                let serial = key
                    .split_once(':')
                    .map(|(_, s)| s.to_owned())
                    .unwrap_or_default();
                let addrs = rec.links.iter().map(|l| l.address.clone()).collect();
                (key, serial, addrs)
            })
            .collect()
    });

    // Enrich each instance with live GET <sim_url>/v1/sim/status.
    let mut out = Vec::with_capacity(by_pid.len());
    for (_, (entry, owned)) in by_pid {
        let live_status = if !entry.sim_url.is_empty() {
            let url = format!("{}/v1/sim/status", entry.sim_url.trim_end_matches('/'));
            match mgr
                .http
                .get(&url)
                .timeout(Duration::from_millis(600))
                .send()
                .await
            {
                Ok(resp) if resp.status().is_success() => resp
                    .text()
                    .await
                    .ok()
                    .and_then(|t| serde_json::from_str::<Value>(&t).ok()),
                _ => None,
            }
        } else {
            None
        };

        let board_id = inv_devices
            .iter()
            .find(|(_, serial, addrs)| {
                (!entry.serial.is_empty() && serial == &entry.serial)
                    || (!entry.orion_addr.is_empty()
                        && addrs.iter().any(|a| a == &entry.orion_addr))
            })
            .map(|(key, _, _)| key.clone())
            .or_else(|| (!entry.serial.is_empty()).then(|| format!("raze:{}", entry.serial)));

        out.push(json!({
            "name": entry.name,
            "serial": entry.serial,
            "pid": entry.pid,
            "owned": owned,
            "orion_addr": entry.orion_addr,
            "http_url": entry.http_url,
            "sim_url": entry.sim_url,
            "board_id": board_id,
            "config": entry.config,
            "status": live_status,
            "online": live_status.is_some(),
        }));
    }

    Ok(json!({ "instances": out }))
}

#[derive(Deserialize)]
struct SpawnArgs {
    name: String,
    #[serde(default = "default_width")]
    width: u32,
    #[serde(default = "default_height")]
    height: u32,
    #[serde(default = "default_fps")]
    fps: f64,
    #[serde(default = "default_hfov")]
    hfov: f64,
    #[serde(default = "default_lens")]
    lens: String,
    #[serde(default = "default_scene")]
    scene: String,
    #[serde(default = "default_motion")]
    motion: String,
    #[serde(default = "default_exposure")]
    exposure_us: f64,
    #[serde(default = "default_gain")]
    gain_db: f64,
    #[serde(default = "default_noise")]
    noise: f64,
    #[serde(default)]
    k1: Option<f64>,
    #[serde(default)]
    k2: Option<f64>,
    #[serde(default)]
    k3: Option<f64>,
    #[serde(default)]
    k4: Option<f64>,
    #[serde(default)]
    mount: Option<[f64; 6]>,
    #[serde(default)]
    waypoints: Option<Value>,
    #[serde(default)]
    waypoints_loop: Option<bool>,
    #[serde(default)]
    nt4: Option<String>,
    #[serde(default)]
    bundle_dir: Option<String>,
    #[serde(default)]
    data_dir: Option<String>,
}

fn default_width() -> u32 {
    1280
}
fn default_height() -> u32 {
    800
}
fn default_fps() -> f64 {
    60.0
}
fn default_hfov() -> f64 {
    90.0
}
fn default_lens() -> String {
    "fisheye".into()
}
fn default_scene() -> String {
    "frc2026".into()
}
fn default_motion() -> String {
    "orbit".into()
}
fn default_exposure() -> f64 {
    1500.0
}
fn default_gain() -> f64 {
    2.0
}
fn default_noise() -> f64 {
    0.01
}

fn sim_binary_name() -> &'static str {
    #[cfg(windows)]
    {
        "helios-sim.exe"
    }
    #[cfg(not(windows))]
    {
        "helios-sim"
    }
}

async fn spawn_instance(core: &Core, arguments: Value) -> CallResult {
    let req: SpawnArgs = args("sim_cam.spawn", arguments)?;
    let clean_name = req.name.trim().to_owned();
    if clean_name.is_empty()
        || !clean_name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err(CallError(
            "virtual camera name must contain only letters, digits, `-`, `_`, or `.`".into(),
        ));
    }

    let root = bundles_root(core);
    let bundle_dir = match req.bundle_dir.filter(|s| !s.trim().is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => resolve_or_extract_builtin_bundle(&root)
            .map(|(_, dir, _, _)| dir)
            .ok_or_else(|| {
                CallError(
                    "no Gaia helios-sim runtime or .simbundle is available yet; install one first"
                        .into(),
                )
            })?,
    };
    let bin_path = bundle_dir.join("bin").join(sim_binary_name());
    if !bin_path.is_file() {
        return Err(CallError(format!(
            "helios-sim binary not found at {}",
            bin_path.display()
        )));
    }

    let data_dir = match req.data_dir.filter(|s| !s.trim().is_empty()) {
        Some(d) => PathBuf::from(d),
        None => root.join("instances").join(&clean_name),
    };
    fs::create_dir_all(&data_dir).map_err(|e| {
        CallError(format!(
            "could not create data dir {}: {e}",
            data_dir.display()
        ))
    })?;

    let mut cmd = Command::new(&bin_path);
    cmd.arg("run")
        .arg("--name")
        .arg(&clean_name)
        .arg("--bundle-dir")
        .arg(&bundle_dir)
        .arg("--data-dir")
        .arg(&data_dir)
        .arg("--width")
        .arg(req.width.to_string())
        .arg("--height")
        .arg(req.height.to_string())
        .arg("--fps")
        .arg(format!("{}", req.fps))
        .arg("--hfov")
        .arg(format!("{}", req.hfov))
        .arg("--lens")
        .arg(&req.lens)
        .arg("--scene")
        .arg(&req.scene)
        .arg("--motion")
        .arg(&req.motion)
        .arg("--exposure-us")
        .arg(format!("{}", req.exposure_us.max(1.0).round() as u32))
        .arg("--gain-db")
        .arg(format!("{}", req.gain_db))
        .arg("--noise")
        .arg(format!("{}", req.noise))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

    if let Some(nt4) = req.nt4.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        cmd.arg("--nt4").arg(nt4);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| CallError(format!("failed to spawn {}: {e}", bin_path.display())))?;
    let pid = child.id();

    let mgr = core.sim_cams().clone();
    let runtime_dir = runtime_discovery_dir();
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut discovered: Option<SimDiscoveryEntry> = None;
    let mut live_status: Option<Value> = None;

    while Instant::now() < deadline {
        if let Ok(Some(exit_status)) = child.try_wait() {
            let mut err_buf = String::new();
            if let Some(mut stderr) = child.stderr.take() {
                let _ = stderr.read_to_string(&mut err_buf);
            }
            let detail = err_buf.trim();
            return Err(CallError(if detail.is_empty() {
                format!("helios-sim exited early ({exit_status})")
            } else {
                format!("helios-sim exited early ({exit_status}): {detail}")
            }));
        }

        let entries = scan_discovery_dir(&runtime_dir);
        if let Some(entry) = entries
            .into_iter()
            .find(|e| e.pid == pid || e.name == clean_name)
        {
            let status_url = format!("{}/v1/sim/status", entry.sim_url.trim_end_matches('/'));
            if let Ok(resp) = mgr
                .http
                .get(&status_url)
                .timeout(Duration::from_millis(500))
                .send()
                .await
                && resp.status().is_success()
                && let Ok(text) = resp.text().await
                && let Ok(val) = serde_json::from_str::<Value>(&text)
            {
                discovered = Some(entry);
                live_status = Some(val);
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }

    let Some(entry) = discovered else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(CallError(format!(
            "timed out waiting for helios-sim `{clean_name}` (pid {pid}) to register in {}",
            runtime_dir.display()
        )));
    };

    // Apply optional distortion coefficients, mount extrinsics, or waypoint trajectories right after startup.
    if req.k1.is_some()
        || req.k2.is_some()
        || req.k3.is_some()
        || req.k4.is_some()
        || req.mount.is_some()
        || req.waypoints.is_some()
        || req.waypoints_loop.is_some()
    {
        let mut patch = serde_json::Map::new();
        if let Some(v) = req.k1 {
            patch.insert("k1".into(), json!(v));
        }
        if let Some(v) = req.k2 {
            patch.insert("k2".into(), json!(v));
        }
        if let Some(v) = req.k3 {
            patch.insert("k3".into(), json!(v));
        }
        if let Some(v) = req.k4 {
            patch.insert("k4".into(), json!(v));
        }
        if let Some(m) = req.mount {
            patch.insert("mount".into(), json!(m));
        }
        if let Some(wp) = req.waypoints {
            patch.insert("waypoints".into(), wp);
        }
        if let Some(lp) = req.waypoints_loop {
            patch.insert("waypoints_loop".into(), json!(lp));
        }
        let cfg_url = format!("{}/v1/sim/config", entry.sim_url.trim_end_matches('/'));
        let _ = mgr
            .http
            .post(&cfg_url)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(Value::Object(patch).to_string())
            .send()
            .await;
    }

    {
        let mut guard = mgr.owned.lock().unwrap_or_else(|e| e.into_inner());
        guard.insert(
            pid,
            OwnedProcess {
                name: entry.name.clone(),
                pid,
                sim_url: entry.sim_url.clone(),
                orion_addr: entry.orion_addr.clone(),
                child,
            },
        );
    }

    // Trigger an immediate discovery scan so the new virtual camera appears in BOARDS & SENSORS.
    core.scan_now();
    core.log().breadcrumb(&format!(
        "spawned helios-sim `{}` (pid {pid}, {})",
        entry.name, entry.orion_addr
    ));

    Ok(json!({
        "name": entry.name,
        "serial": entry.serial,
        "pid": entry.pid,
        "owned": true,
        "orion_addr": entry.orion_addr,
        "http_url": entry.http_url,
        "sim_url": entry.sim_url,
        "board_id": (!entry.serial.is_empty()).then(|| format!("raze:{}", entry.serial)),
        "config": entry.config,
        "status": live_status,
        "online": true,
    }))
}

fn resolve_target_sim_url(
    core: &Core,
    sim_url: Option<&str>,
    name: Option<&str>,
    serial: Option<&str>,
    pid: Option<u32>,
) -> Result<(String, Option<u32>), CallError> {
    if let Some(url) = sim_url.map(str::trim).filter(|s| !s.is_empty()) {
        return Ok((url.to_owned(), pid));
    }
    let entries = scan_discovery_dir(&runtime_discovery_dir());
    if let Some(found) = entries.into_iter().find(|e| {
        pid.is_some_and(|p| e.pid == p)
            || name.is_some_and(|n| !n.is_empty() && e.name == n)
            || serial.is_some_and(|s| !s.is_empty() && e.serial == s)
    }) {
        return Ok((found.sim_url, Some(found.pid)));
    }
    let guard = core
        .sim_cams()
        .owned
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(found) = guard.values().find(|p| {
        pid.is_some_and(|want| p.pid == want) || name.is_some_and(|n| !n.is_empty() && p.name == n)
    }) {
        return Ok((found.sim_url.clone(), Some(found.pid)));
    }
    Err(CallError("virtual camera instance not found".into()))
}

async fn configure_instance(core: &Core, arguments: Value) -> CallResult {
    let obj = arguments
        .as_object()
        .ok_or_else(|| CallError("sim_cam.configure expects a JSON object".into()))?;
    let sim_url = obj.get("sim_url").and_then(Value::as_str);
    let name = obj.get("name").and_then(Value::as_str);
    let serial = obj.get("serial").and_then(Value::as_str);
    let pid = obj.get("pid").and_then(Value::as_u64).map(|p| p as u32);
    let (target_url, _) = resolve_target_sim_url(core, sim_url, name, serial, pid)?;

    let mut body = if let Some(cfg) = obj.get("config") {
        cfg.clone()
    } else {
        let mut copy = obj.clone();
        copy.remove("sim_url");
        copy.remove("name");
        copy.remove("serial");
        copy.remove("pid");
        Value::Object(copy)
    };
    if let Some(map) = body.as_object_mut() {
        for int_key in ["exposure_us", "width", "height"] {
            if let Some(v) = map.get(int_key).and_then(Value::as_f64) {
                map.insert(int_key.to_owned(), json!(v.max(0.0).round() as u32));
            }
        }
    }

    let url = format!("{}/v1/sim/config", target_url.trim_end_matches('/'));
    let resp = core
        .sim_cams()
        .http
        .post(&url)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .body(body.to_string())
        .send()
        .await
        .map_err(|e| CallError(format!("POST {url} failed: {e}")))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(CallError(format!("sim config rejected ({status}): {text}")));
    }
    Ok(serde_json::from_str(&text).unwrap_or_else(|_| json!({ "ok": true })))
}

async fn set_pose_instance(core: &Core, arguments: Value) -> CallResult {
    #[derive(Deserialize)]
    struct PoseArgs {
        #[serde(default)]
        sim_url: Option<String>,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        serial: Option<String>,
        #[serde(default)]
        pid: Option<u32>,
        #[serde(default)]
        robot_pose: Option<Value>,
        #[serde(default)]
        camera_pose: Option<Value>,
    }
    let req: PoseArgs = args("sim_cam.set_pose", arguments)?;
    let (target_url, _) = resolve_target_sim_url(
        core,
        req.sim_url.as_deref(),
        req.name.as_deref(),
        req.serial.as_deref(),
        req.pid,
    )?;

    let mut body = serde_json::Map::new();
    if let Some(rp) = req.robot_pose {
        body.insert("robot_pose".into(), rp);
    }
    if let Some(cp) = req.camera_pose {
        body.insert("camera_pose".into(), cp);
    }

    let url = format!("{}/v1/sim/pose", target_url.trim_end_matches('/'));
    let resp = core
        .sim_cams()
        .http
        .post(&url)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .body(Value::Object(body).to_string())
        .send()
        .await
        .map_err(|e| CallError(format!("POST {url} failed: {e}")))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(CallError(format!("sim pose rejected ({status}): {text}")));
    }
    Ok(serde_json::from_str(&text).unwrap_or_else(|_| json!({ "ok": true })))
}

async fn push_frame_instance(core: &Core, arguments: Value) -> CallResult {
    #[derive(Deserialize)]
    struct FrameArgs {
        #[serde(default)]
        sim_url: Option<String>,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        serial: Option<String>,
        #[serde(default)]
        pid: Option<u32>,
        data_base64: String,
        #[serde(default = "default_content_type")]
        content_type: String,
        #[serde(default)]
        width: Option<u32>,
        #[serde(default)]
        height: Option<u32>,
        #[serde(default)]
        timestamp_ns: Option<u64>,
    }
    fn default_content_type() -> String {
        "image/jpeg".into()
    }
    let req: FrameArgs = args("sim_cam.push_frame", arguments)?;
    let (target_url, _) = resolve_target_sim_url(
        core,
        req.sim_url.as_deref(),
        req.name.as_deref(),
        req.serial.as_deref(),
        req.pid,
    )?;

    let raw_b64 = req
        .data_base64
        .split_once(',')
        .map_or(req.data_base64.as_str(), |(_, rest)| rest);
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(raw_b64)
        .map_err(|e| CallError(format!("invalid base64 frame data: {e}")))?;

    let url = format!("{}/v1/sim/frame", target_url.trim_end_matches('/'));
    let mut builder = core
        .sim_cams()
        .http
        .post(&url)
        .header(reqwest::header::CONTENT_TYPE, req.content_type)
        .timeout(Duration::from_millis(900));
    if let Some(w) = req.width {
        builder = builder.header("X-Frame-Width", w.to_string());
    }
    if let Some(h) = req.height {
        builder = builder.header("X-Frame-Height", h.to_string());
    }
    if let Some(ts) = req.timestamp_ns {
        builder = builder.header("X-Timestamp-Ns", ts.to_string());
    }
    let resp = builder
        .body(bytes)
        .send()
        .await
        .map_err(|e| CallError(format!("POST {url} failed: {e}")))?;
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().await.unwrap_or_default();
        return Err(CallError(format!("sim frame rejected ({status}): {text}")));
    }
    Ok(json!({ "ok": true }))
}

async fn stop_instance(core: &Core, arguments: Value) -> CallResult {
    #[derive(Deserialize)]
    struct StopArgs {
        #[serde(default)]
        sim_url: Option<String>,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        serial: Option<String>,
        #[serde(default)]
        pid: Option<u32>,
    }
    let req: StopArgs = args("sim_cam.stop", arguments)?;
    let (target_url, resolved_pid) = resolve_target_sim_url(
        core,
        req.sim_url.as_deref(),
        req.name.as_deref(),
        req.serial.as_deref(),
        req.pid,
    )?;

    let url = format!("{}/v1/sim/stop", target_url.trim_end_matches('/'));
    let stop_sent = core
        .sim_cams()
        .http
        .post(&url)
        .timeout(Duration::from_secs(2))
        .send()
        .await
        .is_ok();

    let reaped = if let Some(pid) = resolved_pid {
        core.sim_cams()
            .reap_owned(pid, Duration::from_secs(2))
            .await
    } else {
        false
    };

    core.scan_now();
    core.log().breadcrumb(&format!(
        "stopped helios-sim (pid {:?}, reaped={reaped})",
        resolved_pid
    ));

    Ok(json!({
        "stopped": true,
        "http_stop_sent": stop_sent,
        "reaped": reaped,
        "pid": resolved_pid,
    }))
}

fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

fn sha256_file(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex_encode(&hasher.finalize()))
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

fn unhex32(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(s.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    /// Wraps raw uncompressed bytes in a valid single-frame raw-block Zstandard stream
    /// (RFC 8878: magic + 1-byte FHD + 3-byte last raw block header + payload) for pure-Rust tests.
    fn zstd_raw_frame(data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(data.len() + 16);
        // Zstd magic number: 0xFD2FB528 little-endian
        out.extend_from_slice(&[0x28, 0xB5, 0x2F, 0xFD]);
        // Frame Header Descriptor: Single_Segment_Flag=1 (bit 5), FCS_Field_Size=0 (1-byte FCS if small, else use 2-byte)
        // Window_Descriptor = 0x50 => exponent 10 => window_size = 1 << (10 + 10) = 1 MiB.
        out.push(0x00);
        out.push(0x50);
        let max_block = 65536usize;
        let mut offset = 0usize;
        loop {
            let end = (offset + max_block).min(data.len());
            let chunk = &data[offset..end];
            let last = if end == data.len() { 1u32 } else { 0u32 };
            // Block_Header: bit 0 = Last_Block, bits 1..2 = Block_Type (0 = Raw_Block), bits 3..23 = Block_Size
            let hdr: u32 = last | ((chunk.len() as u32) << 3);
            out.extend_from_slice(&hdr.to_le_bytes()[..3]);
            out.extend_from_slice(chunk);
            offset = end;
            if offset == data.len() {
                break;
            }
        }
        out
    }

    fn build_signed_simbundle(
        seed: &[u8; 32],
        version: &str,
        tamper_payload: bool,
        tamper_sig: bool,
    ) -> (Vec<u8>, TrustedKey) {
        let manifest = format!(
            "[bundle]\nname = \"helios-sim\"\nversion = \"{version}\"\narch = \"x86_64\"\n"
        );
        // Build inner payload.tar with files.sha256 + bin/helios-sim
        let bin_bytes = b"#!/bin/sh\necho hi\n";
        let files_sha = format!("{}  bin/helios-sim\n", hex_encode(&sha256_bytes(bin_bytes)));
        let mut inner_tar = Vec::new();
        {
            let mut b = tar::Builder::new(&mut inner_tar);
            let mut h1 = tar::Header::new_ustar();
            h1.set_path("files.sha256").unwrap();
            h1.set_size(files_sha.len() as u64);
            h1.set_mode(0o444);
            h1.set_cksum();
            b.append(&h1, files_sha.as_bytes()).unwrap();

            let mut h2 = tar::Header::new_ustar();
            h2.set_path("bin/helios-sim").unwrap();
            h2.set_size(bin_bytes.len() as u64);
            h2.set_mode(0o755);
            h2.set_cksum();
            b.append(&h2, &bin_bytes[..]).unwrap();
            b.finish().unwrap();
        }
        let mut payload_zst = zstd_raw_frame(&inner_tar);
        let sums = format!(
            "{}  sim-bundle.toml\n{}  payload.tar.zst\n",
            hex_encode(&sha256_bytes(manifest.as_bytes())),
            hex_encode(&sha256_bytes(&payload_zst)),
        );
        if tamper_payload {
            let last = payload_zst.len() - 1;
            payload_zst[last] ^= 0xFF;
        }

        let signing = SigningKey::from_bytes(seed);
        let pub_bytes = signing.verifying_key().to_bytes();
        let trusted = TrustedKey {
            id: sha256_bytes(&pub_bytes),
            public: pub_bytes,
            label: "test-key".into(),
        };
        let msg = sim_bundle_signed_message("helios-sim", version, sums.as_bytes());
        let sig = signing.sign(&msg);
        let mut sig_rec = Vec::with_capacity(SIG_LEN);
        sig_rec.extend_from_slice(b"LMNSSIG1");
        sig_rec.extend_from_slice(&[1, 0, 0, 0]);
        sig_rec.extend_from_slice(&trusted.id);
        sig_rec.extend_from_slice(&sig.to_bytes());
        if tamper_sig {
            sig_rec[100] ^= 0x55;
        }

        let mut outer_tar = Vec::new();
        {
            let mut b = tar::Builder::new(&mut outer_tar);
            for (name, data) in [
                ("sim-bundle.toml", manifest.as_bytes()),
                ("payload.tar.zst", payload_zst.as_slice()),
                ("SHA256SUMS", sums.as_bytes()),
                ("sim.sig", sig_rec.as_slice()),
            ] {
                let mut h = tar::Header::new_ustar();
                h.set_path(name).unwrap();
                h.set_size(data.len() as u64);
                h.set_mode(0o644);
                h.set_cksum();
                b.append(&h, data).unwrap();
            }
            b.finish().unwrap();
        }
        (outer_tar, trusted)
    }

    #[test]
    fn valid_signed_simbundle_verifies_unpacks_and_sets_current() {
        let tmp = tempfile::tempdir().unwrap();
        let archive_path = tmp.path().join("helios-sim-0.1.0-x86_64.simbundle");
        let (bytes, key) = build_signed_simbundle(&[7u8; 32], "0.1.0", false, false);
        fs::write(&archive_path, bytes).unwrap();

        let dest = tmp.path().join("sim-bundles");
        let installed = verify_and_install_bundle(&archive_path, &dest, &[key]).unwrap();
        assert_eq!(installed.version, "0.1.0");
        assert!(installed.bundle_dir.join("bin/helios-sim").is_file());
        assert!(installed.bundle_dir.join("sim-bundle.toml").is_file());

        let (ver, resolved, _) = resolve_installed_bundle(&dest).unwrap();
        assert_eq!(ver, "0.1.0");
        assert_eq!(resolved, fs::canonicalize(&installed.bundle_dir).unwrap());
    }

    #[test]
    fn tampered_signature_and_tampered_payload_are_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = tmp.path().join("sim-bundles");

        // 1. Bad signature
        let bad_sig = tmp.path().join("bad-sig.simbundle");
        let (bytes, key) = build_signed_simbundle(&[9u8; 32], "0.2.0", false, true);
        fs::write(&bad_sig, bytes).unwrap();
        let err =
            verify_and_install_bundle(&bad_sig, &dest, std::slice::from_ref(&key)).unwrap_err();
        assert!(err.contains("verification failed"), "{err}");

        // 2. Untrusted key
        let ok_bundle = tmp.path().join("untrusted.simbundle");
        let (bytes2, _other_key) = build_signed_simbundle(&[11u8; 32], "0.2.0", false, false);
        fs::write(&ok_bundle, bytes2).unwrap();
        let err =
            verify_and_install_bundle(&ok_bundle, &dest, std::slice::from_ref(&key)).unwrap_err();
        assert!(err.contains("untrusted key"), "{err}");

        // 3. Tampered payload hash
        let bad_hash = tmp.path().join("bad-hash.simbundle");
        let (bytes3, key3) = build_signed_simbundle(&[13u8; 32], "0.2.0", true, false);
        fs::write(&bad_hash, bytes3).unwrap();
        let err = verify_and_install_bundle(&bad_hash, &dest, &[key3]).unwrap_err();
        assert!(err.contains("SHA-256 mismatch"), "{err}");
    }

    #[test]
    fn discovery_scan_keeps_live_pids_and_drops_dead_pids() {
        let tmp = tempfile::tempdir().unwrap();
        let live_pid = std::process::id();
        let live_json = json!({
            "name": "sim-front",
            "serial": "sim001",
            "pid": live_pid,
            "orion_addr": "orion+tcp://127.0.0.1:19200",
            "http_url": "http://127.0.0.1:15800",
            "sim_url": "http://127.0.0.1:15801",
            "config": { "scene": "frc2026" }
        });
        let dead_json = json!({
            "name": "sim-stale",
            "serial": "sim999",
            "pid": 999_999_999u32,
            "orion_addr": "orion+tcp://127.0.0.1:19201",
            "http_url": "http://127.0.0.1:15802",
            "sim_url": "http://127.0.0.1:15803",
            "config": {}
        });
        fs::write(tmp.path().join("sim-front.json"), live_json.to_string()).unwrap();
        fs::write(tmp.path().join("sim-stale.json"), dead_json.to_string()).unwrap();

        let entries = scan_discovery_dir(tmp.path());
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "sim-front");
        assert_eq!(entries[0].orion_addr, "orion+tcp://127.0.0.1:19200");
    }

    #[test]
    fn parse_github_release_simbundle_assets_filters_only_simbundles() {
        let payload = json!([
            {
                "tag_name": "v2026.1.0",
                "name": "HeliOS 2026.1.0",
                "published_at": "2026-12-16T00:00:00Z",
                "prerelease": false,
                "assets": [
                    {
                        "name": "helios-sim-2026.1.0-x86_64.simbundle",
                        "browser_download_url": "https://github.com/Prometheus-Dynamics/HeliOS/releases/download/v2026.1.0/helios-sim-2026.1.0-x86_64.simbundle",
                        "size": 19536384
                    },
                    {
                        "name": "helios-raze.img.zst",
                        "browser_download_url": "https://github.com/Prometheus-Dynamics/HeliOS/releases/download/v2026.1.0/helios-raze.img.zst",
                        "size": 120000000
                    }
                ]
            }
        ]);
        let got = parse_github_release_simbundle_assets("Prometheus-Dynamics/HeliOS", &payload);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0]["filename"], "helios-sim-2026.1.0-x86_64.simbundle");
        assert_eq!(got[0]["tag"], "v2026.1.0");
        assert_eq!(got[0]["size_bytes"], 19536384);
    }

    #[test]
    fn revert_to_builtin_restores_shipped_bundle_over_user_override() {
        let tmp = tempfile::tempdir().unwrap();
        let bundles_root = tmp.path().join("sim-bundles");
        let builtin_dir = tmp.path().join("builtin-sim");
        fs::create_dir_all(builtin_dir.join("bin")).unwrap();
        fs::write(
            builtin_dir.join("sim-bundle.toml"),
            "[bundle]\nname = \"helios-sim\"\nversion = \"2026.1.0-builtin\"\n",
        )
        .unwrap();
        fs::write(
            builtin_dir.join("bin").join(sim_binary_name()),
            b"#!/bin/sh\n",
        )
        .unwrap();

        // Install a user override into bundles_root.
        let (override_tar, key) =
            build_signed_simbundle(&[7u8; 32], "2026.2.0-override", false, false);
        let override_path = tmp.path().join("override.simbundle");
        fs::write(&override_path, &override_tar).unwrap();
        let installed = verify_and_install_bundle(&override_path, &bundles_root, &[key]).unwrap();
        assert_eq!(installed.version, "2026.2.0-override");

        let candidates = vec![builtin_dir.clone()];
        assert!(has_builtin_bundle_in(&candidates));
        let (restored_ver, restored_dir, _) =
            revert_to_builtin_in(&bundles_root, &candidates).unwrap();
        assert_eq!(restored_ver, "2026.1.0-builtin");
        assert_eq!(restored_dir, builtin_dir);
        assert!(resolve_installed_bundle(&bundles_root).is_none());
    }

    #[tokio::test]
    #[ignore = "requires local built helios-sim .simbundle artifact"]
    async fn real_signed_simbundle_install_spawn_discover_pose_and_stop() {
        let bundle = std::env::var("ATLAS_TEST_SIMBUNDLE").unwrap_or_else(|_| {
            "/mnt/nvme-wd/agy/target/helios/sim-release/helios-sim-2026.1.0-x86_64.simbundle"
                .to_owned()
        });
        assert!(
            Path::new(&bundle).is_file(),
            "missing test .simbundle at {bundle}"
        );

        let tmp = tempfile::tempdir().unwrap();
        let dirs = crate::paths::Dirs::under(tmp.path());
        let core = crate::Core::open(crate::Options::new(Some(dirs), crate::Mode::Real)).await;

        // 1. Install signed Gaia .simbundle
        let installed =
            crate::call::call(&core, "sim_cam.install_bundle", json!({ "path": bundle }))
                .await
                .expect("sim_cam.install_bundle must verify and install signed .simbundle");
        println!("INSTALL: {installed}");
        assert_eq!(installed["installed"], true);
        assert_eq!(installed["version"], "2026.1.0");

        // 2. Check bundle_status
        let status = crate::call::call(&core, "sim_cam.bundle_status", json!({}))
            .await
            .expect("sim_cam.bundle_status");
        println!("STATUS: {status}");
        assert_eq!(status["installed"], true);
        assert_eq!(status["version"], "2026.1.0");

        // 3. Spawn real helios-sim instance
        let spawned = crate::call::call(
            &core,
            "sim_cam.spawn",
            json!({
                "name": "atlas-verify-cam",
                "width": 640,
                "height": 400,
                "fps": 30,
                "hfov": 110.0,
                "lens": "fisheye",
                "scene": "frc2026",
                "motion": "static",
            }),
        )
        .await
        .expect("sim_cam.spawn must launch helios-sim and become ready");
        println!("SPAWNED: {spawned}");
        let pid = spawned["pid"].as_u64().expect("pid");
        let sim_url = spawned["sim_url"].as_str().expect("sim_url").to_owned();
        let orion_addr = spawned["orion_addr"]
            .as_str()
            .expect("orion_addr")
            .to_owned();
        assert!(!sim_url.is_empty());
        assert!(orion_addr.starts_with("orion+tcp://127.0.0.1:"));

        // 4. Verify LocalVirtualDiscovery discovers the spawned instance
        let discovered = discover_orion_addresses(Some(core.sim_cams()));
        println!("DISCOVERED_ADDRS: {discovered:?}");
        assert!(
            discovered.iter().any(|a| a.to_string() == orion_addr),
            "LocalVirtualDiscovery must return {orion_addr}, got {discovered:?}"
        );

        // 5. Verify sim_cam.list sees the live online instance
        let listed = crate::call::call(&core, "sim_cam.list", json!({}))
            .await
            .expect("sim_cam.list");
        println!("LIST: {listed}");
        let arr = listed["instances"].as_array().expect("instances array");
        let mine = arr
            .iter()
            .find(|v| v["pid"].as_u64() == Some(pid))
            .expect("spawned instance in sim_cam.list");
        assert_eq!(mine["online"], true);

        // 6. Verify sim_cam.set_pose and sim_cam.configure
        let posed = crate::call::call(
            &core,
            "sim_cam.set_pose",
            json!({
                "sim_url": sim_url,
                "robot_pose": [3.0, 2.0, 0.0, 0.0, 0.0, 15.0],
            }),
        )
        .await
        .expect("sim_cam.set_pose");
        println!("POSE: {posed}");

        let configured = crate::call::call(
            &core,
            "sim_cam.configure",
            json!({
                "sim_url": sim_url,
                "exposure_us": 2200,
                "gain_db": 3.0,
            }),
        )
        .await
        .expect("sim_cam.configure");
        println!("CONFIGURE: {configured}");

        // 7. Cleanly stop and reap
        let stopped = crate::call::call(
            &core,
            "sim_cam.stop",
            json!({ "pid": pid, "sim_url": sim_url }),
        )
        .await
        .expect("sim_cam.stop");
        println!("STOPPED: {stopped}");
        assert_eq!(stopped["stopped"], true);

        // Confirm process is gone from sim_cam.list
        tokio::time::sleep(Duration::from_millis(300)).await;
        let after = crate::call::call(&core, "sim_cam.list", json!({}))
            .await
            .expect("sim_cam.list after stop");
        let remaining = after["instances"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["pid"].as_u64() == Some(pid));
        assert!(!remaining, "stopped instance must be reaped and gone");
    }
}
