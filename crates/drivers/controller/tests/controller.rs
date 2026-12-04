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

#[test]
fn ipk_archive_builds_loads_and_parses_control_metadata() {
    let dir = std::env::temp_dir().join(format!("atlas-controller-ipk-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ipk_bytes = package::build_ipk(
        "systemcore-orion",
        "0.1.0+d409789e",
        "aarch64",
        "Orion comm core and node logic",
        &[("./usr/bin/orion", b"elf-bytes")],
    )
    .unwrap();
    let ipk_path = dir.join("systemcore-orion.ipk");
    std::fs::write(&ipk_path, &ipk_bytes).unwrap();

    let pkg = package::load_any(&ipk_path).expect("load .ipk");
    assert_eq!(pkg.name, "systemcore-orion");
    assert_eq!(pkg.version, "0.1.0+d409789e");
    assert_eq!(pkg.arch, "aarch64");
    assert_eq!(pkg.components.len(), 1);
    assert_eq!(pkg.components[0].size, ipk_bytes.len() as u64);
    assert_eq!(pkg.component_path(&pkg.components[0]), ipk_path);

    // Corrupt header is refused.
    let bad_path = dir.join("bad.ipk");
    std::fs::write(&bad_path, b"not an ar archive").unwrap();
    assert!(matches!(
        package::load_ipk(&bad_path),
        Err(PackageError::Manifest(_))
    ));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ssh_opkg_status_and_list_installed_parsers_handle_real_output() {
    use atlas_controller::ssh::{
        parse_opkg_list_installed, parse_opkg_status, validate_package_name,
    };

    let status = "\
Package: systemcore-config
Version: 0.1.0
Depends: systemcore-orion, systemcore-lemnos
Status: install user installed
Architecture: aarch64
";
    assert_eq!(
        parse_opkg_status(status, "systemcore-config"),
        Some(Installed {
            name: "systemcore-config".into(),
            version: "0.1.0".into(),
        })
    );
    assert_eq!(parse_opkg_status(status, "other-pkg"), None);
    assert_eq!(
        parse_opkg_status(
            "Package: systemcore-config\nVersion: 0.1.0\nStatus: deinstall ok not-installed\n",
            "systemcore-config"
        ),
        None
    );

    let list = "systemcore-config - 0.1.0\nsystemcore-orion - 0.1.0+d409789e\nbusybox - 1.36.1\n";
    let filtered = parse_opkg_list_installed(list, "systemcore-");
    assert_eq!(filtered.len(), 2);
    assert_eq!(filtered[0].name, "systemcore-config");
    assert_eq!(filtered[1].version, "0.1.0+d409789e");

    assert!(validate_package_name("systemcore-orion").is_ok());
    assert!(validate_package_name("bad; rm -rf /").is_err());

    let cmd = atlas_controller::ssh::build_opkg_install_command(&[
        "/tmp/a.ipk".into(),
        "/tmp/b.ipk".into(),
    ]);
    assert!(cmd.contains("opkg install --force-reinstall --force-downgrade /tmp/a.ipk /tmp/b.ipk"));
    assert!(cmd.contains("systemd-sysusers"));
    assert!(cmd.contains("systemctl daemon-reload"));
    assert!(cmd.contains("systemctl enable \"$svc\""));
    assert!(cmd.contains("systemctl restart \"$svc\""));
    for unit in [
        "orion-comm.service",
        "orion-node.service",
        "lemnosd.service",
        "lemnos-orion.service",
        "atlas-gateway.service",
        "helios-api.service",
    ] {
        assert!(cmd.contains(unit), "missing unit {unit} in {cmd}");
    }
}
