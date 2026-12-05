//! The app's build: the version it reports, the HeliOS board API it speaks, and Tauri's own build step.
//!
//! The board API is HeliOS's `api/board.toml` at the pinned `helios` submodule: its calls (each argument's name,
//! type and whether it is required, and the answer's type) and its shapes are written to
//! `$OUT_DIR/helios_contract.in` for `crate::contract`, so a pin move that changes the API changes what the app
//! checks its calls against.
//!
//! The version is the workspace rule (scripts/version-rule.sh, `atlas_version`): a tagged release
//! sets `ATLAS_VERSION`; a build from a checkout is `<release>-dev.<commit count>+<commit>`. A
//! tree that is not a git checkout reports the release with `-dev`.

use std::path::Path;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=ATLAS_VERSION");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let given = std::env::var("ATLAS_VERSION")
        .ok()
        .filter(|v| !v.is_empty());
    // A given version does not change with a commit, so the commit files are watched only when the
    // version is read from the checkout: watched always, every commit recompiled this crate (the
    // gate gives one, scripts/gate-lib.sh).
    if given.is_none() {
        for file in commit_files(&root) {
            println!("cargo:rerun-if-changed={}", file.display());
        }
    }
    let version = given.unwrap_or_else(|| checkout_version(&root));
    println!("cargo:rustc-env=ATLAS_APP_VERSION={version}");
    // Tauri reads the built UI (`../dist`) when this crate compiles. A checkout where the UI has
    // not been built yet (clippy and the tests run before scripts/ui-gate.sh builds it) gets a
    // page that says so, so the crate always compiles; `bun run build` replaces it.
    let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("../dist");
    if !dist.join("index.html").exists() {
        let _ = std::fs::create_dir_all(&dist);
        let _ = std::fs::write(
            dist.join("index.html"),
            "<!doctype html><title>Atlas</title><p>The UI is not built. Run <code>bun run build</code> in apps/desktop.</p>\n",
        );
    }
    helios_contract(&root);
    tauri_build::build();
}

/// Writes `$OUT_DIR/helios_contract.in` from the pinned `helios/api/board.toml`: `CALLS` and `SHAPES`.
fn helios_contract(root: &Path) {
    let file = root.join("helios/api/board.toml");
    println!("cargo:rerun-if-changed={}", file.display());
    let text = std::fs::read_to_string(&file).unwrap_or_else(|error| {
        panic!(
            "{}: {error} (the helios submodule is not checked out: git submodule update --init helios)",
            file.display()
        )
    });
    let api: toml::Table = text
        .parse()
        .unwrap_or_else(|error| panic!("{}: {error}", file.display()));
    let text_of = |value: &toml::Value, what: &str| -> String {
        value
            .as_str()
            .unwrap_or_else(|| panic!("board.toml: {what} is not a string"))
            .to_owned()
    };
    let mut out = String::from("// Written by build.rs from helios/api/board.toml; do not edit.\n");
    out.push_str("pub const CALLS: &[Call] = &[\n");
    for call in api
        .get("call")
        .and_then(toml::Value::as_array)
        .expect("board.toml has [[call]]s")
    {
        let name = text_of(&call["name"], "a call's name");
        let ok = text_of(&call["ok"], &format!("{name}: ok"));
        out.push_str(&format!(
            "    Call {{ name: {name:?}, ok: {ok:?}, args: &[\n"
        ));
        for arg in call["args"].as_array().expect("a call's args") {
            let arg_name = text_of(&arg["name"], &format!("{name}: an argument's name"));
            let ty = text_of(&arg["type"], &format!("{name}.{arg_name}: type"));
            let required = arg.get("default").is_none();
            out.push_str(&format!(
                "        Arg {{ name: {arg_name:?}, ty: {ty:?}, required: {required} }},\n"
            ));
        }
        out.push_str("    ] },\n");
    }
    out.push_str("];\npub const SHAPES: &[Shape] = &[\n");
    for (name, shape) in api
        .get("shape")
        .and_then(toml::Value::as_table)
        .expect("board.toml has [shape.*]s")
    {
        out.push_str(&format!("    Shape {{ name: {name:?}, fields: &[\n"));
        for field in shape["fields"].as_array().expect("a shape's fields") {
            let field_name = text_of(&field["name"], &format!("{name}: a field's name"));
            let ty = text_of(&field["type"], &format!("{name}.{field_name}: type"));
            out.push_str(&format!("        ({field_name:?}, {ty:?}),\n"));
        }
        out.push_str("    ] },\n");
    }
    out.push_str("];\npub const TOPICS: &[(&str, &str)] = &[\n");
    for topic in api
        .get("topic")
        .and_then(toml::Value::as_array)
        .expect("board.toml has [[topic]]s")
    {
        let name = text_of(&topic["name"], "a topic's name");
        let data = text_of(&topic["data"], &format!("{name}: data"));
        out.push_str(&format!("    ({name:?}, {data:?}),\n"));
    }
    out.push_str("];\n");
    let dest = Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("helios_contract.in");
    std::fs::write(&dest, out).unwrap_or_else(|error| panic!("{}: {error}", dest.display()));
}

/// The files whose change means a new commit: this checkout's own HEAD, the branch file it names
/// and the packed refs. Only files that exist are named: cargo reruns a build script that names a
/// missing file on every build, and in a worktree `<root>/.git` is a file, not a directory, so
/// the old `.git/HEAD` rebuilt this crate in every build of every lane.
fn commit_files(root: &Path) -> Vec<std::path::PathBuf> {
    let git = |arg: &str| {
        Command::new("git")
            .arg("-C")
            .arg(root)
            .args(["rev-parse", "--path-format=absolute", arg])
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| std::path::PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()))
    };
    let (Some(dir), Some(common)) = (git("--git-dir"), git("--git-common-dir")) else {
        return Vec::new();
    };
    let head = dir.join("HEAD");
    let mut files = vec![head.clone(), common.join("packed-refs")];
    if let Some(branch) = std::fs::read_to_string(&head)
        .ok()
        .and_then(|text| text.strip_prefix("ref: ").map(|r| r.trim().to_string()))
    {
        files.push(common.join(branch));
    }
    files.retain(|file| file.is_file());
    files
}

fn checkout_version(root: &Path) -> String {
    let release = std::fs::read_to_string(root.join("Cargo.toml"))
        .ok()
        .and_then(|text| {
            let section = text.split("[workspace.metadata.atlas]").nth(1)?;
            let line = section
                .lines()
                .find(|l| l.trim_start().starts_with("release"))?;
            Some(line.split('"').nth(1)?.to_string())
        })
        .unwrap_or_else(|| {
            env!("CARGO_PKG_VERSION")
                .trim_end_matches("-dev")
                .to_string()
        });
    let git = |args: &[&str]| {
        Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
            .filter(|text| !text.is_empty())
    };
    match (
        git(&["rev-list", "--count", "HEAD"]),
        git(&["rev-parse", "--short=8", "HEAD"]),
    ) {
        (Some(count), Some(commit)) => format!("{release}-dev.{count}+{commit}"),
        _ => format!("{release}-dev"),
    }
}
