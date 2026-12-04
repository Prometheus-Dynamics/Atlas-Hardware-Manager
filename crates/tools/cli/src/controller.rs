//! `atlas controller` subcommands and gateway helpers (F8, E2–E5).
//!
//! Works cross-platform (Linux, Windows, macOS): pure-Rust SSH bootstrap via `atlas-controller`
//! (`russh`), controller inspection via `atlas-controller-info`, product catalog offers via
//! `atlas-controller-products`, and gateway board listing/flashing via `atlas-controller-reach`.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use atlas_controller::ssh::{SshAuth, SshInstaller, SshTarget};
use atlas_controller::{Installer, Offer, package};
use atlas_controller_reach::{
    GatewayBoard, SelectError, list_behind, select_target, start_flash, wait_flash,
};
use orion::{Address, Options, Orion};

/// Usage text for `atlas controller`.
pub const USAGE: &str = "usage:
  atlas controller status <host> [--orion <orion+tcp://host:9200>] [--user <user>] [--key <path>] [--package <name>] [--json]
  atlas controller install <host> --package <file.ipk | dir> [--user <user>] [--key <path>] [--password <pass>] [--json]
  atlas controller remove <host> [--package <name>] [--user <user>] [--key <path>] [--password <pass>] [--json]
  atlas controller products <host> --catalog <dir> [--install <name> | --remove <name>] [--require-signed] [--user <user>] [--key <path>] [--json]
  atlas controller boards <orion-addr> [--json]
  atlas controller flash <orion-addr> --image <file> [--device <path | serial>] [--timeout <secs>] [--json]";

const DEFAULT_USER: &str = "systemcore";
const DEFAULT_PACKAGE: &str = "systemcore-config";

/// Parses an Orion address (accepting either `orion+tcp://host:port` or bare `host[:port]`).
///
/// # Errors
///
/// Returns a message if the address cannot be parsed as an Orion address.
pub fn parse_orion_address(raw: &str) -> Result<Address, String> {
    let normalized = if raw.contains("://") || raw.starts_with('/') {
        raw.to_string()
    } else if raw.contains(':') {
        format!("orion+tcp://{raw}")
    } else {
        format!("orion+tcp://{raw}:9200")
    };
    normalized
        .parse::<Address>()
        .map_err(|e| format!("invalid Orion address {raw:?}: {e}"))
}

/// Queries every gateway address in `gateways` for boards in USB boot or maskrom.
///
/// Returns `(boards, warnings)` so an unreachable gateway is reported cleanly without hiding
/// boards behind other gateways.
pub fn list_gateway_boards(gateways: &[String]) -> (Vec<GatewayBoard>, Vec<String>) {
    let mut boards = Vec::new();
    let mut warnings = Vec::new();
    for raw in gateways {
        let addr = match parse_orion_address(raw) {
            Ok(a) => a,
            Err(why) => {
                warnings.push(why);
                continue;
            }
        };
        match Orion::connect_once(&addr, "atlas-cli", Options::default()) {
            Ok(orion) => match list_behind(&orion, "", &addr.to_string()) {
                Ok(mut found) => boards.append(&mut found),
                Err(why) => warnings.push(format!("{addr}: {why}")),
            },
            Err(why) => warnings.push(format!("{addr}: cannot connect: {why}")),
        }
    }
    (boards, warnings)
}

/// Flashes a board behind one of `gateways` via `atlas-controller-reach`.
///
/// Returns `0` on success, `1` on flash/transport failure, `3` on selection error (0 boards or
/// ambiguous multiple boards).
pub fn flash_via_gateways(
    gateways: &[String],
    image: &Path,
    selector: Option<&str>,
    timeout: Duration,
    json: bool,
    out: &mut dyn Write,
) -> i32 {
    let (boards, warnings) = list_gateway_boards(gateways);
    for w in &warnings {
        eprintln!("atlas: gateway warning: {w}");
    }
    let target = match select_target(&boards, selector) {
        Ok(b) => b,
        Err(err) => {
            let msg = err.to_string();
            if json {
                let _ = writeln!(
                    out,
                    "{}",
                    serde_json::json!({ "ok": false, "error": msg, "boards": boards })
                );
            } else {
                eprintln!("atlas: {msg}");
            }
            return match err {
                SelectError::NoneAvailable
                | SelectError::Ambiguous(_)
                | SelectError::NotFound { .. } => 3,
            };
        }
    };

    if !json {
        let _ = writeln!(
            out,
            "gateway: flashing {} via {} ({})",
            target.path(),
            target.gateway_addr,
            image.display()
        );
    }
    let addr = match parse_orion_address(&target.gateway_addr) {
        Ok(a) => a,
        Err(why) => {
            eprintln!("atlas: {why}");
            return 1;
        }
    };
    let orion = match Orion::connect_once(&addr, "atlas-cli", Options::default()) {
        Ok(o) => o,
        Err(why) => {
            eprintln!("atlas: cannot connect to {addr}: {why}");
            return 1;
        }
    };
    let mut last_pct: Option<u8> = None;
    let started = start_flash(&orion, &target.port, image, timeout, |sent, total| {
        if !json && total > 0 {
            let pct = ((sent * 100) / total).min(100) as u8;
            if last_pct != Some(pct) && (pct == 100 || pct.is_multiple_of(25)) {
                let _ = writeln!(out, "push: {pct}% ({sent}/{total} B)");
                last_pct = Some(pct);
            }
        }
    });
    let result = started.and_then(|(run, _)| {
        wait_flash(run, timeout, |p| {
            if !json {
                let _ = writeln!(out, "flash: {}% {}", p.percent, p.detail);
            }
        })
    });
    match result {
        Ok(finished) => {
            if json {
                let _ = writeln!(
                    out,
                    "{}",
                    serde_json::json!({
                        "ok": true,
                        "path": target.path(),
                        "gateway": target.gateway_addr,
                        "port": target.port,
                        "serial": target.serial,
                        "detail": finished.detail,
                    })
                );
            } else {
                let _ = writeln!(out, "flash: succeeded ({})", target.path());
            }
            0
        }
        Err(why) => {
            if json {
                let _ = writeln!(
                    out,
                    "{}",
                    serde_json::json!({ "ok": false, "path": target.path(), "error": why.to_string() })
                );
            } else {
                eprintln!("atlas: {why}");
            }
            1
        }
    }
}

/// Runs `atlas controller <subcommand> ...`. Returns exit status (`0` ok, `1` failed, `2` usage, `3` selection).
pub async fn run(args: &[String], out: &mut dyn Write) -> i32 {
    let Some(sub) = args.first().map(String::as_str) else {
        let _ = writeln!(out, "{USAGE}");
        return 0;
    };
    if matches!(sub, "-h" | "--help") {
        let _ = writeln!(out, "{USAGE}");
        return 0;
    }
    let rest = &args[1..];
    match sub {
        "status" => run_status(rest, out).await,
        "install" => run_install(rest, out).await,
        "remove" => run_remove(rest, out).await,
        "products" => run_products(rest, out).await,
        "boards" => run_boards(rest, out),
        "flash" => run_flash(rest, out),
        other => {
            eprintln!("atlas controller: unknown subcommand {other:?}\n{USAGE}");
            2
        }
    }
}

fn build_auth(key: Option<PathBuf>, password: Option<String>) -> SshAuth {
    if let Some(path) = key {
        SshAuth::PublicKey(path)
    } else if let Some(pass) = password {
        SshAuth::DefaultKeys {
            fallback_password: Some(pass),
        }
    } else {
        SshAuth::DefaultKeys {
            fallback_password: None,
        }
    }
}

async fn run_status(args: &[String], out: &mut dyn Write) -> i32 {
    let Some(host) = args.first().filter(|a| !a.starts_with('-')) else {
        eprintln!("atlas controller status: missing <host>\n{USAGE}");
        return 2;
    };
    let mut orion_addr: Option<String> = None;
    let mut user = DEFAULT_USER.to_string();
    let mut package_name = DEFAULT_PACKAGE.to_string();
    let mut key = None;
    let mut password = None;
    let mut json = false;
    let mut it = args[1..].iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--orion" => orion_addr = it.next().cloned(),
            "--user" => {
                if let Some(v) = it.next() {
                    user = v.clone();
                }
            }
            "--package" => {
                if let Some(v) = it.next() {
                    package_name = v.clone();
                }
            }
            "--key" => key = it.next().map(PathBuf::from),
            "--password" => password = it.next().cloned(),
            "--json" => json = true,
            other => {
                eprintln!("atlas controller status: unknown option {other:?}");
                return 2;
            }
        }
    }

    let addr_str = orion_addr.unwrap_or_else(|| format!("orion+tcp://{host}:9200"));
    let orion_desc = parse_orion_address(&addr_str)
        .ok()
        .and_then(|addr| Orion::connect_once(&addr, "atlas-cli", Options::default()).ok())
        .and_then(|orion| atlas_controller_info::read(&orion).ok());

    let mut target = SshTarget::new(host, &user, &package_name);
    target.auth = build_auth(key, password);
    let installed = SshInstaller::new(target).installed().await.ok().flatten();

    if json {
        let payload = serde_json::json!({
            "host": host,
            "orion": orion_desc.as_ref().map(|d| serde_json::json!({
                "name": d.node.name,
                "state": d.node.state,
                "clock": d.node.clock,
                "gateway": d.gateway,
                "boards": d.boards.iter().map(|b| serde_json::json!({
                    "port": b.port,
                    "serial": b.serial,
                    "models": b.models,
                })).collect::<Vec<_>>(),
                "resources": d.resources.iter().map(|r| serde_json::json!({
                    "name": r.name,
                    "kind": r.kind,
                    "state": r.state,
                })).collect::<Vec<_>>(),
            })),
            "installed": installed.as_ref().map(|i| serde_json::json!({
                "name": i.name,
                "version": i.version,
            })),
        });
        let _ = writeln!(out, "{payload}");
        return 0;
    }

    let _ = writeln!(out, "controller: {host}");
    match &installed {
        Some(i) => {
            let _ = writeln!(out, "  package: {} {}", i.name, i.version);
        }
        None => {
            let _ = writeln!(out, "  package: not installed (or SSH unavailable)");
        }
    }
    match &orion_desc {
        Some(d) => {
            let _ = writeln!(
                out,
                "  orion:   node {} ({}) gateway={}",
                d.node.name,
                d.node.state.as_deref().unwrap_or("unknown"),
                if d.gateway { "ready" } else { "absent" }
            );
            let _ = writeln!(out, "  resources: {}", d.resources.len());
            if d.boards.is_empty() {
                let _ = writeln!(out, "  boards behind: none");
            } else {
                for b in &d.boards {
                    let _ = writeln!(
                        out,
                        "  board: {}/{} serial={}",
                        d.node.name,
                        b.port,
                        b.serial.as_deref().unwrap_or("unknown")
                    );
                }
            }
        }
        None => {
            let _ = writeln!(out, "  orion:   not reachable at {addr_str}");
        }
    }
    0
}

async fn run_install(args: &[String], out: &mut dyn Write) -> i32 {
    let Some(host) = args.first().filter(|a| !a.starts_with('-')) else {
        eprintln!("atlas controller install: missing <host>\n{USAGE}");
        return 2;
    };
    let mut pkg_path: Option<PathBuf> = None;
    let mut user = DEFAULT_USER.to_string();
    let mut key = None;
    let mut password = None;
    let mut json = false;
    let mut it = args[1..].iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--package" => pkg_path = it.next().map(PathBuf::from),
            "--user" => {
                if let Some(v) = it.next() {
                    user = v.clone();
                }
            }
            "--key" => key = it.next().map(PathBuf::from),
            "--password" => password = it.next().cloned(),
            "--json" => json = true,
            other => {
                eprintln!("atlas controller install: unknown option {other:?}");
                return 2;
            }
        }
    }
    let Some(pkg_path) = pkg_path else {
        eprintln!("atlas controller install: --package <file.ipk | dir> is required");
        return 2;
    };
    let packages = if pkg_path.is_dir() && !pkg_path.join("manifest.toml").is_file() {
        let mut entries = match atlas_controller_products::scan_catalog(&pkg_path) {
            Ok(list) => list,
            Err(e) => {
                eprintln!("atlas controller install: {e}");
                return 1;
            }
        };
        if entries.is_empty() {
            eprintln!(
                "atlas controller install: no .ipk packages found in {}",
                pkg_path.display()
            );
            return 1;
        }
        let rank = |name: &str| -> u8 {
            if name == "orion" || name.ends_with("-orion") && !name.contains("lemnos") {
                0
            } else if name.ends_with("-lemnos") || name == "lemnos" {
                1
            } else if name.contains("lemnosd") {
                2
            } else if name.contains("lemnos-orion") {
                3
            } else if name.contains("config") {
                4
            } else if name.contains("helios-ui") {
                5
            } else if name.contains("helios-api") {
                6
            } else {
                7
            }
        };
        entries.sort_by(|a, b| {
            rank(&a.package.name)
                .cmp(&rank(&b.package.name))
                .then_with(|| a.package.name.cmp(&b.package.name))
        });
        let mut loaded = Vec::with_capacity(entries.len());
        for entry in entries {
            match package::load_any(&entry.path) {
                Ok(p) => loaded.push(p),
                Err(e) => {
                    eprintln!("atlas controller install: {}: {e}", entry.path.display());
                    return 1;
                }
            }
        }
        loaded
    } else {
        match package::load_any(&pkg_path) {
            Ok(p) => vec![p],
            Err(e) => {
                eprintln!("atlas controller install: {e}");
                return 1;
            }
        }
    };
    let primary_name = packages
        .first()
        .map_or(DEFAULT_PACKAGE, |p| p.name.as_str());
    let mut target = SshTarget::new(host, &user, primary_name);
    target.auth = build_auth(key, password);
    let installer = SshInstaller::new(target);
    let result = if packages.len() > 1 {
        installer.install_bundle(&packages).await
    } else {
        installer.install(&packages[0]).await.map(|one| vec![one])
    };
    match result {
        Ok(installed_list) => {
            if json {
                if installed_list.len() == 1 {
                    let installed = &installed_list[0];
                    let _ = writeln!(
                        out,
                        "{}",
                        serde_json::json!({
                            "ok": true,
                            "host": host,
                            "name": installed.name,
                            "version": installed.version,
                        })
                    );
                } else {
                    let pkgs: Vec<_> = installed_list
                        .iter()
                        .map(|i| serde_json::json!({ "name": i.name, "version": i.version }))
                        .collect();
                    let _ = writeln!(
                        out,
                        "{}",
                        serde_json::json!({
                            "ok": true,
                            "host": host,
                            "packages": pkgs,
                        })
                    );
                }
            } else {
                for installed in &installed_list {
                    let _ = writeln!(
                        out,
                        "installed {} {} on {host}",
                        installed.name, installed.version
                    );
                }
            }
            0
        }
        Err(e) => {
            if json {
                let _ = writeln!(
                    out,
                    "{}",
                    serde_json::json!({ "ok": false, "host": host, "error": e.to_string() })
                );
            } else {
                eprintln!("atlas controller install: {e}");
            }
            1
        }
    }
}

async fn run_remove(args: &[String], out: &mut dyn Write) -> i32 {
    let Some(host) = args.first().filter(|a| !a.starts_with('-')) else {
        eprintln!("atlas controller remove: missing <host>\n{USAGE}");
        return 2;
    };
    let mut package_name = DEFAULT_PACKAGE.to_string();
    let mut user = DEFAULT_USER.to_string();
    let mut key = None;
    let mut password = None;
    let mut json = false;
    let mut it = args[1..].iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--package" | "--name" => {
                if let Some(v) = it.next() {
                    package_name = v.clone();
                }
            }
            "--user" => {
                if let Some(v) = it.next() {
                    user = v.clone();
                }
            }
            "--key" => key = it.next().map(PathBuf::from),
            "--password" => password = it.next().cloned(),
            "--json" => json = true,
            other => {
                eprintln!("atlas controller remove: unknown option {other:?}");
                return 2;
            }
        }
    }
    let mut target = SshTarget::new(host, &user, &package_name);
    target.auth = build_auth(key, password);
    match SshInstaller::new(target).remove().await {
        Ok(()) => {
            if json {
                let _ = writeln!(
                    out,
                    "{}",
                    serde_json::json!({ "ok": true, "host": host, "removed": package_name })
                );
            } else {
                let _ = writeln!(out, "removed {package_name} from {host}");
            }
            0
        }
        Err(e) => {
            if json {
                let _ = writeln!(
                    out,
                    "{}",
                    serde_json::json!({ "ok": false, "host": host, "error": e.to_string() })
                );
            } else {
                eprintln!("atlas controller remove: {e}");
            }
            1
        }
    }
}

async fn run_products(args: &[String], out: &mut dyn Write) -> i32 {
    let Some(host) = args.first().filter(|a| !a.starts_with('-')) else {
        eprintln!("atlas controller products: missing <host>\n{USAGE}");
        return 2;
    };
    let mut catalog_dir: Option<PathBuf> = None;
    let mut install_name: Option<String> = None;
    let mut remove_name: Option<String> = None;
    let mut require_signed = false;
    let mut user = DEFAULT_USER.to_string();
    let mut key = None;
    let mut password = None;
    let mut json = false;
    let mut it = args[1..].iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--catalog" => catalog_dir = it.next().map(PathBuf::from),
            "--install" => install_name = it.next().cloned(),
            "--remove" => remove_name = it.next().cloned(),
            "--require-signed" => require_signed = true,
            "--user" => {
                if let Some(v) = it.next() {
                    user = v.clone();
                }
            }
            "--key" => key = it.next().map(PathBuf::from),
            "--password" => password = it.next().cloned(),
            "--json" => json = true,
            other => {
                eprintln!("atlas controller products: unknown option {other:?}");
                return 2;
            }
        }
    }

    if let Some(name) = remove_name {
        let mut target = SshTarget::new(host, &user, &name);
        target.auth = build_auth(key, password);
        return match atlas_controller_products::remove(&SshInstaller::new(target)).await {
            Ok(()) => {
                if json {
                    let _ = writeln!(
                        out,
                        "{}",
                        serde_json::json!({ "ok": true, "removed": name })
                    );
                } else {
                    let _ = writeln!(out, "removed product {name} from {host}");
                }
                0
            }
            Err(e) => {
                eprintln!("atlas controller products: {e}");
                1
            }
        };
    }

    let Some(catalog_dir) = catalog_dir else {
        eprintln!("atlas controller products: --catalog <dir> is required");
        return 2;
    };
    let catalog = match atlas_controller_products::scan_catalog(&catalog_dir) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("atlas controller products: {e}");
            return 1;
        }
    };

    if let Some(name) = install_name {
        let Some(entry) = catalog.iter().find(|e| e.package.name == name) else {
            eprintln!(
                "atlas controller products: {name:?} not found in {}",
                catalog_dir.display()
            );
            return 1;
        };
        let mut target = SshTarget::new(host, &user, &entry.package.name);
        target.auth = build_auth(key, password);
        return match atlas_controller_products::install(
            &SshInstaller::new(target),
            entry,
            require_signed,
        )
        .await
        {
            Ok(inst) => {
                if json {
                    let _ = writeln!(
                        out,
                        "{}",
                        serde_json::json!({ "ok": true, "name": inst.name, "version": inst.version })
                    );
                } else {
                    let _ = writeln!(out, "installed {} {} on {host}", inst.name, inst.version);
                }
                0
            }
            Err(e) => {
                eprintln!("atlas controller products: {e}");
                1
            }
        };
    }

    let mut target = SshTarget::new(host, &user, DEFAULT_PACKAGE);
    target.auth = build_auth(key, password);
    let installed = SshInstaller::new(target)
        .list_installed("")
        .await
        .unwrap_or_default();
    let list = atlas_controller_products::offers(&catalog, &installed);
    if json {
        let rows: Vec<_> = list
            .iter()
            .map(|p| {
                let state = match &p.offer {
                    Offer::Install { .. } => "install",
                    Offer::Update { .. } => "update",
                    Offer::Current { .. } => "current",
                };
                serde_json::json!({
                    "name": p.entry.package.name,
                    "version": p.entry.package.version,
                    "arch": p.entry.package.arch,
                    "signed": p.entry.signed,
                    "offer": state,
                    "installed": p.installed.as_ref().map(|i| &i.version),
                })
            })
            .collect();
        let _ = writeln!(out, "{}", serde_json::json!({ "products": rows }));
    } else if list.is_empty() {
        let _ = writeln!(
            out,
            "no controller packages found in {}",
            catalog_dir.display()
        );
    } else {
        for p in &list {
            let status = match &p.offer {
                Offer::Install { to } => format!("install {to}"),
                Offer::Update { from, to } => format!("update {from} -> {to}"),
                Offer::Current { version } => format!("current {version}"),
            };
            let _ = writeln!(
                out,
                "  {} ({}, {}) — {}",
                p.entry.package.name,
                p.entry.package.arch,
                if p.entry.signed { "signed" } else { "unsigned" },
                status
            );
        }
    }
    0
}

fn run_boards(args: &[String], out: &mut dyn Write) -> i32 {
    let mut gateways = Vec::new();
    let mut json = false;
    for arg in args {
        if arg == "--json" {
            json = true;
        } else if !arg.starts_with('-') {
            gateways.push(arg.clone());
        } else {
            eprintln!("atlas controller boards: unknown option {arg:?}");
            return 2;
        }
    }
    if gateways.is_empty() {
        eprintln!("atlas controller boards: missing <orion-addr>\n{USAGE}");
        return 2;
    }
    let (boards, warnings) = list_gateway_boards(&gateways);
    for w in &warnings {
        eprintln!("atlas: {w}");
    }
    if json {
        let _ = writeln!(out, "{}", serde_json::json!({ "boards": boards }));
    } else if boards.is_empty() {
        let _ = writeln!(out, "no boards in USB boot behind the listed gateways.");
    } else {
        for b in &boards {
            let _ = writeln!(
                out,
                "  {}  serial={}  models={}",
                b.path(),
                b.serial.as_deref().unwrap_or("unknown"),
                if b.models.is_empty() {
                    "-".to_string()
                } else {
                    b.models.join(",")
                }
            );
        }
    }
    if boards.is_empty() && !warnings.is_empty() {
        1
    } else {
        0
    }
}

fn run_flash(args: &[String], out: &mut dyn Write) -> i32 {
    let Some(gw) = args.first().filter(|a| !a.starts_with('-')) else {
        eprintln!("atlas controller flash: missing <orion-addr>\n{USAGE}");
        return 2;
    };
    let mut image: Option<PathBuf> = None;
    let mut device: Option<String> = None;
    let mut timeout = Duration::from_secs(300);
    let mut json = false;
    let mut it = args[1..].iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--image" => image = it.next().map(PathBuf::from),
            "--device" | "--board" => device = it.next().cloned(),
            "--timeout" => {
                if let Some(v) = it.next()
                    && let Ok(secs) = v.parse::<u64>()
                {
                    timeout = Duration::from_secs(secs);
                }
            }
            "--json" => json = true,
            other => {
                eprintln!("atlas controller flash: unknown option {other:?}");
                return 2;
            }
        }
    }
    let Some(image) = image else {
        eprintln!("atlas controller flash: --image <file> is required");
        return 2;
    };
    flash_via_gateways(
        std::slice::from_ref(gw),
        &image,
        device.as_deref(),
        timeout,
        json,
        out,
    )
}
