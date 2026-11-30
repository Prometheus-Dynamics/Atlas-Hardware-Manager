//! Data partitions with META_BLOCK_GROUPS, the shape a board's data filesystem is made in
//! (`mke2fs -O meta_bg,^resize_inode`) so its first start can grow it online. Each image is
//! made by the real mke2fs (and grown by the real resize2fs), with metadata checksums on, so
//! a block group descriptor read from the wrong place fails its checksum and the load fails.
//! Each test first checks, from the superblock, that the image has the shape it is about.

use std::fs;
use std::path::Path;
use std::process::Command;

use ext4_view::{Ext4, PathBuf as Ext4Path};

use crate::common::{TestDir, noise};

const META_BG: u32 = 0x10;
const SPARSE_SUPER: u32 = 0x1;
const METADATA_CSUM: u32 = 0x400;

/// The superblock fields the tests check the shape by.
struct Shape {
    incompat: u32,
    ro_compat: u32,
    groups: u64,
    first_meta_bg: u32,
    descs_per_block: u64,
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().expect("4 bytes"))
}

fn shape(image: &Path) -> Shape {
    let bytes = fs::read(image).expect("read image");
    let sb = &bytes[1024..2048];
    let blocks = u64::from(le32(sb, 0x4)) | (u64::from(le32(sb, 0x150)) << 32);
    let first_data_block = u64::from(le32(sb, 0x14));
    let per_group = u64::from(le32(sb, 0x20));
    let block_size = 1024u64 << le32(sb, 0x18);
    let incompat = le32(sb, 0x60);
    let desc_size = if incompat & 0x80 != 0 {
        u64::from(u16::from_le_bytes([sb[0xfe], sb[0xff]]))
    } else {
        32
    };
    Shape {
        incompat,
        ro_compat: le32(sb, 0x64),
        groups: (blocks - first_data_block).div_ceil(per_group),
        first_meta_bg: le32(sb, 0x104),
        descs_per_block: block_size / desc_size,
    }
}

fn run(program: &str, args: &[&str]) {
    let out = Command::new(program)
        .args(args)
        .output()
        .unwrap_or_else(|error| panic!("{program} is needed to make the test images: {error}"));
    assert!(
        out.status.success(),
        "{program} {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A 4 KiB-block ext4 of `mib` MiB, groups of 1 MiB (`-g 256`, so a few MiB give many groups),
/// holding `files`, made with `features`.
fn make(dir: &TestDir, mib: u64, features: &str, files: &[(&str, Vec<u8>)]) -> std::path::PathBuf {
    let stage = dir.path().join("stage");
    for (path, bytes) in files {
        let full = stage.join(path);
        fs::create_dir_all(full.parent().expect("parent")).expect("stage dir");
        fs::write(&full, bytes).expect("stage file");
    }
    let image = dir.path().join("data.ext4");
    fs::File::create(&image)
        .expect("image")
        .set_len(mib << 20)
        .expect("size");
    let stage = stage.to_str().expect("utf-8 path").to_string();
    let path = image.to_str().expect("utf-8 path").to_string();
    run(
        "mke2fs",
        &[
            "-q",
            "-F",
            "-t",
            "ext4",
            "-b",
            "4096",
            "-I",
            "256",
            "-m",
            "0",
            "-g",
            "256",
            "-N",
            "256",
            "-O",
            features,
            "-J",
            "size=4",
            "-L",
            "lemnos-data",
            "-d",
            &stage,
            &path,
        ],
    );
    image
}

/// Grows `image` to `mib` MiB the way a first start grows the data partition: the file gets
/// longer, then resize2fs takes the filesystem to its end.
fn grow(image: &Path, mib: u64) {
    let path = image.to_str().expect("utf-8 path");
    run("e2fsck", &["-f", "-y", path]);
    fs::OpenOptions::new()
        .write(true)
        .open(image)
        .expect("image")
        .set_len(mib << 20)
        .expect("grow");
    run("resize2fs", &[path]);
}

/// Writes `bytes` into the (grown) filesystem as `name`, without a mount.
fn write_after(dir: &TestDir, image: &Path, name: &str, bytes: &[u8]) {
    let src = dir.path().join("after");
    fs::write(&src, bytes).expect("staged");
    let cmd = format!("write {} {name}", src.display());
    run(
        "debugfs",
        &["-w", "-R", &cmd, image.to_str().expect("utf-8 path")],
    );
}

fn read_all(image: &Path, files: &[(&str, Vec<u8>)]) {
    let fs = Ext4::load(Box::new(fs::File::open(image).expect("open")))
        .expect("the meta_bg image loads");
    for (path, want) in files {
        let got = fs
            .read(&Ext4Path::try_from(format!("/{path}").as_str()).expect("path"))
            .expect("the file reads");
        assert!(
            got == *want,
            "{path}: {} bytes read, {} written",
            got.len(),
            want.len()
        );
    }
}

fn slot_files() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("slots/example-1.erofs", noise(3 << 20, 7)),
        ("slots/example-1.json", b"{\"schema\":3}".to_vec()),
        ("board/slots/state.env", b"DEFAULT=example-1\n".to_vec()),
    ]
}

/// The contract shape, grown: made small with meta_bg and no resize inode, grown past several
/// meta groups as a first start does, a file written after the grow; every file reads.
#[test]
fn a_meta_bg_data_partition_grown_past_several_meta_groups_reads() {
    let dir = TestDir::new("meta-bg-grown");
    let mut files = slot_files();
    let image = make(&dir, 16, "meta_bg,^resize_inode", &files);
    grow(&image, 200);
    let after = noise(1 << 20, 11);
    write_after(&dir, &image, "after.bin", &after);
    files.push(("after.bin", after));

    let s = shape(&image);
    assert!(s.incompat & META_BG != 0, "meta_bg is on");
    assert!(
        s.ro_compat & METADATA_CSUM != 0,
        "descriptor checksums are on, so a misplaced read fails"
    );
    assert_eq!(
        s.first_meta_bg, 0,
        "every descriptor block is placed by meta group"
    );
    assert!(
        s.groups > 3 * s.descs_per_block,
        "{} groups span four meta groups ({} per block)",
        s.groups,
        s.descs_per_block
    );
    read_all(&image, &files);
}

/// sparse_super (mke2fs's default): a meta group's first group past group 1 that is no power of
/// 3, 5 or 7 has no superblock backup, so its descriptor block is the group's first block.
#[test]
fn meta_groups_whose_first_group_has_no_superblock_backup_read() {
    let dir = TestDir::new("meta-bg-sparse");
    let files = slot_files();
    let image = make(&dir, 160, "meta_bg,^resize_inode", &files);
    let s = shape(&image);
    assert!(
        s.incompat & META_BG != 0 && s.ro_compat & SPARSE_SUPER != 0,
        "meta_bg with sparse_super"
    );
    // Meta group 1 starts at group descs_per_block, an even group: no backup there.
    assert!(s.groups > s.descs_per_block && s.descs_per_block.is_multiple_of(2));
    read_all(&image, &files);
}

/// Without sparse_super every group carries a superblock backup, so each meta group's
/// descriptor block is the block after its first group's backup.
#[test]
fn meta_groups_whose_first_group_has_a_superblock_backup_read() {
    let dir = TestDir::new("meta-bg-full-super");
    let files = slot_files();
    let image = make(&dir, 160, "meta_bg,^resize_inode,^sparse_super", &files);
    let s = shape(&image);
    assert!(
        s.incompat & META_BG != 0 && s.ro_compat & SPARSE_SUPER == 0,
        "meta_bg without sparse_super"
    );
    assert!(s.groups > s.descs_per_block);
    read_all(&image, &files);
}

/// The first_meta_bg boundary: descriptor blocks below `s_first_meta_bg` follow the superblock,
/// the rest are placed by meta group. The kernel's online grow makes such a filesystem when it
/// converts one to meta_bg; offline, resize2fs never does, so the image is the contract shape
/// with first_meta_bg set to 1 by debugfs, and e2fsck then marks the backup descriptor blocks
/// that layout implies as used. e2fsck -fn passes on the result before it is read. (At 1 the
/// two layouts give descriptor block 0 the same place; blocks 1 and up must be read by meta group.)
#[test]
fn descriptors_on_both_sides_of_first_meta_bg_read() {
    let dir = TestDir::new("meta-bg-boundary");
    let files = slot_files();
    let image = make(&dir, 200, "meta_bg,^resize_inode", &files);
    let path = image.to_str().expect("utf-8 path");
    run("debugfs", &["-w", "-R", "ssv first_meta_bg 1", path]);
    // e2fsck fixes the bitmap (exit 1), then finds nothing (exit 0).
    let fixed = Command::new("e2fsck")
        .args(["-f", "-y", path])
        .output()
        .expect("e2fsck");
    assert!(
        matches!(fixed.status.code(), Some(0 | 1)),
        "e2fsck -fy: {}",
        String::from_utf8_lossy(&fixed.stdout)
    );
    run("e2fsck", &["-f", "-n", path]);

    let s = shape(&image);
    assert!(s.incompat & META_BG != 0, "meta_bg is on");
    assert_eq!(s.first_meta_bg, 1, "the boundary is at descriptor block 1");
    assert!(
        s.groups > 2 * s.descs_per_block,
        "descriptor blocks 1 and 2 lie past the boundary"
    );
    read_all(&image, &files);
}
