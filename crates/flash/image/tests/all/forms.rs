//! Slots read from an .img.xz and from a plain .img: the file, the manifest and
//! the boot files come back byte for byte, the root hash is the manifest's, and
//! the scratch directory holds only the data spool while the image lives.

use crate::common;
use std::io::Read;

use atlas_image::{ImageError, Options, open};
use common::*;
use sha2::{Digest, Sha256};

fn read_all(mut reader: Box<dyn Read>) -> Vec<u8> {
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes).expect("read");
    bytes
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn check_alpha(path: &std::path::Path, scratch: &std::path::Path) {
    let image = open(path, scratch, &["alpha"], &Options::default()).expect("open");
    let names: Vec<&str> = image.partitions().iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["data"]);

    let slot = image.slot("alpha").expect("slot");
    assert_eq!(
        slot.root_hash(),
        alpha_root(),
        "the manifest's root is the tree's root"
    );
    assert_eq!(slot.image_size(), alpha_file().len() as u64);
    // The four verity values, as the manifest gives them: salt, four data blocks,
    // the tree after them.
    let verity = slot.verity();
    assert_eq!(verity.root_hash, alpha_root());
    assert_eq!(verity.salt, SALT);
    assert_eq!(verity.data_blocks, 4);
    assert_eq!(verity.hash_offset, 4 * BLOCK as u64);
    assert_eq!(read_all(slot.rootfs().expect("rootfs")), alpha_file());
    // Read again: a bundle writer reads the slot twice.
    assert_eq!(read_all(slot.rootfs().expect("rootfs")), alpha_file());

    let listed: Vec<String> = slot.boot_files().into_iter().map(|f| f.path).collect();
    assert_eq!(
        listed,
        [
            "Image",
            "board.dtb",
            "cmdline.txt",
            "initramfs.cpio.gz",
            "overlays/one.dtbo",
            "slot.json"
        ]
    );
    for (path, bytes) in alpha_boot() {
        assert_eq!(
            read_all(slot.boot_file(path).expect("boot file")),
            bytes,
            "{path}"
        );
    }
    // slot.json in the boot list is the manifest exactly as the image holds it.
    assert_eq!(
        read_all(slot.boot_file("slot.json").expect("slot.json")),
        slot.manifest_json().as_bytes()
    );
    for entry in slot.boot_files() {
        let bytes = read_all(slot.boot_file(&entry.path).expect("boot file"));
        assert_eq!(entry.size, bytes.len() as u64, "{}", entry.path);
        assert_eq!(entry.sha256, hex(&bytes), "{}", entry.path);
    }
    assert!(image.slot("beta").is_err(), "beta was not asked for");
}

#[test]
fn a_slot_from_an_xz_image_gives_its_parts_byte_for_byte() {
    let dir = TestDir::new("alpha-xz");
    let scratch = TestDir::new("alpha-xz-scratch");
    let path = dir.write("first-flash.img.xz", &xz(&image_disk()));
    check_alpha(&path, scratch.path());
}

#[test]
fn a_slot_from_a_plain_img_gives_the_same_parts() {
    let dir = TestDir::new("alpha-img");
    let scratch = TestDir::new("alpha-img-scratch");
    let path = dir.write("first-flash.img", &image_disk());
    check_alpha(&path, scratch.path());
}

#[test]
fn two_slots_from_one_read_do_not_mix() {
    let dir = TestDir::new("two");
    let scratch = TestDir::new("two-scratch");
    let path = dir.write("first-flash.img.xz", &xz(&image_disk()));
    let image = open(
        &path,
        scratch.path(),
        &["alpha", "beta"],
        &Options::default(),
    )
    .expect("open");
    let beta = image.slot("beta").expect("beta");
    assert_eq!(beta.root_hash(), beta_root());
    assert_eq!(read_all(beta.rootfs().expect("rootfs")), beta_file());
    let listed: Vec<String> = beta.boot_files().into_iter().map(|f| f.path).collect();
    assert_eq!(listed, ["cmdline.txt", "slot.json"]);
    assert_eq!(
        read_all(beta.boot_file("cmdline.txt").expect("cmdline")),
        beta_boot()[0].1
    );
    let alpha = image.slot("alpha").expect("alpha");
    assert_eq!(alpha.root_hash(), alpha_root());
}

#[test]
fn only_the_data_spool_is_kept_while_the_image_lives() {
    let dir = TestDir::new("spool-kept");
    let scratch = TestDir::new("spool-kept-scratch");
    let path = dir.write("first-flash.img.xz", &xz(&image_disk()));
    let image = open(&path, scratch.path(), &["alpha"], &Options::default()).expect("open");
    let inside: Vec<String> = std::fs::read_dir(image.scratch_dir())
        .expect("scratch")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(inside, ["data.img"]);
    drop(image);
    assert!(
        scratch.entries().is_empty(),
        "left behind: {:?}",
        scratch.entries()
    );
}

#[test]
fn a_read_that_fails_part_way_leaves_no_scratch_behind() {
    let dir = TestDir::new("fail-clean");
    let scratch = TestDir::new("fail-clean-scratch");
    let whole = xz(&image_disk());
    let path = dir.write("cut.img.xz", &whole[..whole.len() / 2]);
    let error = open(&path, scratch.path(), &["alpha"], &Options::default()).unwrap_err();
    assert!(
        matches!(error, ImageError::Truncated(_) | ImageError::Decode(_)),
        "{error}"
    );
    assert!(
        scratch.entries().is_empty(),
        "left behind: {:?}",
        scratch.entries()
    );
}

#[test]
fn a_slot_the_image_does_not_have_is_refused_at_open() {
    let dir = TestDir::new("missing-slot");
    let scratch = TestDir::new("missing-slot-scratch");
    let path = dir.write("first-flash.img", &image_disk());
    let error = open(&path, scratch.path(), &["gamma"], &Options::default()).unwrap_err();
    std::assert_matches!(error, ImageError::Missing(_), "{error}");
    assert!(scratch.entries().is_empty());
}

#[test]
fn a_bad_slot_id_is_refused_before_anything_is_made() {
    let dir = TestDir::new("bad-id");
    let scratch = TestDir::new("bad-id-scratch");
    let path = dir.write("first-flash.img", &image_disk());
    for id in ["../alpha", "", "a/b", ".."] {
        let error = open(&path, scratch.path(), &[id], &Options::default()).unwrap_err();
        assert!(
            matches!(error, ImageError::InvalidName(_)),
            "{id:?}: {error}"
        );
    }
    assert!(scratch.entries().is_empty());
}

#[test]
fn an_image_with_no_partition_labelled_as_the_data_partition_is_refused_saying_what_it_holds() {
    let dir = TestDir::new("no-data");
    let scratch = TestDir::new("no-data-scratch");
    // A GPT partition NAMED data whose filesystem carries another label: the name decides nothing.
    let other = data_labelled("something-else");
    let disk = gpt_disk(&[Part {
        name: "data",
        first_lba: 2048,
        bytes: &other,
    }]);
    let path = dir.write("unlabelled.img", &disk);
    let error = open(&path, scratch.path(), &["alpha"], &Options::default()).unwrap_err();
    std::assert_matches!(error, ImageError::Layout(_), "{error}");
    let words = error.to_string();
    assert!(words.contains("labelled \"lemnos-data\""), "{words}");
    assert!(
        words.contains("partition 1 (named \"data\", ext, labelled \"something-else\")"),
        "{words}"
    );
    assert!(scratch.entries().is_empty());
}

#[test]
fn a_partition_is_the_data_partition_by_its_filesystem_s_label_whatever_the_table_calls_it() {
    let dir = TestDir::new("by-label");
    let scratch = TestDir::new("by-label-scratch");
    let disk = gpt_disk(&[Part {
        name: "rootfs",
        first_lba: 2048,
        bytes: DATA_FIXTURE,
    }]);
    let path = dir.write("named-rootfs.img", &disk);
    let image = open(&path, scratch.path(), &["alpha"], &Options::default()).expect("read");
    assert_eq!(image.slot("alpha").expect("alpha").id(), "alpha");
}

/// The Raze's disk as Gaia writes it: an MBR, partition 1 a FAT with no label (type 0x0c),
/// partition 2 the data filesystem (type 0x83).
fn raze_like_disk() -> Vec<u8> {
    let boot = fat_partition(None, 64 * 1024);
    mbr_disk(&[
        MbrPart {
            kind: 0x0C,
            first_lba: 2048,
            bytes: &boot,
        },
        MbrPart {
            kind: 0x83,
            first_lba: 4096,
            bytes: DATA_FIXTURE,
        },
    ])
}

#[test]
fn an_mbr_image_is_read_and_its_data_partition_is_found_by_label() {
    let dir = TestDir::new("mbr");
    let disk = raze_like_disk();
    for (name, bytes) in [("mbr.img", disk.clone()), ("mbr.img.xz", xz(&disk))] {
        let scratch = TestDir::new("mbr-scratch");
        let path = dir.write(name, &bytes);
        let image = open(
            &path,
            scratch.path(),
            &["alpha", "beta"],
            &Options::default(),
        )
        .unwrap_or_else(|error| panic!("{name}: {error}"));
        let alpha = image.slot("alpha").expect("alpha");
        assert_eq!(alpha.root_hash(), alpha_root(), "{name}");
        let mut file = Vec::new();
        alpha
            .rootfs()
            .expect("rootfs")
            .read_to_end(&mut file)
            .expect("read");
        assert_eq!(file, alpha_file(), "{name}");
        // The partitions are reported with their places; an MBR names none.
        assert_eq!(image.partitions().len(), 2, "{name}");
        assert!(
            image.partitions().iter().all(|p| p.name.is_empty()),
            "{name}"
        );
        // The first-flash pass reads the same disk: the board and its slots.
        let probe = atlas_image::probe_board(&path, scratch.path())
            .unwrap_or_else(|error| panic!("{name}: probe: {error}"));
        assert_eq!(probe.slots, ["alpha", "beta"], "{name}");
        drop(image);
    }
}

#[test]
fn an_mbr_image_with_no_or_two_labelled_data_partitions_is_refused_by_name() {
    let dir = TestDir::new("mbr-refused");
    let scratch = TestDir::new("mbr-refused-scratch");
    let boot = fat_partition(None, 64 * 1024);
    let other = data_labelled("other");
    // None: the listing says each partition's number, type byte, filesystem and label.
    let none = mbr_disk(&[
        MbrPart {
            kind: 0x0C,
            first_lba: 2048,
            bytes: &boot,
        },
        MbrPart {
            kind: 0x83,
            first_lba: 4096,
            bytes: &other,
        },
    ]);
    let path = dir.write("none.img", &none);
    let error = open(&path, scratch.path(), &["alpha"], &Options::default()).unwrap_err();
    let words = error.to_string();
    std::assert_matches!(error, ImageError::Layout(_), "{words}");
    assert!(
        words.contains("partition 1 (type 0x0c, vfat, no label), partition 2 (type 0x83, ext, labelled \"other\")"),
        "{words}"
    );
    // Two: never the first, never the second; refused, naming both.
    let two = mbr_disk(&[
        MbrPart {
            kind: 0x83,
            first_lba: 2048,
            bytes: DATA_FIXTURE,
        },
        MbrPart {
            kind: 0x83,
            first_lba: 4096,
            bytes: DATA_FIXTURE,
        },
    ]);
    let path = dir.write("two.img", &two);
    let error = open(&path, scratch.path(), &["alpha"], &Options::default()).unwrap_err();
    let words = error.to_string();
    assert!(
        words.contains(
            "two partitions' filesystems are labelled \"lemnos-data\": partition 1 and partition 2"
        ),
        "{words}"
    );
    assert!(scratch.entries().is_empty());
}

#[test]
fn an_extended_partition_and_a_disk_with_no_table_are_refused() {
    let dir = TestDir::new("mbr-table");
    let scratch = TestDir::new("mbr-table-scratch");
    let extended = mbr_disk(&[MbrPart {
        kind: 0x05,
        first_lba: 2048,
        bytes: DATA_FIXTURE,
    }]);
    let path = dir.write("extended.img", &extended);
    let error = open(&path, scratch.path(), &["alpha"], &Options::default()).unwrap_err();
    assert!(error.to_string().contains("extended partition"), "{error}");
    let blank = dir.write("blank.img", &vec![0u8; 4 << 20]);
    let error = open(&blank, scratch.path(), &["alpha"], &Options::default()).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("no GPT header at LBA 1 and no MBR partition table"),
        "{error}"
    );
}

#[test]
fn every_scheme_a_board_declares_has_a_reader_that_reads_a_disk_of_it() {
    // The boards' own layouts: `scheme = "..."` under [layout]; a board that states none is GPT
    // (Gaia's default). A board whose scheme has no disk here fails this test, not a bench.
    let boards =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../helios/devices/boards");
    let mut schemes = std::collections::BTreeMap::new();
    for entry in std::fs::read_dir(&boards).expect("the boards") {
        let file = entry.expect("a board").path().join("board.toml");
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let scheme = text
            .lines()
            .filter_map(|line| line.trim().strip_prefix("scheme"))
            .filter_map(|rest| rest.trim_start().strip_prefix('='))
            .map(|value| value.trim().trim_matches('"').to_owned())
            .next()
            .unwrap_or_else(|| "gpt".to_owned());
        schemes.entry(scheme).or_insert_with(Vec::new).push(file);
    }
    assert!(
        schemes.contains_key("mbr"),
        "the Raze declares mbr: {schemes:?}"
    );
    let dir = TestDir::new("schemes");
    for (scheme, boards) in &schemes {
        let disk = match scheme.as_str() {
            "gpt" => image_disk(),
            "mbr" => raze_like_disk(),
            other => panic!("no reader test for the scheme {other:?}, which {boards:?} declare"),
        };
        let scratch = TestDir::new("schemes-scratch");
        let path = dir.write(&format!("{scheme}.img"), &disk);
        let image = open(&path, scratch.path(), &["alpha"], &Options::default())
            .unwrap_or_else(|error| panic!("a {scheme} disk ({boards:?}): {error}"));
        assert_eq!(image.slot("alpha").expect("alpha").id(), "alpha");
    }
}

#[test]
fn a_boot_file_that_is_not_its_name_is_refused() {
    let dir = TestDir::new("tampered");
    let scratch = TestDir::new("tampered-scratch");
    // The Image blob's blocks in the fixture (debugfs: blocks 72 to 111, 1 KiB
    // each). The pattern repeats, so a search would find other copies; the offset
    // is checked against the expected bytes before one is flipped.
    let blob_at = 72 * 1024;
    assert_eq!(
        &DATA_FIXTURE[blob_at..blob_at + 64],
        &pattern(40_000, 3)[..64],
        "the fixture's Image blob is not where the test expects"
    );
    let mut disk = image_disk();
    disk[2048 * 512 + blob_at + 10] ^= 0x01;
    let path = dir.write("tampered.img", &disk);
    let error = open(&path, scratch.path(), &["alpha"], &Options::default()).unwrap_err();
    std::assert_matches!(error, ImageError::Malformed(_), "{error}");
    assert!(scratch.entries().is_empty());
}

#[test]
fn the_spool_cap_refuses_the_data_partition_before_spooling_it() {
    let dir = TestDir::new("cap-spool");
    let scratch = TestDir::new("cap-spool-scratch");
    let path = dir.write("first-flash.img", &image_disk());
    let options = Options {
        max_spool_bytes: 64 * 1024,
        ..Options::default()
    };
    let error = open(&path, scratch.path(), &["alpha"], &options).unwrap_err();
    std::assert_matches!(error, ImageError::Limit(_), "{error}");
    assert!(scratch.entries().is_empty());
}

#[test]
fn the_boot_file_caps_refuse_a_big_file_and_a_big_total() {
    let dir = TestDir::new("cap-boot");
    let scratch = TestDir::new("cap-boot-scratch");
    let path = dir.write("first-flash.img", &image_disk());
    let per_file = Options {
        max_file_bytes: 1000,
        ..Options::default()
    };
    let error = open(&path, scratch.path(), &["alpha"], &per_file).unwrap_err();
    std::assert_matches!(error, ImageError::Limit(_), "{error}");
    let total = Options {
        max_boot_bytes: 20_000,
        ..Options::default()
    };
    let error = open(&path, scratch.path(), &["alpha"], &total).unwrap_err();
    std::assert_matches!(error, ImageError::Limit(_), "{error}");
    assert!(scratch.entries().is_empty());
}

/// A slot installed from a signed bundle keeps its slot.sig as `slots/<id>.sig`: the reader gives it back
/// byte for byte (the 108-byte record; the board judges it). An unsigned slot has none.
#[test]
fn the_kept_signature_is_given_back_as_the_image_holds_it_and_an_unsigned_slot_has_none() {
    let dir = TestDir::new("kept-sig");
    let scratch = TestDir::new("kept-sig-scratch");
    let path = dir.write("first-flash.img", &image_disk());
    let image = open(
        &path,
        scratch.path(),
        &["alpha", "beta"],
        &Options::default(),
    )
    .expect("open");
    let alpha = image.slot("alpha").expect("alpha");
    let signature = alpha.signature().expect("alpha keeps one");
    assert_eq!(signature.len(), 108);
    assert_eq!(&signature[..8], b"LMNSSIG1");
    assert_eq!(image.slot("beta").expect("beta").signature(), None);
    // The manifest's boot files: the boot list without slot.json.
    let paths: Vec<String> = alpha
        .manifest_boot_files()
        .into_iter()
        .map(|entry| entry.path)
        .collect();
    assert_eq!(
        paths,
        [
            "Image",
            "board.dtb",
            "cmdline.txt",
            "initramfs.cpio.gz",
            "overlays/one.dtbo"
        ]
    );
    assert!(
        alpha
            .boot_files()
            .iter()
            .any(|entry| entry.path == "slot.json")
    );
}

#[test]
fn a_partition_is_given_back_by_its_label_byte_for_byte_and_a_missing_or_oversized_one_is_refused()
{
    let dir = TestDir::new("partition-bytes");
    // The table's name for it decides nothing: the label on its filesystem does.
    let boot = fat_partition(Some("LEMNOS-BOOT"), 96 * 1024);
    let disk = gpt_disk(&[
        Part {
            name: "firmware",
            first_lba: 2048,
            bytes: &boot,
        },
        Part {
            name: "data",
            first_lba: 4096,
            bytes: DATA_FIXTURE,
        },
    ]);
    for (name, bytes) in [("raw.img", disk.clone()), ("xz.img.xz", xz(&disk))] {
        let image = dir.write(name, &bytes);
        let read =
            atlas_image::partition_bytes_labelled(&image, dir.path(), "LEMNOS-BOOT", 1 << 20)
                .expect("the boot partition is read");
        assert_eq!(read, boot, "{name}");
        let missing = atlas_image::partition_bytes_labelled(&image, dir.path(), "NOPE", 1 << 20);
        assert!(
            matches!(&missing, Err(error) if error.to_string().contains("the image has no partition whose filesystem is labelled \"NOPE\"")),
            "{missing:?}"
        );
        let large = atlas_image::partition_bytes_labelled(&image, dir.path(), "LEMNOS-BOOT", 1024);
        assert!(
            matches!(&large, Err(error) if error.to_string().contains("more than")),
            "{large:?}"
        );
        // Nothing is left behind in the scratch parent.
        assert_eq!(dir.entries(), [name.to_owned()], "{name}");
        std::fs::remove_file(image).expect("the image is removed");
    }
}

#[test]
fn an_mbr_image_gives_its_boot_partition_by_its_label_and_one_built_before_the_label_is_refused() {
    let dir = TestDir::new("partition-bytes-mbr");
    let boot = fat_partition(Some("LEMNOS-BOOT"), 64 * 1024);
    let labelled = mbr_disk(&[
        MbrPart {
            kind: 0x0C,
            first_lba: 2048,
            bytes: &boot,
        },
        MbrPart {
            kind: 0x83,
            first_lba: 4096,
            bytes: DATA_FIXTURE,
        },
    ]);
    let image = dir.write("labelled.img", &labelled);
    let read = atlas_image::partition_bytes_labelled(&image, dir.path(), "LEMNOS-BOOT", 1 << 20)
        .expect("the boot partition is read");
    assert_eq!(read, boot);
    std::fs::remove_file(image).expect("the image is removed");
    // An image from before the label: its boot FAT has none, and the refusal lists what it holds.
    let image = dir.write("mbr.img", &raze_like_disk());
    let error = atlas_image::partition_bytes_labelled(&image, dir.path(), "LEMNOS-BOOT", 1 << 20)
        .unwrap_err();
    let words = error.to_string();
    assert!(
        words.contains("the image has no partition whose filesystem is labelled \"LEMNOS-BOOT\""),
        "{words}"
    );
    assert!(
        words.contains("partition 1 (type 0x0c, vfat, no label)"),
        "{words}"
    );
    assert_eq!(dir.entries(), ["mbr.img".to_owned()]);
}

#[test]
fn a_partition_by_its_gpt_name_the_lookup_before_labels_is_given_back_byte_for_byte_and_a_missing_or_oversized_one_is_refused()
 {
    let dir = TestDir::new("partition-bytes-named");
    let boot = noise(96 * 1024, 7);
    let disk = gpt_disk(&[
        Part {
            name: "boot",
            first_lba: 2048,
            bytes: &boot,
        },
        Part {
            name: "data",
            first_lba: 4096,
            bytes: DATA_FIXTURE,
        },
    ]);
    for (name, bytes) in [("raw.img", disk.clone()), ("xz.img.xz", xz(&disk))] {
        let image = dir.write(name, &bytes);
        let read = atlas_image::partition_bytes_named(&image, dir.path(), "boot", 1 << 20)
            .expect("the boot partition is read");
        assert_eq!(read, boot, "{name}");
        let missing = atlas_image::partition_bytes_named(&image, dir.path(), "nope", 1 << 20);
        assert!(
            matches!(&missing, Err(error) if error.to_string().contains("no \"nope\" partition")),
            "{missing:?}"
        );
        let large = atlas_image::partition_bytes_named(&image, dir.path(), "boot", 1024);
        assert!(
            matches!(&large, Err(error) if error.to_string().contains("more than")),
            "{large:?}"
        );
        // Nothing is left behind in the scratch parent.
        assert_eq!(dir.entries(), [name.to_owned()], "{name}");
        std::fs::remove_file(image).expect("the image is removed");
    }
}

#[test]
fn a_named_partition_of_an_mbr_image_is_refused_since_an_mbr_names_none() {
    let dir = TestDir::new("partition-bytes-named-mbr");
    let image = dir.write("mbr.img", &raze_like_disk());
    let error =
        atlas_image::partition_bytes_named(&image, dir.path(), "boot", 1 << 20).unwrap_err();
    let words = error.to_string();
    assert!(
        words.contains("an MBR, which names no partition"),
        "{words}"
    );
    assert!(
        words.contains("partition 1 (type 0x0c, not read)"),
        "{words}"
    );
    assert_eq!(dir.entries(), ["mbr.img".to_owned()]);
}
