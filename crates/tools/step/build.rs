//! Builds the STEP reader (src/occt.cpp) against the system's OpenCASCADE when its headers are there, and says
//! so with `cfg(occt)`. Without them the crate still builds: GLB simplification works, and STEP reading says what
//! it needs. Headers from `OCCT_INCLUDE_DIR` or /usr/include/opencascade; libraries from `OCCT_LIB_DIR` or the
//! usual system folders, linked dynamically (OpenCASCADE is LGPL-2.1 with its exception).

use std::path::{Path, PathBuf};

/// The OpenCASCADE libraries the reader uses, each by its 7.8+ name and the name before.
const LIBS: &[&[&str]] = &[
    &["TKDESTEP", "TKXDESTEP"],
    &["TKDEGLTF", "TKRWMesh"],
    &["TKRWMesh"],
    &["TKXCAF"],
    &["TKLCAF"],
    &["TKCAF"],
    &["TKCDF"],
    &["TKMesh"],
    &["TKBRep"],
    &["TKTopAlgo"],
    &["TKGeomBase"],
    &["TKG3d"],
    &["TKG2d"],
    &["TKMath"],
    &["TKernel"],
    &["TKXSBase"],
    &["TKService"],
    &["TKV3d"],
];

fn find_lib(dirs: &[PathBuf], name: &str) -> Option<PathBuf> {
    for dir in dirs {
        let plain = dir.join(format!("lib{name}.so"));
        if plain.exists() {
            return Some(plain);
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut versioned: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(&format!("lib{name}.so.")))
            })
            .collect();
        versioned.sort_by_key(|p| p.as_os_str().len());
        if let Some(first) = versioned.into_iter().next() {
            return Some(first);
        }
    }
    None
}

fn main() {
    println!("cargo::rustc-check-cfg=cfg(occt)");
    println!("cargo::rerun-if-changed=src/occt.cpp");
    println!("cargo::rerun-if-env-changed=OCCT_INCLUDE_DIR");
    println!("cargo::rerun-if-env-changed=OCCT_LIB_DIR");
    let include = std::env::var_os("OCCT_INCLUDE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/usr/include/opencascade"));
    if !include.join("STEPCAFControl_Reader.hxx").exists() || !cfg!(target_os = "linux") {
        // No headers: STEP reading is left out (`atlas-step reads-step` says so); simplifying works the same.
        return;
    }
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(dir) = std::env::var_os("OCCT_LIB_DIR") {
        dirs.push(dir.into());
    }
    for dir in [
        "/usr/lib64",
        "/usr/lib/x86_64-linux-gnu",
        "/usr/lib/aarch64-linux-gnu",
        "/usr/lib",
    ] {
        dirs.push(Path::new(dir).to_path_buf());
    }
    let mut found = Vec::new();
    for names in LIBS {
        match names.iter().find_map(|n| find_lib(&dirs, n)) {
            Some(lib) if !found.contains(&lib) => found.push(lib),
            Some(_) => {}
            // A library missing: STEP reading is left out, as with no headers.
            None => return,
        }
    }
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .include(&include)
        .warnings(false)
        .file("src/occt.cpp")
        .compile("atlas_step_occt");
    for lib in found {
        println!("cargo::rustc-link-arg={}", lib.display());
    }
    println!("cargo::rustc-link-lib=stdc++");
    println!("cargo::rustc-cfg=occt");
}
