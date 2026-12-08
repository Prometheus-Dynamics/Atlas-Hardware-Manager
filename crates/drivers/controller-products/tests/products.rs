//! Tests for controller product catalog scanning, offers, security gating, and install/remove.

use std::path::PathBuf;

use atlas_controller::sim::SimController;
use atlas_controller::{Installed, Installer, Offer, package};
use atlas_controller_products::{ProductError, install, load_entry, offers, remove, scan_catalog};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "atlas-controller-products-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[tokio::test]
async fn scan_offer_install_update_and_remove_sample_product_ipk() {
    let dir = scratch("lifecycle");
    let ipk_v1 = package::build_ipk(
        "sample-vision",
        "1.0.0",
        "aarch64",
        "Sample controller product package",
        &[("./usr/bin/sample-vision", b"#!/bin/sh\necho v1\n")],
    )
    .unwrap();
    let v1_path = dir.join("sample-vision_1.0.0_aarch64.ipk");
    std::fs::write(&v1_path, &ipk_v1).unwrap();
    // Write a detached signature sidecar so security=on accepts it.
    std::fs::write(dir.join("sample-vision_1.0.0_aarch64.ipk.sig"), b"sig").unwrap();

    // Non-controller arch package should be ignored by scan_catalog.
    let x86_ipk = package::build_ipk(
        "host-only-tool",
        "1.0.0",
        "x86_64",
        "Host binary",
        &[("./usr/bin/host", b"x86")],
    )
    .unwrap();
    std::fs::write(dir.join("host-only_1.0.0_x86_64.ipk"), &x86_ipk).unwrap();

    let catalog = scan_catalog(&dir).unwrap();
    assert_eq!(catalog.len(), 1);
    assert_eq!(catalog[0].package.name, "sample-vision");
    assert_eq!(catalog[0].package.version, "1.0.0");
    assert!(catalog[0].signed);

    // Nothing installed yet -> Offer::Install.
    let list = offers(&catalog, &[]);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].offer, Offer::Install { to: "1.0.0".into() });

    // Install with security required succeeds because .sig exists.
    let sim = SimController::new();
    let installed = install(&sim, &catalog[0], true).await.unwrap();
    assert_eq!(
        installed,
        Installed {
            name: "sample-vision".into(),
            version: "1.0.0".into(),
        }
    );

    // Offer against installed -> Current.
    let list = offers(&catalog, std::slice::from_ref(&installed));
    assert_eq!(
        list[0].offer,
        Offer::Current {
            version: "1.0.0".into()
        }
    );

    // Newer version -> Update.
    let ipk_v2 = package::build_ipk(
        "sample-vision",
        "1.1.0",
        "aarch64",
        "Sample controller product package v2",
        &[("./usr/bin/sample-vision", b"#!/bin/sh\necho v2\n")],
    )
    .unwrap();
    let v2_path = dir.join("sample-vision_1.1.0_aarch64.ipk");
    std::fs::write(&v2_path, &ipk_v2).unwrap();
    let entry_v2 = load_entry(&v2_path).unwrap();
    assert!(!entry_v2.signed);

    // Security on refuses unsigned update; security off installs it.
    let err = install(&sim, &entry_v2, true).await.unwrap_err();
    std::assert_matches!(err, ProductError::Unsigned { .. }, "{err:?}");

    let updated = install(&sim, &entry_v2, false).await.unwrap();
    assert_eq!(updated.version, "1.1.0");

    // Remove succeeds.
    remove(&sim).await.unwrap();
    assert_eq!(sim.installed().await.unwrap(), None);

    let _ = std::fs::remove_dir_all(&dir);
}
