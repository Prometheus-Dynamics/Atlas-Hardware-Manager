# Upstream PR, ready to send (not sent)

Opening this on GitHub is the user's call: it posts outside Prometheus-Dynamics. Nothing has been sent.

- Repository: https://github.com/nicholasbishop/ext4-view-rs
- Base: `main` at 9e1420e ("Add FromStr impl for PathBuf"). `src/superblock.rs` and `src/block_group.rs` are
  unchanged there since `ext4-view-v1.0.0`, so the same patch is what `vendor/ext4-view` carries.
- Patch: `meta_bg.patch` beside this file (`git apply meta_bg.patch` at that base).
- Checked at that base: `cargo test --all-features` (88 + 63 + 2 pass), `cargo fmt --check`, `cargo clippy
  --all-features --all-targets` with no new warning in the two files, and `cargo +1.85.0 build` (the MSRV).

---

**Title:** Support the META_BLOCK_GROUPS (meta_bg) incompat feature

**Body:**

Filesystems made with `mke2fs -O meta_bg` (and ones the kernel converts to meta_bg when it grows a filesystem
online past its reserved GDT blocks) are refused today with "unsupported features: META_BLOCK_GROUPS". Reading
them only needs the block group descriptors found in the right place; nothing else in the format changes for a
reader.

This change:

- removes `META_BLOCK_GROUPS` from the disallowed incompat features;
- reads `s_first_data_block`, `s_blocks_per_group` and `s_first_meta_bg` (offset 0x104) into `Superblock`;
- places descriptor block `n` as the kernel's `descriptor_loc` does: right after the superblock when meta_bg is
  off or `n < s_first_meta_bg`; otherwise at the first block of group `n * descs_per_block`, plus one when that
  group holds a superblock backup (`ext4_bg_has_super`: every group without `sparse_super`; with it, groups 0
  and 1 and the powers of 3, 5 and 7).

`sparse_super2` is not handled (its backup groups come from `s_backup_bgs`); it is not set by mke2fs's defaults,
and a filesystem with it and meta_bg would read the wrong backup groups. Happy to add it, or to refuse that
combination, if you prefer.

Tests: unit tests on a superblock with 4 KiB blocks, 64 descriptors per block and 256-block groups cover the
placement without meta_bg, with meta_bg and `sparse_super` (a meta group whose first group has no backup), with
meta_bg and every group backed up, the `s_first_meta_bg` boundary, and `group_has_superblock`. We also read real
images through this change (mke2fs and resize2fs made, metadata checksums on, so a misplaced descriptor fails
its checksum): one grown past four meta groups, both backup cases, and the boundary. Those use mke2fs `-d` and
need no mount; I can add them as `test_data` images if that suits the test setup here.
