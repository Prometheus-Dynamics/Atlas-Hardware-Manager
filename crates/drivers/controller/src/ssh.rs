//! Bootstrap package installer for a robot controller over pure-Rust SSH (`russh`).
//!
//! Used for the first-time install (before Orion is running on the controller) or when installing
//! additional opkg `.ipk` packages on an opkg-based controller. Runs entirely in-process via
//! `russh` with no external `ssh`/`scp` binary, so it works identically on Linux, macOS, and
//! Windows.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use russh::ChannelMsg;
use russh::client;
use russh::keys::{PrivateKeyWithHashAlg, load_secret_key};

use crate::installer::{InstallError, Installed, Installer};
use crate::package::Package;

/// Default SSH port for bootstrap installs.
pub const DEFAULT_SSH_PORT: u16 = 22;

/// Default connect & command timeout for bootstrap operations.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// How the bootstrap installer authenticates to the controller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SshAuth {
    /// Authenticate with an explicit private key file.
    PublicKey(PathBuf),
    /// Authenticate with a password.
    Password(String),
    /// Try standard user SSH keys (`~/.ssh/id_ed25519`, `~/.ssh/id_rsa`), optionally falling back
    /// to a password if supplied.
    DefaultKeys { fallback_password: Option<String> },
}

/// Connection settings for [`SshInstaller`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SshTarget {
    /// Hostname or IP address of the controller.
    pub host: String,
    /// SSH port (default 22).
    pub port: u16,
    /// Login user (e.g., `systemcore` or `admin`).
    pub user: String,
    /// Authentication method.
    pub auth: SshAuth,
    /// Primary opkg package name queried by [`Installer::installed`] and removed by
    /// [`Installer::remove`].
    pub package_name: String,
    /// Optional expected SSH host key fingerprint (`SHA256:...`). When `Some`, mismatches are
    /// refused; when `None`, the first bootstrap accepts the controller's key.
    pub expected_host_key: Option<String>,
}

impl SshTarget {
    /// Creates a target with default port 22 and default SSH keys.
    pub fn new(
        host: impl Into<String>,
        user: impl Into<String>,
        package_name: impl Into<String>,
    ) -> Self {
        Self {
            host: host.into(),
            port: DEFAULT_SSH_PORT,
            user: user.into(),
            auth: SshAuth::DefaultKeys {
                fallback_password: None,
            },
            package_name: package_name.into(),
            expected_host_key: None,
        }
    }
}

/// Bootstrap [`Installer`] talking directly to `opkg` on the controller over pure-Rust `russh`.
#[derive(Clone, Debug)]
pub struct SshInstaller {
    target: SshTarget,
}

impl SshInstaller {
    /// Creates a new bootstrap installer for `target`.
    pub fn new(target: SshTarget) -> Self {
        Self { target }
    }

    /// Returns the configured target.
    pub fn target(&self) -> &SshTarget {
        &self.target
    }

    /// Lists every package currently installed on the controller whose name starts with `prefix`
    /// (or all packages when `prefix` is empty).
    ///
    /// # Errors
    ///
    /// Returns [`InstallError::Transport`] if SSH fails.
    pub async fn list_installed(&self, prefix: &str) -> Result<Vec<Installed>, InstallError> {
        let session = self.connect().await?;
        let out = exec_command(&session, "opkg list-installed", None).await?;
        if out.status != 0 {
            return Err(InstallError::Refused(format!(
                "opkg list-installed failed (exit {}): {}",
                out.status,
                out.stderr.trim()
            )));
        }
        Ok(parse_opkg_list_installed(&out.stdout, prefix))
    }

    async fn connect(&self) -> Result<client::Handle<HostHandler>, InstallError> {
        // Prefer battle-tested Curve25519/ECDH/DH KEX over hybrid ML-KEM so OpenSSH 10.x
        // controllers negotiate cleanly without post-quantum KEX framing resets.
        let preferred = russh::Preferred {
            kex: std::borrow::Cow::Borrowed(&[
                russh::kex::CURVE25519,
                russh::kex::CURVE25519_PRE_RFC_8731,
                russh::kex::ECDH_SHA2_NISTP256,
                russh::kex::ECDH_SHA2_NISTP384,
                russh::kex::DH_G14_SHA256,
            ]),
            ..Default::default()
        };
        let config = Arc::new(client::Config {
            inactivity_timeout: Some(Duration::from_secs(30)),
            preferred,
            ..Default::default()
        });
        let handler = HostHandler {
            expected_host_key: self.target.expected_host_key.clone(),
        };
        let addr = (self.target.host.as_str(), self.target.port);
        let mut handle =
            tokio::time::timeout(CONNECT_TIMEOUT, client::connect(config, addr, handler))
                .await
                .map_err(|_| {
                    InstallError::Transport(format!(
                        "timed out connecting to {}:{}",
                        self.target.host, self.target.port
                    ))
                })?
                .map_err(|e| {
                    InstallError::Transport(format!(
                        "SSH connect {}:{}: {e}",
                        self.target.host, self.target.port
                    ))
                })?;

        let authed = match &self.target.auth {
            SshAuth::PublicKey(path) => try_pubkey(&mut handle, &self.target.user, path).await?,
            SshAuth::Password(password) => handle
                .authenticate_password(&self.target.user, password)
                .await
                .map_err(|e| InstallError::Transport(format!("SSH password auth: {e}")))?
                .success(),
            SshAuth::DefaultKeys { fallback_password } => {
                let mut ok = false;
                for path in default_key_paths() {
                    if path.is_file() && try_pubkey(&mut handle, &self.target.user, &path).await? {
                        ok = true;
                        break;
                    }
                }
                if !ok && let Some(password) = fallback_password {
                    ok = handle
                        .authenticate_password(&self.target.user, password)
                        .await
                        .map_err(|e| InstallError::Transport(format!("SSH password auth: {e}")))?
                        .success();
                }
                ok
            }
        };

        if !authed {
            return Err(InstallError::Refused(format!(
                "SSH authentication refused for {}@{}",
                self.target.user, self.target.host
            )));
        }
        Ok(handle)
    }
}

struct HostHandler {
    expected_host_key: Option<String>,
}

impl client::Handler for HostHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        server_public_key: &russh::keys::PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        if let Some(expected) = &self.expected_host_key {
            let actual = match server_public_key {
                russh::keys::PublicKeyOrCertificate::PublicKey { key, .. } => {
                    key.fingerprint(russh::keys::HashAlg::Sha256).to_string()
                }
                russh::keys::PublicKeyOrCertificate::Certificate(cert) => cert
                    .public_key()
                    .fingerprint(russh::keys::HashAlg::Sha256)
                    .to_string(),
            };
            Ok(actual == *expected)
        } else {
            Ok(true)
        }
    }
}

async fn try_pubkey(
    handle: &mut client::Handle<HostHandler>,
    user: &str,
    path: &Path,
) -> Result<bool, InstallError> {
    let key = load_secret_key(path, None).map_err(|e| {
        InstallError::Transport(format!("cannot read SSH key {}: {e}", path.display()))
    })?;
    let hash_alg = handle
        .best_supported_rsa_hash()
        .await
        .map_err(|e| InstallError::Transport(format!("SSH hash negotiation: {e}")))?
        .flatten();
    let res = handle
        .authenticate_publickey(user, PrivateKeyWithHashAlg::new(Arc::new(key), hash_alg))
        .await
        .map_err(|e| InstallError::Transport(format!("SSH key auth {}: {e}", path.display())))?;
    Ok(res.success())
}

fn default_key_paths() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    let Some(home) = home else {
        return Vec::new();
    };
    let ssh = home.join(".ssh");
    vec![ssh.join("id_ed25519"), ssh.join("id_rsa")]
}

struct ExecOutput {
    status: u32,
    stdout: String,
    stderr: String,
}

async fn exec_command(
    handle: &client::Handle<HostHandler>,
    command: &str,
    stdin_bytes: Option<&[u8]>,
) -> Result<ExecOutput, InstallError> {
    let mut channel = handle
        .channel_open_session()
        .await
        .map_err(|e| InstallError::Transport(format!("SSH channel open: {e}")))?;
    channel
        .exec(true, command)
        .await
        .map_err(|e| InstallError::Transport(format!("SSH exec {command:?}: {e}")))?;

    if let Some(bytes) = stdin_bytes {
        for chunk in bytes.chunks(32 * 1024) {
            channel
                .data(chunk)
                .await
                .map_err(|e| InstallError::Transport(format!("SSH write payload: {e}")))?;
        }
        channel
            .eof()
            .await
            .map_err(|e| InstallError::Transport(format!("SSH eof: {e}")))?;
    }

    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let mut status = 0u32;

    while let Some(msg) = channel.wait().await {
        match msg {
            ChannelMsg::Data { data } => stdout.extend_from_slice(&data),
            ChannelMsg::ExtendedData { data, ext: 1 } => stderr.extend_from_slice(&data),
            ChannelMsg::ExitStatus { exit_status } => status = exit_status,
            ChannelMsg::Close => break,
            _ => {}
        }
    }

    Ok(ExecOutput {
        status,
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
    })
}

/// Validates that an opkg package name contains only safe characters.
pub fn validate_package_name(name: &str) -> Result<(), InstallError> {
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+'))
    {
        return Err(InstallError::Refused(format!(
            "invalid package name {name:?}"
        )));
    }
    Ok(())
}

/// Parses `opkg status <name>` stdout into [`Installed`], returning `None` if not installed.
pub fn parse_opkg_status(stdout: &str, expected_name: &str) -> Option<Installed> {
    let mut name: Option<String> = None;
    let mut version: Option<String> = None;
    let mut installed = false;

    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if installed
                && let (Some(n), Some(v)) = (name.take(), version.take())
                && n == expected_name
            {
                return Some(Installed {
                    name: n,
                    version: v,
                });
            }
            name = None;
            version = None;
            installed = false;
            continue;
        }
        if let Some(v) = trimmed.strip_prefix("Package:") {
            name = Some(v.trim().to_string());
        } else if let Some(v) = trimmed.strip_prefix("Version:") {
            version = Some(v.trim().to_string());
        } else if let Some(v) = trimmed.strip_prefix("Status:") {
            let tokens: Vec<&str> = v.split_whitespace().collect();
            installed = tokens.contains(&"installed");
        }
    }

    if installed
        && let (Some(n), Some(v)) = (name, version)
        && n == expected_name
    {
        return Some(Installed {
            name: n,
            version: v,
        });
    }
    None
}

/// Parses `opkg list-installed` output (`<name> - <version>` per line).
pub fn parse_opkg_list_installed(stdout: &str, prefix: &str) -> Vec<Installed> {
    let mut out = Vec::new();
    for line in stdout.lines() {
        let Some((name, version)) = line.split_once(" - ") else {
            continue;
        };
        let name = name.trim();
        let version = version.trim();
        if !name.is_empty() && !version.is_empty() && name.starts_with(prefix) {
            out.push(Installed {
                name: name.to_string(),
                version: version.to_string(),
            });
        }
    }
    out
}

/// Systemd units activated after installing controller packages (`orion` + `lemnos` + gateway + web API).
pub const CONTROLLER_SYSTEMD_UNITS: &[&str] = &[
    "orion-comm.service",
    "orion-node.service",
    "lemnosd.service",
    "lemnos-orion.service",
    "atlas-gateway.service",
    "helios-api.service",
];

/// Builds the remote shell command that installs one or more staged `.ipk` payloads in a single
/// `opkg install` transaction, runs `systemd-sysusers` and `systemctl daemon-reload`, and enables
/// & restarts every installed controller service (so upgrading an already-running package reloads
/// the new binary immediately).
#[must_use]
pub fn build_opkg_install_command(remote_paths: &[String]) -> String {
    let joined = remote_paths.join(" ");
    let units = CONTROLLER_SYSTEMD_UNITS.join(" ");
    format!(
        "sudo -n opkg install --force-reinstall --force-downgrade {joined}; rc=$?; rm -f {joined}; \
         if [ \"$rc\" -eq 0 ]; then \
           sudo -n systemd-sysusers >/dev/null 2>&1 || true; \
           sudo -n systemctl daemon-reload >/dev/null 2>&1 || true; \
           for svc in {units}; do \
             sudo -n systemctl enable \"$svc\" >/dev/null 2>&1 || true; \
             sudo -n systemctl restart \"$svc\" >/dev/null 2>&1 || true; \
           done; \
         fi; exit $rc"
    )
}

impl SshInstaller {
    /// Uploads every `.ipk` component across all `packages` over one SSH session and installs
    /// them together in a single `opkg install` transaction so inter-package dependencies resolve
    /// cleanly, then runs `systemd-sysusers` and enables/starts all controller systemd services.
    pub async fn install_bundle(
        &self,
        packages: &[Package],
    ) -> Result<Vec<Installed>, InstallError> {
        if packages.is_empty() {
            return Err(InstallError::Refused("no packages to install".into()));
        }
        for pkg in packages {
            validate_package_name(&pkg.name)?;
            if pkg.components.is_empty() {
                return Err(InstallError::Refused(format!(
                    "package {} has no payload files",
                    pkg.name
                )));
            }
        }
        let session = self.connect().await?;
        let mut remote_paths = Vec::new();
        let pid = std::process::id();

        for (p_idx, pkg) in packages.iter().enumerate() {
            for (c_idx, comp) in pkg.components.iter().enumerate() {
                let local = pkg.component_path(comp);
                let bytes = std::fs::read(&local).map_err(|e| {
                    InstallError::Transport(format!("reading payload {}: {e}", local.display()))
                })?;
                let remote = format!("/tmp/atlas-install-{pid}-{p_idx}-{c_idx}.ipk");
                let upload =
                    exec_command(&session, &format!("cat > {remote}"), Some(&bytes)).await?;
                if upload.status != 0 {
                    return Err(InstallError::Transport(format!(
                        "uploading {remote} failed (exit {}): {}",
                        upload.status,
                        upload.stderr.trim()
                    )));
                }
                remote_paths.push(remote);
            }
        }

        let install_cmd = build_opkg_install_command(&remote_paths);
        let res = exec_command(&session, &install_cmd, None).await?;
        if res.status != 0 {
            let detail = if res.stderr.trim().is_empty() {
                res.stdout.trim()
            } else {
                res.stderr.trim()
            };
            return Err(InstallError::Refused(format!(
                "opkg install failed (exit {}): {detail}",
                res.status
            )));
        }

        let mut out = Vec::with_capacity(packages.len());
        for pkg in packages {
            let status = exec_command(&session, &format!("opkg status {}", pkg.name), None).await?;
            out.push(
                parse_opkg_status(&status.stdout, &pkg.name).unwrap_or_else(|| Installed {
                    name: pkg.name.clone(),
                    version: pkg.version.clone(),
                }),
            );
        }
        Ok(out)
    }
}

#[async_trait]
impl Installer for SshInstaller {
    async fn installed(&self) -> Result<Option<Installed>, InstallError> {
        validate_package_name(&self.target.package_name)?;
        let session = self.connect().await?;
        let cmd = format!("opkg status {}", self.target.package_name);
        let out = exec_command(&session, &cmd, None).await?;
        Ok(parse_opkg_status(&out.stdout, &self.target.package_name))
    }

    async fn install(&self, package: &Package) -> Result<Installed, InstallError> {
        let mut installed = self.install_bundle(std::slice::from_ref(package)).await?;
        Ok(installed.pop().unwrap_or_else(|| Installed {
            name: package.name.clone(),
            version: package.version.clone(),
        }))
    }

    async fn remove(&self) -> Result<(), InstallError> {
        validate_package_name(&self.target.package_name)?;
        let session = self.connect().await?;
        let current = exec_command(
            &session,
            &format!("opkg status {}", self.target.package_name),
            None,
        )
        .await?;
        if parse_opkg_status(&current.stdout, &self.target.package_name).is_none() {
            return Ok(());
        }
        let res = exec_command(
            &session,
            &format!("sudo -n opkg remove {}", self.target.package_name),
            None,
        )
        .await?;
        if res.status != 0 {
            return Err(InstallError::Refused(format!(
                "opkg remove failed (exit {}): {}",
                res.status,
                res.stderr.trim()
            )));
        }
        Ok(())
    }
}
