//! Atlas self-update: checks either an explicitly configured signed release feed
//! (`atlas-release`'s `app_update`) or, by default, GitHub Releases for
//! `Prometheus-Dynamics/Atlas-Hardware-Manager` (overrideable via `settings.update_repo` or
//! `ATLAS_UPDATE_REPO`).
//!
//! - **Signed feed priority:** If `settings.update_feed`, `ATLAS_UPDATE_FEED`, or a test feed
//!   (`set_feed`) is set, Atlas uses the signed `atlas-release` manifest path (enforcing trusted
//!   key signatures and manifest SHA-256 regardless of the security switch).
//! - **Default GitHub Releases source:** Otherwise Atlas checks GitHub Releases for the active
//!   channel (`stable`, `beta`, `dev`), matches the native installer asset for this OS/arch and
//!   install method (`rpm`, `deb`, `AppImage`, `dmg`, `msi`, `nsis`, or inferred package type for
//!   source builds), downloads with live progress into Atlas's update cache, verifies `SHA256SUMS.txt`
//!   when present, and runs a guided native install (`pkexec dnf`/`apt-get` on Linux packages,
//!   atomic replacement for AppImage, native installer on macOS/Windows) followed by Restart Atlas.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use atlas_driver::DriverError;
use atlas_jobs::{Backoff, DeviceClaim, JobId, JobKind};
use atlas_release::{
    AppQuery, AppUpdate, Fetch, InstallKind, ReleaseError, VerifiedInstaller, check_app_update,
    download_app_update, version_cmp,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::AsyncWriteExt;
use tokio::sync::Notify;

use crate::call::{CallError, CallResult};
use crate::core::{Core, Mode, now_ms};

/// The topic the Settings page reads.
pub const TOPIC: &str = "update";
/// The job kind of an installer download.
pub const KIND: &str = "app-update";
const STEP: &str = "download";
/// The wait between tries of a feed that does not answer: doubled from the first to the cap.
pub const RETRY: Backoff = Backoff {
    first: Duration::from_secs(1),
    cap: Duration::from_secs(5),
};
/// Default GitHub repository for Atlas Hardware Manager self-updates.
pub const DEFAULT_GITHUB_REPO: &str = "Prometheus-Dynamics/Atlas-Hardware-Manager";
/// The signed feed a build was given, if any.
const BUILT_IN_FEED: Option<&str> = option_env!("ATLAS_UPDATE_FEED");
/// Optional build-time GitHub `owner/repo` override.
const BUILT_IN_REPO: Option<&str> = option_env!("ATLAS_UPDATE_REPO");

/// Where the update is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Phase {
    /// Nothing asked yet, or the last check found nothing.
    #[default]
    Idle,
    Checking,
    /// The feed did not answer; it is asked again after a wait.
    Retrying,
    /// The feed answered with something Atlas refuses.
    Refused,
    Available,
    Downloading,
    /// The download failed its check, or cannot go on.
    Failed,
    /// The installer is on this computer and checked.
    Ready,
    /// Handed to the system's installer, upgraded via pkexec, or (an AppImage) replaced.
    Applied,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct GitHubOffer {
    version: String,
    asset_name: String,
    download_url: String,
    size: u64,
    expected_sha256: Option<String>,
    notes: String,
    release_url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Offer {
    Signed(AppUpdate),
    GitHub(GitHubOffer),
}

impl Offer {
    fn version(&self) -> &str {
        match self {
            Self::Signed(u) => &u.version,
            Self::GitHub(g) => &g.version,
        }
    }

    fn size(&self) -> u64 {
        match self {
            Self::Signed(u) => u.size,
            Self::GitHub(g) => g.size,
        }
    }

    fn asset_name(&self) -> Option<String> {
        match self {
            Self::Signed(u) => u
                .url
                .rsplit('/')
                .next()
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            Self::GitHub(g) => Some(g.asset_name.clone()),
        }
    }

    fn notes(&self) -> Option<String> {
        match self {
            Self::Signed(_) => None,
            Self::GitHub(g) if !g.notes.trim().is_empty() => Some(g.notes.clone()),
            Self::GitHub(_) => None,
        }
    }

    fn release_url(&self) -> Option<String> {
        match self {
            Self::Signed(_) => None,
            Self::GitHub(g) => g.release_url.clone(),
        }
    }
}

#[derive(Clone, Debug, Default)]
struct State {
    phase: Phase,
    /// Counts checks, so a stopped or replaced check's late answer is dropped.
    generation: u64,
    checked_ms: Option<u64>,
    /// The last check found nothing newer.
    up_to_date: bool,
    offer: Option<Offer>,
    error: Option<String>,
    retry_at_ms: Option<u64>,
    attempt: u32,
    downloaded: u64,
    job: Option<JobId>,
    installer: Option<VerifiedInstaller>,
    /// Whether the downloaded file's SHA-256 was matched against a signed manifest or SHA256SUMS.txt.
    sha256_verified: bool,
    /// What applying did, in words.
    applied: Option<String>,
}

/// How this copy was installed, and what an AppImage's own file is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Install {
    pub kind: InstallKind,
    pub app_image: Option<PathBuf>,
}

impl Install {
    /// How the running program was installed.
    #[must_use]
    pub fn of_this_program() -> Self {
        let app_image = std::env::var_os("APPIMAGE")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from);
        let kind = std::env::current_exe()
            .map(|exe| install_kind(&exe, app_image.is_some()))
            .unwrap_or(InstallKind::Source);
        Self { kind, app_image }
    }
}

/// How the program at `exe` was installed.
#[must_use]
pub fn install_kind(exe: &Path, app_image: bool) -> InstallKind {
    if app_image {
        return InstallKind::AppImage;
    }
    let dir = exe.parent().unwrap_or(exe);
    if cfg!(target_os = "windows") {
        return if dir.join("uninstall.exe").exists() {
            InstallKind::Nsis
        } else if dir
            .components()
            .any(|part| part.as_os_str() == "Program Files")
        {
            InstallKind::Msi
        } else {
            InstallKind::Source
        };
    }
    if cfg!(target_os = "macos") {
        return if dir.ends_with("Contents/MacOS") {
            InstallKind::Dmg
        } else {
            InstallKind::Source
        };
    }
    let marker = dir
        .parent()
        .map(|prefix| prefix.join("lib/atlas-hardware-manager/install-kind"));
    match marker
        .and_then(|path| std::fs::read_to_string(path).ok())
        .as_deref()
        .map(str::trim)
    {
        Some("deb") => InstallKind::Deb,
        Some("rpm") => InstallKind::Rpm,
        _ => InstallKind::Source,
    }
}

/// One GitHub release record returned by `/repos/{owner}/{repo}/releases`.
#[derive(Clone, Debug, Deserialize)]
pub struct GitHubRelease {
    pub tag_name: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub html_url: Option<String>,
    #[serde(default)]
    pub assets: Vec<GitHubAsset>,
}

/// One downloadable asset attached to a GitHub release.
#[derive(Clone, Debug, Deserialize)]
pub struct GitHubAsset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
}

/// Whether `release` qualifies for `channel` (`stable`, `beta`, `dev`).
#[must_use]
pub fn release_matches_channel(release: &GitHubRelease, channel: &str) -> bool {
    if release.draft {
        return false;
    }
    match channel.trim().to_ascii_lowercase().as_str() {
        "stable" => !release.prerelease,
        "beta" => {
            if !release.prerelease {
                return true;
            }
            let tag = release.tag_name.to_ascii_lowercase();
            let name = release.name.as_deref().unwrap_or("").to_ascii_lowercase();
            tag.contains("beta")
                || tag.contains("rc")
                || name.contains("beta")
                || name.contains("rc")
        }
        _ => true,
    }
}

/// Strips a leading `v`/`V` from a release tag for version comparison.
#[must_use]
pub fn clean_tag_version(tag: &str) -> &str {
    let trimmed = tag.trim();
    trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed)
}

/// Whether `candidate` is strictly newer than `current`.
#[must_use]
pub fn is_newer_version(candidate: &str, current: &str) -> bool {
    version_cmp(clean_tag_version(candidate), clean_tag_version(current)) == Ordering::Greater
}

/// Preferred installer kinds when running from a source/dev build on Linux.
#[must_use]
pub fn preferred_source_kinds(has_rpm: bool, has_deb: bool) -> Vec<InstallKind> {
    if cfg!(target_os = "macos") {
        return vec![InstallKind::Dmg];
    }
    if cfg!(target_os = "windows") {
        return vec![InstallKind::Msi, InstallKind::Nsis];
    }
    let mut order = Vec::with_capacity(3);
    if has_rpm {
        order.push(InstallKind::Rpm);
    }
    if has_deb {
        order.push(InstallKind::Deb);
    }
    order.push(InstallKind::AppImage);
    if !has_rpm {
        order.push(InstallKind::Rpm);
    }
    if !has_deb {
        order.push(InstallKind::Deb);
    }
    order
}

fn asset_matches_kind(kind: InstallKind, name: &str, arch: &str) -> bool {
    if kind.matches(name, arch) {
        return true;
    }
    if kind == InstallKind::Nsis {
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".exe") && !lower.contains("uninstall") {
            let arches: &[&str] = match arch {
                "x86_64" => &["x86_64", "amd64", "x64"],
                "aarch64" => &["aarch64", "arm64"],
                other => return lower.contains(other),
            };
            let other_arch = ["x86_64", "amd64", "x64", "aarch64", "arm64"]
                .iter()
                .any(|a| lower.contains(a) && !arches.contains(a));
            return arches.iter().any(|a| lower.contains(a)) || !other_arch;
        }
    }
    false
}

/// Picks the best matching installer asset from `assets` for `(kind, arch)`.
#[must_use]
pub fn match_github_asset<'a>(
    assets: &'a [GitHubAsset],
    kind: InstallKind,
    arch: &str,
    has_rpm: bool,
    has_deb: bool,
) -> Option<&'a GitHubAsset> {
    if kind != InstallKind::Source {
        return assets
            .iter()
            .find(|asset| asset_matches_kind(kind, &asset.name, arch));
    }
    for candidate_kind in preferred_source_kinds(has_rpm, has_deb) {
        if let Some(found) = assets
            .iter()
            .find(|asset| asset_matches_kind(candidate_kind, &asset.name, arch))
        {
            return Some(found);
        }
    }
    None
}

/// Selects the newest matching release and installer asset from a GitHub releases list.
#[must_use]
pub fn select_github_release<'a>(
    releases: &'a [GitHubRelease],
    channel: &str,
    current_version: &str,
    kind: InstallKind,
    arch: &str,
    has_rpm: bool,
    has_deb: bool,
) -> Option<(&'a GitHubRelease, &'a GitHubAsset)> {
    let mut best: Option<(&'a GitHubRelease, &'a GitHubAsset)> = None;
    for release in releases {
        if !release_matches_channel(release, channel) {
            continue;
        }
        if !is_newer_version(&release.tag_name, current_version) {
            continue;
        }
        let Some(asset) = match_github_asset(&release.assets, kind, arch, has_rpm, has_deb) else {
            continue;
        };
        let replace = match best {
            None => true,
            Some((prev, _)) => {
                version_cmp(
                    clean_tag_version(&release.tag_name),
                    clean_tag_version(&prev.tag_name),
                ) == Ordering::Greater
            }
        };
        if replace {
            best = Some((release, asset));
        }
    }
    best
}

/// Parses a standard `SHA256SUMS.txt` file (`<64-hex>  [*][path/]<filename>`) for `asset_name`.
#[must_use]
pub fn parse_sha256sums(contents: &str, asset_name: &str) -> Option<String> {
    let target = asset_name.trim();
    for raw_line in contents.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(file_raw) = parts.next() else {
            continue;
        };
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let file = file_raw.trim_start_matches('*');
        let base = file.rsplit(['/', '\\']).next().unwrap_or(file);
        if base == target {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn command_exists(program: &str) -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path_var).any(|dir| dir.join(program).is_file())
}

fn format_release_notes(body: Option<&str>) -> String {
    let raw = body.unwrap_or("").trim();
    if raw.is_empty() {
        return String::new();
    }
    let mut lines = Vec::new();
    for line in raw.lines().take(18) {
        lines.push(line.trim_end());
    }
    let joined = lines.join("\n");
    if raw.lines().count() > 18 {
        format!("{joined}\n…")
    } else {
        joined
    }
}

struct Shared {
    state: Mutex<State>,
    dirty: Notify,
    fetch: Arc<dyn Fetch>,
    install: Mutex<Install>,
    /// A signed feed set while running (the simulated world's). It wins over settings and GitHub.
    feed: Mutex<Option<String>>,
    /// Where installers are kept.
    dir: PathBuf,
    /// The waits between tries of a feed that does not answer.
    retry: Backoff,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

/// The app's self-update state. Held by the core.
#[derive(Clone)]
pub struct Updates {
    shared: Arc<Shared>,
}

impl std::fmt::Debug for Updates {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Updates").finish_non_exhaustive()
    }
}

/// A fetcher for a build that could not make its HTTP client: every request says why.
struct NoNetwork(String);

#[async_trait]
impl Fetch for NoNetwork {
    async fn get(&self, _url: &str, _offset: u64) -> Result<atlas_release::Reply, String> {
        Err(self.0.clone())
    }
}

async fn download_github_offer(
    shared: &Shared,
    offer: &GitHubOffer,
) -> Result<(VerifiedInstaller, bool), String> {
    tokio::fs::create_dir_all(&shared.dir)
        .await
        .map_err(|e| format!("could not create update folder: {e}"))?;
    let safe_name = offer
        .asset_name
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("atlas-update.bin");
    let final_path = shared.dir.join(safe_name);
    let part_path = shared.dir.join(format!("{safe_name}.part"));

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(600))
        .user_agent(format!("Atlas-Hardware-Manager/{}", crate::VERSION))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;
    let mut resp = client
        .get(&offer.download_url)
        .send()
        .await
        .map_err(|e| format!("download failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "GitHub returned HTTP {} while downloading {safe_name}",
            resp.status().as_u16()
        ));
    }

    let mut file = tokio::fs::File::create(&part_path)
        .await
        .map_err(|e| format!("could not write {}: {e}", part_path.display()))?;
    let mut downloaded: u64 = 0;
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("download interrupted: {e}"))?
    {
        if lock(&shared.state).phase != Phase::Downloading {
            drop(file);
            return Err("download cancelled".to_owned());
        }
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("could not write downloaded bytes: {e}"))?;
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        lock(&shared.state).downloaded = downloaded;
        shared.dirty.notify_one();
    }
    file.flush()
        .await
        .map_err(|e| format!("could not flush downloaded file: {e}"))?;
    drop(file);

    let actual_sha = atlas_release::sha256_file(&part_path)
        .await
        .map_err(|e| format!("could not hash downloaded file: {e}"))?;

    let verified = if let Some(expected) = &offer.expected_sha256 {
        if actual_sha.eq_ignore_ascii_case(expected) {
            true
        } else {
            let _ = tokio::fs::remove_file(&part_path).await;
            return Err(format!(
                "SHA-256 mismatch for {safe_name} (expected {}, got {actual_sha})",
                expected
            ));
        }
    } else {
        false
    };

    tokio::fs::rename(&part_path, &final_path)
        .await
        .map_err(|e| format!("could not finalize {}: {e}", final_path.display()))?;

    Ok((
        VerifiedInstaller {
            path: final_path,
            size: downloaded,
            sha256: actual_sha,
        },
        verified,
    ))
}

struct DownloadKind(Arc<Shared>);

#[async_trait]
impl JobKind for DownloadKind {
    fn name(&self) -> &str {
        KIND
    }

    fn resumable(&self) -> bool {
        false
    }

    async fn run_step(&self, _claim: &DeviceClaim, _step: &str) -> Result<(), DriverError> {
        let shared = &self.0;
        let offer = lock(&shared.state).offer.clone().ok_or_else(|| {
            DriverError::Incompatible("there is no update to download any more".into())
        })?;
        match &offer {
            Offer::Signed(update) => {
                let progress = |progress: atlas_release::DownloadProgress| {
                    lock(&shared.state).downloaded = progress.downloaded;
                    shared.dirty.notify_one();
                };
                let result =
                    download_app_update(shared.fetch.as_ref(), update, &shared.dir, &progress)
                        .await;
                let mut state = lock(&shared.state);
                if state.phase != Phase::Downloading || state.offer.as_ref() != Some(&offer) {
                    return Ok(());
                }
                let outcome = match result {
                    Ok(installer) => {
                        state.phase = Phase::Ready;
                        state.installer = Some(installer);
                        state.sha256_verified = true;
                        Ok(())
                    }
                    Err(error @ ReleaseError::Io { .. }) => {
                        state.error = Some(error.to_string());
                        Err(DriverError::Other(error.to_string()))
                    }
                    Err(error) => {
                        state.phase = Phase::Failed;
                        state.error = Some(error.to_string());
                        state.job = None;
                        Err(DriverError::Incompatible(error.to_string()))
                    }
                };
                drop(state);
                shared.dirty.notify_one();
                outcome
            }
            Offer::GitHub(gh_offer) => {
                let result = download_github_offer(shared, gh_offer).await;
                let mut state = lock(&shared.state);
                if state.phase != Phase::Downloading || state.offer.as_ref() != Some(&offer) {
                    return Ok(());
                }
                let outcome = match result {
                    Ok((installer, verified)) => {
                        state.phase = Phase::Ready;
                        state.installer = Some(installer);
                        state.sha256_verified = verified;
                        state.job = None;
                        Ok(())
                    }
                    Err(message) => {
                        state.phase = Phase::Failed;
                        state.error = Some(message.clone());
                        state.job = None;
                        Err(DriverError::Incompatible(message))
                    }
                };
                drop(state);
                shared.dirty.notify_one();
                outcome
            }
        }
    }
}

/// One snapshot of the app self-update state sent to Settings.
#[derive(Serialize)]
struct View {
    /// Always true: either a signed release feed or GitHub Releases is available.
    source: bool,
    /// `signed-feed` when an explicit signed feed is configured, else `github`.
    source_kind: &'static str,
    /// Target GitHub `owner/repo` (used when `source_kind == "github"`).
    repo: String,
    kind: InstallKind,
    phase: Phase,
    /// Human-readable status line.
    words: String,
    /// `faint`, `ok`, `acc` or `err`.
    tone: &'static str,
    checked_ms: Option<u64>,
    version: Option<String>,
    asset_name: Option<String>,
    notes: Option<String>,
    release_url: Option<String>,
    size: Option<u64>,
    downloaded: u64,
    retry_at_ms: Option<u64>,
    /// What the apply button says, when there is one.
    apply: Option<&'static str>,
    installer: Option<String>,
    sha256: Option<String>,
    sha256_verified: bool,
    can_restart: bool,
}

impl Updates {
    #[must_use]
    pub fn new(fetch: Option<Arc<dyn Fetch>>, data_dir: Option<&Path>, retry: Backoff) -> Self {
        let fetch = fetch.unwrap_or_else(|| match atlas_release::HttpFetcher::new() {
            Ok(fetcher) => Arc::new(fetcher),
            Err(error) => Arc::new(NoNetwork(error)),
        });
        let dir = data_dir.map_or_else(
            || std::env::temp_dir().join(format!("atlas-updates-{}", std::process::id())),
            |dir| dir.join("updates"),
        );
        Self {
            shared: Arc::new(Shared {
                state: Mutex::new(State::default()),
                dirty: Notify::new(),
                fetch,
                install: Mutex::new(Install::of_this_program()),
                feed: Mutex::new(None),
                dir,
                retry,
            }),
        }
    }

    /// The job kind the core registers.
    #[must_use]
    pub fn kind(&self) -> Arc<dyn JobKind> {
        Arc::new(DownloadKind(Arc::clone(&self.shared)))
    }

    /// Wakes `follow()` to republish the `update` topic (e.g. when settings or restarter change).
    pub fn notify_dirty(&self) {
        self.shared.dirty.notify_one();
    }

    /// Sets an explicit signed feed for this run. `None` goes back to settings / GitHub Releases.
    pub fn set_feed(&self, feed: Option<String>) {
        *lock(&self.shared.feed) = feed;
        self.shared.dirty.notify_one();
    }

    /// Says how this copy was installed, where the program cannot tell (a test).
    pub fn set_install(&self, install: Install) {
        *lock(&self.shared.install) = install;
        self.shared.dirty.notify_one();
    }

    fn feed(&self, core: &Core) -> Option<String> {
        lock(&self.shared.feed)
            .clone()
            .or_else(|| Some(core.settings().update_feed).filter(|feed| !feed.is_empty()))
            .or_else(|| BUILT_IN_FEED.map(str::to_owned))
            .filter(|feed| !feed.is_empty())
    }

    fn repo(&self, core: &Core) -> String {
        let configured = core.settings().update_repo;
        if !configured.trim().is_empty() {
            return configured;
        }
        if let Some(built_in) = BUILT_IN_REPO.filter(|r| !r.trim().is_empty()) {
            return built_in.trim().to_owned();
        }
        DEFAULT_GITHUB_REPO.to_owned()
    }

    fn view(&self, core: &Core) -> View {
        let state = lock(&self.shared.state).clone();
        let kind = lock(&self.shared.install).kind;
        let has_feed = self.feed(core).is_some();
        let source_kind = if has_feed { "signed-feed" } else { "github" };
        let repo = self.repo(core);
        let version = state.offer.as_ref().map(|o| o.version().to_owned());
        let named = version.clone().unwrap_or_default();
        let (words, tone) = match state.phase {
            Phase::Idle if state.up_to_date => ("Up to date".to_owned(), "ok"),
            Phase::Idle => (String::new(), "faint"),
            Phase::Checking => ("Checking for updates…".to_owned(), "faint"),
            Phase::Retrying => (
                format!(
                    "Update source did not answer (try {}): {}",
                    state.attempt,
                    state.error.clone().unwrap_or_default()
                ),
                "err",
            ),
            Phase::Refused | Phase::Failed => (state.error.clone().unwrap_or_default(), "err"),
            Phase::Available => (format!("{named} is available"), "acc"),
            Phase::Downloading => (format!("Downloading {named}…"), "acc"),
            Phase::Ready => (
                if state.sha256_verified {
                    format!("{named} is downloaded and SHA-256 verified")
                } else {
                    format!("{named} is downloaded and ready to install")
                },
                "ok",
            ),
            Phase::Applied => (state.applied.clone().unwrap_or_default(), "ok"),
        };
        let apply = (state.phase == Phase::Ready).then_some(match kind {
            InstallKind::AppImage => "Replace this AppImage",
            InstallKind::Rpm => "Install RPM update",
            InstallKind::Deb => "Install DEB update",
            InstallKind::Source => "Install package",
            _ => "Open installer",
        });
        View {
            source: true,
            source_kind,
            repo,
            kind,
            phase: state.phase,
            words,
            tone,
            checked_ms: state.checked_ms,
            version,
            asset_name: state.offer.as_ref().and_then(Offer::asset_name),
            notes: state.offer.as_ref().and_then(Offer::notes),
            release_url: state.offer.as_ref().and_then(Offer::release_url),
            size: state.offer.as_ref().map(Offer::size),
            downloaded: state.downloaded,
            retry_at_ms: state.retry_at_ms,
            apply,
            installer: state
                .installer
                .as_ref()
                .map(|installer| installer.path.display().to_string()),
            sha256: state.installer.as_ref().map(|i| i.sha256.clone()),
            sha256_verified: state.sha256_verified,
            can_restart: core.can_restart(),
        }
    }

    /// Publishes the topic whenever the state changes. In Real mode (or when a signed feed is set),
    /// checks once in the background when the app opens.
    pub async fn follow(self, core: Core) {
        let publish = |updates: &Self| {
            if let Ok(data) = serde_json::to_value(updates.view(&core)) {
                core.publish(TOPIC, data);
            }
        };
        publish(&self);
        if *core.mode() == Mode::Real || self.feed(&core).is_some() {
            let _ = self.check(&core);
        }
        loop {
            self.shared.dirty.notified().await;
            publish(&self);
        }
    }

    /// Starts a check in the background (signed feed if configured, else GitHub Releases).
    pub fn check(&self, core: &Core) -> Result<(), CallError> {
        let feed = self.feed(core);
        let repo = self.repo(core);
        let generation = {
            let mut state = lock(&self.shared.state);
            if state.phase == Phase::Downloading {
                return Err("An update is being downloaded.".into());
            }
            *state = State {
                generation: state.generation + 1,
                checked_ms: state.checked_ms,
                phase: Phase::Checking,
                ..State::default()
            };
            state.generation
        };
        self.shared.dirty.notify_one();
        let shared = Arc::clone(&self.shared);
        let channel = core.settings().channel;
        let kind = lock(&shared.install).kind;
        let log = core.log().clone();

        if let Some(feed_url) = feed {
            let keys = core.trust().keyring().manifest_keys(channel != "dev");
            tokio::spawn(async move {
                let mut wait = shared.retry.first;
                loop {
                    let query = AppQuery {
                        feed_url: &feed_url,
                        channel: &channel,
                        current: crate::VERSION,
                        kind,
                        arch: std::env::consts::ARCH,
                    };
                    let answer = check_app_update(shared.fetch.as_ref(), &keys, query).await;
                    {
                        let mut state = lock(&shared.state);
                        if state.generation != generation {
                            return;
                        }
                        let again = match answer {
                            Ok(found) => {
                                state.checked_ms = Some(now_ms());
                                state.error = None;
                                state.retry_at_ms = None;
                                state.up_to_date = found.is_none();
                                state.phase = if found.is_some() {
                                    Phase::Available
                                } else {
                                    Phase::Idle
                                };
                                state.offer = found.map(Offer::Signed);
                                false
                            }
                            Err(error @ ReleaseError::Download { .. }) => {
                                state.phase = Phase::Retrying;
                                state.attempt += 1;
                                state.error = Some(match &error {
                                    ReleaseError::Download { message, .. } => message.clone(),
                                    other => other.to_string(),
                                });
                                state.retry_at_ms = Some(
                                    now_ms() + u64::try_from(wait.as_millis()).unwrap_or(u64::MAX),
                                );
                                if state.attempt == 1 {
                                    log.failed_call("update.check", &feed_url, &error.to_string());
                                }
                                true
                            }
                            Err(error) => {
                                state.checked_ms = Some(now_ms());
                                state.phase = Phase::Refused;
                                state.error = Some(error.to_string());
                                log.failed_call("update.check", &feed_url, &error.to_string());
                                false
                            }
                        };
                        drop(state);
                        shared.dirty.notify_one();
                        if !again {
                            return;
                        }
                    }
                    tokio::time::sleep(wait).await;
                    wait = (wait * 2).min(shared.retry.cap);
                    if lock(&shared.state).generation != generation {
                        return;
                    }
                }
            });
            return Ok(());
        }

        // Default path: check GitHub Releases for `repo`.
        let is_sim = *core.mode() == Mode::Sim;
        tokio::spawn(async move {
            if is_sim {
                // Offline/deterministic simulated GitHub check when no `sim.feed` is mounted.
                let mut state = lock(&shared.state);
                if state.generation != generation {
                    return;
                }
                state.checked_ms = Some(now_ms());
                state.up_to_date = true;
                state.error = None;
                state.phase = Phase::Idle;
                state.offer = None;
                drop(state);
                shared.dirty.notify_one();
                return;
            }
            let result = check_github_releases(&repo, &channel, kind).await;
            let mut state = lock(&shared.state);
            if state.generation != generation {
                return;
            }
            state.checked_ms = Some(now_ms());
            match result {
                Ok(Some(offer)) => {
                    state.error = None;
                    state.retry_at_ms = None;
                    state.up_to_date = false;
                    state.phase = Phase::Available;
                    state.offer = Some(Offer::GitHub(offer));
                }
                Ok(None) => {
                    state.error = None;
                    state.retry_at_ms = None;
                    state.up_to_date = true;
                    state.phase = Phase::Idle;
                    state.offer = None;
                }
                Err(message) => {
                    state.phase = Phase::Failed;
                    state.error = Some(message.clone());
                    log.failed_call("update.check", &repo, &message);
                }
            }
            drop(state);
            shared.dirty.notify_one();
        });
        Ok(())
    }

    /// The manual off: stops asking the feed. Nothing is asked again until the person checks.
    pub fn stop(&self) {
        let mut state = lock(&self.shared.state);
        if matches!(state.phase, Phase::Checking | Phase::Retrying) {
            *state = State {
                generation: state.generation + 1,
                checked_ms: state.checked_ms,
                ..State::default()
            };
        }
        drop(state);
        self.shared.dirty.notify_one();
    }

    /// Starts downloading the offered installer, as a job.
    pub async fn download(&self, core: &Core) -> Result<(), CallError> {
        {
            let mut state = lock(&self.shared.state);
            if !matches!(state.phase, Phase::Available | Phase::Failed) || state.offer.is_none() {
                return Err("There is no update to download.".into());
            }
            state.phase = Phase::Downloading;
            state.error = None;
            state.downloaded = 0;
        }
        self.shared.dirty.notify_one();
        match core
            .jobs()
            .submit(KIND, DeviceClaim::none(), vec![STEP.to_owned()])
            .await
        {
            Ok(job) => {
                lock(&self.shared.state).job = Some(job);
                Ok(())
            }
            Err(error) => {
                let mut state = lock(&self.shared.state);
                state.phase = Phase::Available;
                drop(state);
                self.shared.dirty.notify_one();
                Err(CallError(error.to_string()))
            }
        }
    }

    /// Stops the download. What arrived stays in its partial file and is used next time.
    pub fn cancel(&self, core: &Core) {
        let job = {
            let mut state = lock(&self.shared.state);
            if state.phase != Phase::Downloading {
                return;
            }
            state.phase = Phase::Available;
            state.job.take()
        };
        if let Some(job) = job {
            core.jobs().cancel(job);
        }
        self.shared.dirty.notify_one();
    }

    /// Applies the downloaded installer via the native upgrade path for the running install kind.
    /// Re-hashes the file first so it is used only if unchanged since verification.
    pub async fn apply(&self, core: &Core) -> Result<(), CallError> {
        let (installer, version) = {
            let state = lock(&self.shared.state);
            match (&state.installer, &state.offer, state.phase) {
                (Some(installer), Some(offer), Phase::Ready) => {
                    (installer.clone(), offer.version().to_owned())
                }
                _ => return Err("There is no downloaded update.".into()),
            }
        };
        let again = atlas_release::sha256_file(&installer.path)
            .await
            .map_err(|error| CallError(error.to_string()))?;
        if again != installer.sha256 {
            let mut state = lock(&self.shared.state);
            state.phase = Phase::Failed;
            state.installer = None;
            state.error = Some("the downloaded file changed after it was checked".into());
            drop(state);
            self.shared.dirty.notify_one();
            return Err(
                "The downloaded file changed after it was checked. Download it again.".into(),
            );
        }
        let install = lock(&self.shared.install).clone();
        let path_lower = installer
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let effective_kind = if install.kind == InstallKind::Source {
            if path_lower.ends_with(".rpm") {
                InstallKind::Rpm
            } else if path_lower.ends_with(".deb") {
                InstallKind::Deb
            } else if path_lower.ends_with(".dmg") {
                InstallKind::Dmg
            } else if path_lower.ends_with(".msi") {
                InstallKind::Msi
            } else if path_lower.ends_with(".exe") {
                InstallKind::Nsis
            } else {
                InstallKind::Source
            }
        } else {
            install.kind
        };

        let is_sim = *core.mode() == Mode::Sim;
        let said = match effective_kind {
            InstallKind::AppImage => {
                let target = install
                    .app_image
                    .ok_or_else(|| CallError::from("This AppImage's own file is not known."))?;
                let from = installer.path.clone();
                let to = target.clone();
                tokio::task::spawn_blocking(move || replace_file(&from, &to))
                    .await
                    .map_err(|error| CallError(error.to_string()))?
                    .map_err(|error| {
                        CallError(format!(
                            "{} could not be replaced: {error}",
                            target.display()
                        ))
                    })?;
                format!("Replaced with {version} — restart Atlas to run the new version.")
            }
            InstallKind::Rpm if !is_sim => {
                apply_linux_package(core, &installer.path, &version, true).await?
            }
            InstallKind::Deb if !is_sim => {
                apply_linux_package(core, &installer.path, &version, false).await?
            }
            InstallKind::Source => {
                let folder = installer.path.parent().unwrap_or(&installer.path);
                core.opener()
                    .open(&folder.display().to_string())
                    .map_err(CallError)?;
                return Ok(());
            }
            _ => {
                core.opener()
                    .open(&installer.path.display().to_string())
                    .map_err(CallError)?;
                format!("{version}: handed to the system's installer")
            }
        };
        core.log().breadcrumb(&format!("update applied: {said}"));
        let mut state = lock(&self.shared.state);
        state.phase = Phase::Applied;
        state.applied = Some(said);
        drop(state);
        self.shared.dirty.notify_one();
        Ok(())
    }
}

async fn check_github_releases(
    repo: &str,
    channel: &str,
    kind: InstallKind,
) -> Result<Option<GitHubOffer>, String> {
    let url = format!("https://api.github.com/repos/{repo}/releases?per_page=15");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent(format!("Atlas-Hardware-Manager/{}", crate::VERSION))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;
    let resp = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Could not reach GitHub Releases for {repo}: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "GitHub Releases returned HTTP {} for {repo}",
            resp.status().as_u16()
        ));
    }
    let body = resp
        .text()
        .await
        .map_err(|e| format!("Could not read GitHub Releases response: {e}"))?;
    let releases: Vec<GitHubRelease> = serde_json::from_str(&body)
        .map_err(|e| format!("Could not parse GitHub Releases JSON: {e}"))?;

    let has_rpm = command_exists("dnf") || command_exists("rpm");
    let has_deb = command_exists("apt-get") || command_exists("dpkg");
    let Some((release, asset)) = select_github_release(
        &releases,
        channel,
        crate::VERSION,
        kind,
        std::env::consts::ARCH,
        has_rpm,
        has_deb,
    ) else {
        return Ok(None);
    };

    // Fetch SHA256SUMS.txt if present on this release so downloads are integrity-verified.
    let expected_sha256 = if let Some(sums_asset) = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt"))
    {
        match client.get(&sums_asset.browser_download_url).send().await {
            Ok(r) if r.status().is_success() => r
                .text()
                .await
                .ok()
                .and_then(|txt| parse_sha256sums(&txt, &asset.name)),
            _ => None,
        }
    } else {
        None
    };

    Ok(Some(GitHubOffer {
        version: clean_tag_version(&release.tag_name).to_owned(),
        asset_name: asset.name.clone(),
        download_url: asset.browser_download_url.clone(),
        size: asset.size,
        expected_sha256,
        notes: format_release_notes(release.body.as_deref()),
        release_url: release.html_url.clone(),
    }))
}

async fn apply_linux_package(
    core: &Core,
    path: &Path,
    version: &str,
    is_rpm: bool,
) -> Result<String, CallError> {
    if !command_exists("pkexec") {
        core.opener()
            .open(&path.display().to_string())
            .map_err(CallError)?;
        return Ok(format!("{version}: handed to the system's installer"));
    }

    let args: Vec<String> = if is_rpm {
        if command_exists("dnf") {
            vec![
                "dnf".into(),
                "install".into(),
                "-y".into(),
                path.display().to_string(),
            ]
        } else {
            vec!["rpm".into(), "-Uvh".into(), path.display().to_string()]
        }
    } else if command_exists("apt-get") {
        vec![
            "apt-get".into(),
            "install".into(),
            "-y".into(),
            path.display().to_string(),
        ]
    } else {
        vec!["dpkg".into(), "-i".into(), path.display().to_string()]
    };

    let output = tokio::process::Command::new("pkexec")
        .args(&args)
        .output()
        .await
        .map_err(|e| CallError(format!("Could not start pkexec installer: {e}")))?;

    if output.status.success() {
        let pkg = if is_rpm { "RPM" } else { "DEB" };
        return Ok(format!(
            "Installed {version} via {pkg} — click Restart Atlas to run the new version."
        ));
    }

    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let detail = if !stderr.is_empty() {
        stderr
    } else if !stdout.is_empty() {
        stdout
    } else {
        format!(
            "installer exited with code {}",
            output.status.code().unwrap_or(-1)
        )
    };
    Err(CallError(format!(
        "Package install did not finish: {detail}"
    )))
}

/// Puts `from` in place of `to`: copied beside it, made runnable, then renamed over it, so `to`
/// is always a whole file. A program that is running keeps its old file until it exits.
fn replace_file(from: &Path, to: &Path) -> std::io::Result<()> {
    let name = to.file_name().unwrap_or_default().to_string_lossy();
    let temp = to.with_file_name(format!(".{name}.new"));
    std::fs::copy(from, &temp)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o755))?;
    }
    std::fs::rename(&temp, to).inspect_err(|_| {
        let _ = std::fs::remove_file(&temp);
    })
}

/// The `update.*` calls.
pub async fn call(core: &Core, name: &str, _arguments: Value) -> CallResult {
    let updates = core.app_update();
    match name {
        "update.check" => {
            core.log().breadcrumb("update: check");
            updates.check(core)?;
        }
        "update.stop" => {
            core.log().breadcrumb("update: stopped asking");
            updates.stop();
        }
        "update.download" => {
            core.log().breadcrumb("update: download");
            updates.download(core).await?;
        }
        "update.cancel" => {
            core.log().breadcrumb("update: download cancelled");
            updates.cancel(core);
        }
        "update.apply" => updates.apply(core).await?,
        "update.restart" => {
            core.log().breadcrumb("update: restarting Atlas");
            core.restarter().restart().map_err(CallError)?;
        }
        _ => return Err(CallError(format!("no call named `{name}` in this build"))),
    }
    Ok(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_linux_package_says_what_it_is_in_its_marker_and_anything_else_is_source() {
        let root = tempfile::tempdir().unwrap();
        let exe = root.path().join("usr/bin/atlas-app");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        assert_eq!(install_kind(&exe, true), InstallKind::AppImage);
        if cfg!(target_os = "linux") {
            assert_eq!(install_kind(&exe, false), InstallKind::Source);
            let marker = root
                .path()
                .join("usr/lib/atlas-hardware-manager/install-kind");
            std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
            std::fs::write(&marker, "deb\n").unwrap();
            assert_eq!(install_kind(&exe, false), InstallKind::Deb);
            std::fs::write(&marker, "rpm").unwrap();
            assert_eq!(install_kind(&exe, false), InstallKind::Rpm);
            std::fs::write(&marker, "something else").unwrap();
            assert_eq!(install_kind(&exe, false), InstallKind::Source);
        }
    }

    #[test]
    fn replacing_a_file_leaves_the_new_bytes_runnable_and_no_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("new"), dir.path().join("Atlas.AppImage"));
        std::fs::write(&from, b"new program").unwrap();
        std::fs::write(&to, b"old program").unwrap();
        replace_file(&from, &to).unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), b"new program");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(to.metadata().unwrap().permissions().mode() & 0o777, 0o755);
        }
        // A target whose directory is gone fails and leaves nothing behind.
        assert!(replace_file(&from, &dir.path().join("gone/Atlas.AppImage")).is_err());
    }

    #[test]
    fn github_release_channel_filtering_and_version_comparison() {
        let json = r#"[
          {
            "tag_name": "v2026.2.0-dev.12",
            "name": "Dev 12",
            "draft": false,
            "prerelease": true,
            "assets": [
              { "name": "atlas-hardware-manager-2026.2.0-0.dev.12.x86_64.rpm", "browser_download_url": "https://example.test/dev12.rpm", "size": 100 }
            ]
          },
          {
            "tag_name": "v2026.1.5-beta.2",
            "name": "2026.1.5 Beta 2",
            "draft": false,
            "prerelease": true,
            "assets": [
              { "name": "atlas-hardware-manager-2026.1.5-0.beta.2.x86_64.rpm", "browser_download_url": "https://example.test/beta2.rpm", "size": 95 }
            ]
          },
          {
            "tag_name": "v2026.1.2",
            "name": "2026.1.2",
            "draft": false,
            "prerelease": false,
            "assets": [
              { "name": "atlas-hardware-manager-2026.1.2-1.x86_64.rpm", "browser_download_url": "https://example.test/stable.rpm", "size": 90 }
            ]
          },
          {
            "tag_name": "v2026.9.0",
            "name": "Draft Release",
            "draft": true,
            "prerelease": false,
            "assets": [
              { "name": "atlas-hardware-manager-2026.9.0-1.x86_64.rpm", "browser_download_url": "https://example.test/draft.rpm", "size": 90 }
            ]
          }
        ]"#;
        let releases: Vec<GitHubRelease> = serde_json::from_str(json).unwrap();
        let current = "2026.1.0-dev.2206+ffbf6432";

        // Stable skips drafts & prereleases.
        let (rel, asset) = select_github_release(
            &releases,
            "stable",
            current,
            InstallKind::Rpm,
            "x86_64",
            true,
            false,
        )
        .unwrap();
        assert_eq!(rel.tag_name, "v2026.1.2");
        assert!(asset.name.ends_with(".rpm"));

        // Beta picks beta prerelease (and skips dev-only prerelease).
        let (rel, _) = select_github_release(
            &releases,
            "beta",
            current,
            InstallKind::Rpm,
            "x86_64",
            true,
            false,
        )
        .unwrap();
        assert_eq!(rel.tag_name, "v2026.1.5-beta.2");

        // Dev picks newest non-draft prerelease.
        let (rel, _) = select_github_release(
            &releases,
            "dev",
            current,
            InstallKind::Rpm,
            "x86_64",
            true,
            false,
        )
        .unwrap();
        assert_eq!(rel.tag_name, "v2026.2.0-dev.12");

        // Equal or older version reports up to date (`None`).
        assert!(
            select_github_release(
                &releases,
                "dev",
                "2026.2.0-dev.12+abc123",
                InstallKind::Rpm,
                "x86_64",
                true,
                false
            )
            .is_none()
        );
        assert!(is_newer_version(
            "v2026.1.0-dev.2207",
            "2026.1.0-dev.2206+ffbf6432"
        ));
        assert!(!is_newer_version(
            "v2026.1.0-dev.2206",
            "2026.1.0-dev.2206+ffbf6432"
        ));
    }

    #[test]
    fn github_asset_matching_for_packages_and_source_linux() {
        let assets = vec![
            GitHubAsset {
                name: "atlas-hardware-manager-2026.1.2-1.x86_64.rpm".into(),
                browser_download_url: "https://example.test/x64.rpm".into(),
                size: 10,
            },
            GitHubAsset {
                name: "atlas-hardware-manager-2026.1.2-1.aarch64.rpm".into(),
                browser_download_url: "https://example.test/arm64.rpm".into(),
                size: 10,
            },
            GitHubAsset {
                name: "atlas-hardware-manager_2026.1.2_amd64.deb".into(),
                browser_download_url: "https://example.test/x64.deb".into(),
                size: 10,
            },
            GitHubAsset {
                name: "Atlas_2026.1.2_amd64.AppImage".into(),
                browser_download_url: "https://example.test/x64.AppImage".into(),
                size: 10,
            },
        ];

        assert_eq!(
            match_github_asset(&assets, InstallKind::Rpm, "x86_64", true, false)
                .unwrap()
                .name,
            "atlas-hardware-manager-2026.1.2-1.x86_64.rpm"
        );
        assert_eq!(
            match_github_asset(&assets, InstallKind::Rpm, "aarch64", true, false)
                .unwrap()
                .name,
            "atlas-hardware-manager-2026.1.2-1.aarch64.rpm"
        );
        assert_eq!(
            match_github_asset(&assets, InstallKind::Deb, "x86_64", false, true)
                .unwrap()
                .name,
            "atlas-hardware-manager_2026.1.2_amd64.deb"
        );
        if cfg!(target_os = "linux") {
            // Source build on Fedora prefers RPM, on Ubuntu prefers DEB, else AppImage.
            assert_eq!(
                match_github_asset(&assets, InstallKind::Source, "x86_64", true, false)
                    .unwrap()
                    .name,
                "atlas-hardware-manager-2026.1.2-1.x86_64.rpm"
            );
            assert_eq!(
                match_github_asset(&assets, InstallKind::Source, "x86_64", false, true)
                    .unwrap()
                    .name,
                "atlas-hardware-manager_2026.1.2_amd64.deb"
            );
            assert_eq!(
                match_github_asset(&assets, InstallKind::Source, "x86_64", false, false)
                    .unwrap()
                    .name,
                "Atlas_2026.1.2_amd64.AppImage"
            );
        }
    }

    #[test]
    fn sha256sums_parsing_handles_paths_asterisks_and_missing() {
        let good = "a".repeat(64);
        let other = "b".repeat(64);
        let sums = format!(
            "# release checksums\n\
             {good}  *dist/atlas-hardware-manager-2026.1.2-1.x86_64.rpm\n\
             {other}  atlas-hardware-manager_2026.1.2_amd64.deb\n\
             notahash  broken.rpm\n"
        );
        assert_eq!(
            parse_sha256sums(&sums, "atlas-hardware-manager-2026.1.2-1.x86_64.rpm").as_deref(),
            Some(good.as_str())
        );
        assert_eq!(
            parse_sha256sums(&sums, "atlas-hardware-manager_2026.1.2_amd64.deb").as_deref(),
            Some(other.as_str())
        );
        assert_eq!(parse_sha256sums(&sums, "broken.rpm"), None);
        assert_eq!(parse_sha256sums(&sums, "missing.rpm"), None);
    }
}
