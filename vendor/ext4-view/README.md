# Atlas: this is ext4-view 1.0.0 with one patch

**What.** ext4-view 1.0.0 from crates.io (sha256 `0ecf6379…afd01e6`, the checksum Cargo.lock had), with
META_BLOCK_GROUPS (`meta_bg`) read instead of refused. Atlas's workspace takes it through `[patch.crates-io]`
in the top `Cargo.toml`. Everything else is the release as published, its licenses included (MIT OR Apache-2.0),
less its own `Cargo.lock` and `Cargo.toml.orig` (the workspace's lock is the one used, and the gate fetches every
`Cargo.lock` in the tree).

**Why.** A board's data partition is made `-O meta_bg,^resize_inode` (Lemnos's image-builder contract, Lemnos
87e4f04b docs/slots.md:2245-2249), so its first start can grow it online. Atlas reads the slot out of that
partition (`crates/flash/image`), and 1.0.0, the latest release, refused the filesystem ("unsupported features:
META_BLOCK_GROUPS").

**The change** (`src/superblock.rs`, `src/block_group.rs`):
- `META_BLOCK_GROUPS` leaves the disallowed incompat features.
- The superblock keeps `s_first_data_block`, `s_blocks_per_group` and `s_first_meta_bg` (offset 0x104).
- A block group descriptor's place: descriptor block `n` (of `block_size / desc_size` descriptors) is right
  after the superblock as before when meta_bg is off or `n < s_first_meta_bg`; otherwise it is the first block
  of group `n * descs_per_block`, plus one when that group holds a superblock backup (every group without
  `sparse_super`; with it, groups 0 and 1 and the powers of 3, 5 and 7). This is the kernel's `descriptor_loc`
  and `ext4_bg_has_super`.
- Not handled: `sparse_super2` (its backups are in the two groups `s_backup_bgs` names). mke2fs does not set it
  by default, and the contract does not use it.
- `src/` is byte for byte the upstream form of the patch (`upstream/meta_bg.patch`, `upstream/PR.md`), unit tests
  included. Those tests read `test_data/`, which the published package leaves out, so they run upstream only.
- The checks are rewritten with `checked_rem`/`checked_div`, as upstream's lints ask, and build on its MSRV 1.85.

**Tests** are Atlas's, on real mke2fs/resize2fs images with metadata checksums on (a descriptor read from the
wrong place fails its checksum): `crates/flash/image/tests/all/meta_bg.rs`, covering a filesystem grown past
four meta groups, a meta group whose first group has no superblock backup, one whose first group has one, and
the `s_first_meta_bg` boundary. Each fails on 1.0.0 as released.

**Drop it** when a release reads meta_bg: remove `vendor/ext4-view` and the `[patch.crates-io]` entry.

---

# ext4-view-rs

[![Crates.io](https://img.shields.io/crates/v/ext4-view)](https://crates.io/crates/ext4-view) 
[![Docs.rs](https://docs.rs/ext4-view/badge.svg)](https://docs.rs/ext4-view)
[![codecov.io](https://codecov.io/gh/nicholasbishop/ext4-view-rs/coverage.svg?branch=main)](https://app.codecov.io/gh/nicholasbishop/ext4-view-rs)

This repository provides a Rust crate that allows read-only access to an
[ext4] filesystem. It also works with [ext2] and [ext3] filesystems.
Write access is an explicit non-goal. The crate is `no_std`, so it can
be used in embedded contexts. However, it does require `alloc`.

[ext2]: https://en.wikipedia.org/wiki/Ext2
[ext3]: https://en.wikipedia.org/wiki/Ext3
[ext4]: https://en.wikipedia.org/wiki/Ext4

## Usage

Add the dependency:
```console
cargo add ext4-view
```

Basic example:
```rust
use ext4_view::{Ext4, Metadata};

// Load the filesystem. The data source can be be anything that
// implements the `Ext4Read` trait. The simplest source is a
// `Vec<u8>` containing the whole filesystem.
let fs_data: Vec<u8> = get_fs_data_from_somewhere();
let fs = Ext4::load(Box::new(fs_data))?;

// If the `std` feature is enabled, you can load a filesystem by path:
let fs = Ext4::load_from_path(std::path::Path::new("some-fs.bin"))?;

// The `Ext4` type has methods very similar to `std::fs`:
let path = "/some/file/path";
let file_data: Vec<u8> = fs.read(path)?;
let file_str: String = fs.read_to_string(path)?;
let exists: bool = fs.exists(path)?;
let metadata: Metadata = fs.metadata(path)?;
for entry in fs.read_dir("/some/dir")? {
    let entry = entry?;
    println!("{}", entry.path().display());
}
```

See [`examples/cat.rs`](examples/cat.rs) for an example of using the
`File` interface to read a file in chunks.

## Design Goals

In order of importance:

1. Correct
   * All valid ext2/ext3/ext4 filesystems should be readable.
   * Invalid data should never cause crashes, panics, or non-terminating loops.
   * No `unsafe` code in the main package (it is allowed in dependencies).
   * Well tested.
2. Easy to use
   * The API should follow the conventions of [`std::fs`] where possible.
3. Good performance
   * Performance should not come at the expense of correctness or ease of use.

Non-goals:
* Write support.
* Recovery of corrupt filesystems.

[`std::fs`]: https://doc.rust-lang.org/std/fs/index.html

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE)
or [MIT license](LICENSE-MIT) at your option.

## Contributing

See the [code of conduct] and [contributing.md].

Bug reports and PRs are welcome!

[code of conduct]: docs/code-of-conduct.md
[contributing.md]: docs/contributing.md

## Disclaimer

This project is not an official Google project. It is not supported by
Google and Google specifically disclaims all warranties as to its quality,
merchantability, or fitness for a particular purpose.
