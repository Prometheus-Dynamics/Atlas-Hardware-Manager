//! The package reader, the offer, and the controller calls, on the fixture package and the
//! simulated controller.

use std::path::{Path, PathBuf};

use atlas_controller::sim::SimController;
use atlas_controller::{Controller, InstallError, Installed, Offer, PackageError, offer, package};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/systemcore-package")
}

/// A copy of the fixture the test may change.
fn copy_of_fixture(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-controller-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("payload/usr/bin")).unwrap();
    std::fs::copy(fixture().join("manifest.json"), dir.join("manifest.json")).unwrap();
    for file in ["atlas-gateway", "orion-node"] {
        std::fs::copy(
            fixture().join("payload/usr/bin").join(file),
            dir.join("payload/usr/bin").join(file),
        )
        .unwrap();
    }
    dir
}

#[test]
fn the_fixture_package_reads_and_every_payload_file_checks() {
    let pkg = package::load(&fixture()).expect("the fixture reads");
    assert_eq!(pkg.name, "systemcore-atlas");
    assert_eq!(pkg.version, "0.1.0");
    assert_eq!(pkg.arch, "aarch64");
    let names: Vec<&str> = pkg.components.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["orion-node", "atlas-gateway"]);
}

#[test]
fn a_payload_file_with_the_wrong_digest_refuses_the_whole_package() {
    let dir = copy_of_fixture("digest");
    // Same size as the manifest's 28 bytes, different content: only the digest can tell.
    let tampered = b"fixture atlas-gateway 0.1.9\n";
    assert_eq!(tampered.len(), 28);
    std::fs::write(dir.join("payload/usr/bin/atlas-gateway"), tampered).unwrap();
    let error = package::load(&dir).unwrap_err();
    assert!(
        matches!(&error, PackageError::Mismatch { path, why } if path == "usr/bin/atlas-gateway" && why.starts_with("sha256")),
        "{error:?}"
    );
}

#[test]
fn a_payload_file_of_the_wrong_size_is_refused_before_its_digest_is_read() {
    let dir = copy_of_fixture("size");
    std::fs::write(dir.join("payload/usr/bin/orion-node"), b"short").unwrap();
    let error = package::load(&dir).unwrap_err();
    assert!(
        matches!(&error, PackageError::Mismatch { why, .. } if why.contains("bytes")),
        "{error:?}"
    );
}

#[test]
fn a_manifest_of_another_schema_is_not_read() {
    let dir = copy_of_fixture("schema");
    let text = std::fs::read_to_string(dir.join("manifest.json")).unwrap();
    std::fs::write(
        dir.join("manifest.json"),
        text.replace("urn:atlas:controller-package:1", "urn:other:1"),
    )
    .unwrap();
    assert!(matches!(
        package::load(&dir),
        Err(PackageError::Manifest(_))
    ));
}

#[test]
fn the_offer_is_install_update_or_current() {
    let pkg = package::load(&fixture()).unwrap();
    assert_eq!(offer(None, &pkg), Offer::Install { to: "0.1.0".into() });
    let same = Installed {
        name: "systemcore-atlas".into(),
        version: "0.1.0".into(),
    };
    assert_eq!(
        offer(Some(&same), &pkg),
        Offer::Current {
            version: "0.1.0".into()
        }
    );
    let older = Installed {
        name: "systemcore-atlas".into(),
        version: "0.0.9".into(),
    };
    assert_eq!(
        offer(Some(&older), &pkg),
        Offer::Update {
            from: "0.0.9".into(),
            to: "0.1.0".into()
        }
    );
}

#[tokio::test]
async fn install_then_remove_on_the_simulated_controller() {
    let pkg = package::load(&fixture()).unwrap();
    let sim = SimController::new();
    let controller = Controller::new(sim.clone());

    assert_eq!(
        controller.offer(&pkg).await.unwrap(),
        Offer::Install { to: "0.1.0".into() }
    );
    let installed = controller.install(&pkg).await.unwrap();
    assert_eq!(installed.version, "0.1.0");
    assert_eq!(sim.components(), ["orion-node", "atlas-gateway"]);
    assert_eq!(
        controller.offer(&pkg).await.unwrap(),
        Offer::Current {
            version: "0.1.0".into()
        }
    );

    controller.remove().await.unwrap();
    assert_eq!(controller.installed().await.unwrap(), None);
    assert!(sim.components().is_empty());
}

#[tokio::test]
async fn a_refusal_leaves_the_controller_as_it_was() {
    let pkg = package::load(&fixture()).unwrap();
    let sim = SimController::with_installed(Installed {
        name: "systemcore-atlas".into(),
        version: "0.0.9".into(),
    });
    sim.refuse("disk full");
    let controller = Controller::new(sim.clone());

    let error = controller.install(&pkg).await.unwrap_err();
    assert_eq!(error, InstallError::Refused("disk full".into()));
    assert_eq!(
        controller.installed().await.unwrap().map(|i| i.version),
        Some("0.0.9".into())
    );
    assert_eq!(sim.installs(), 0);
}
