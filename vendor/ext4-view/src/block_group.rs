// Copyright 2024 Google LLC
//
// Licensed under the Apache License, Version 2.0 <LICENSE-APACHE or
// https://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or https://opensource.org/licenses/MIT>, at your
// option. This file may not be copied, modified, or distributed
// except according to those terms.

use crate::Ext4Read;
use crate::block_index::FsBlockIndex;
use crate::checksum::Checksum;
use crate::error::{CorruptKind, Ext4Error};
use crate::features::{IncompatibleFeatures, ReadOnlyCompatibleFeatures};
use crate::superblock::Superblock;
use crate::util::{read_u16le, read_u32le, u64_from_hilo, usize_from_u32};
use alloc::vec;
use alloc::vec::Vec;

pub(crate) type BlockGroupIndex = u32;

#[derive(Debug)]
pub(crate) struct BlockGroupDescriptor {
    pub(crate) inode_table_first_block: FsBlockIndex,
    checksum: u16,
}

impl BlockGroupDescriptor {
    const BG_CHECKSUM_OFFSET: usize = 0x1e;

    fn from_bytes(superblock: &Superblock, bytes: &[u8]) -> Self {
        const BG_INODE_TABLE_HI_OFFSET: usize = 0x28;

        let bg_inode_table_lo = read_u32le(bytes, 0x8);
        let bg_checksum = read_u16le(bytes, Self::BG_CHECKSUM_OFFSET);

        // Get the high bits of the inode table block.
        let bg_inode_table_hi = if superblock
            .incompatible_features
            .contains(IncompatibleFeatures::IS_64BIT)
        {
            read_u32le(bytes, BG_INODE_TABLE_HI_OFFSET)
        } else {
            0
        };

        let inode_table_first_block =
            u64_from_hilo(bg_inode_table_hi, bg_inode_table_lo);

        Self {
            inode_table_first_block,
            checksum: bg_checksum,
        }
    }

    /// Map from a block group descriptor index to the absolute byte
    /// within the file where the descriptor starts.
    fn get_start_byte(
        sb: &Superblock,
        bgd_index: BlockGroupIndex,
    ) -> Option<u64> {
        let bgd_start_block: u32 = if sb.block_size == 1024 { 2 } else { 1 };
        let bgd_per_block = sb
            .block_size
            .to_u32()
            .checked_div(u32::from(sb.block_group_descriptor_size))?;
        // The descriptor block this descriptor is in, counted from the
        // first one.
        let desc_block = bgd_index.checked_div(bgd_per_block)?;
        let offset_within_block = (bgd_index.checked_rem(bgd_per_block)?)
            .checked_mul(u32::from(sb.block_group_descriptor_size))?;

        let block_index: u64 = if sb
            .incompatible_features
            .contains(IncompatibleFeatures::META_BLOCK_GROUPS)
            && desc_block >= sb.first_meta_bg
        {
            // META_BLOCK_GROUPS: descriptor block `desc_block` describes
            // meta group `desc_block` (the `bgd_per_block` groups from
            // `first_group`), and is stored in that meta group's first
            // group, right after the superblock backup when the group
            // has one (the kernel's `descriptor_loc`).
            let first_group = desc_block.checked_mul(bgd_per_block)?;
            let has_super = u64::from(group_has_superblock(sb, first_group));
            u64::from(sb.first_data_block)
                .checked_add(
                    u64::from(first_group)
                        .checked_mul(u64::from(sb.blocks_per_group))?,
                )?
                .checked_add(has_super)?
        } else {
            // Otherwise the descriptors follow the superblock, block
            // after block.
            u64::from(bgd_start_block).checked_add(u64::from(desc_block))?
        };

        block_index
            .checked_mul(sb.block_size.to_u64())?
            .checked_add(u64::from(offset_within_block))
    }

    /// Read a block group descriptor.
    fn read(
        sb: &Superblock,
        reader: &mut dyn Ext4Read,
        bgd_index: BlockGroupIndex,
    ) -> Result<Self, Ext4Error> {
        // Allocate a byte vec to read the raw data into.
        let block_group_descriptor_size =
            usize::from(sb.block_group_descriptor_size);
        let mut data = vec![0; block_group_descriptor_size];

        let start = Self::get_start_byte(sb, bgd_index)
            .ok_or(CorruptKind::BlockGroupDescriptor(bgd_index))?;
        reader.read(start, &mut data).map_err(Ext4Error::Io)?;

        let block_group_descriptor = Self::from_bytes(sb, &data);

        let has_metadata_checksums = sb
            .read_only_compatible_features
            .contains(ReadOnlyCompatibleFeatures::METADATA_CHECKSUMS);

        // Verify the descriptor checksum.
        if has_metadata_checksums {
            let mut checksum = Checksum::with_seed(sb.checksum_seed);
            checksum.update_u32_le(bgd_index);
            // Up to the checksum field.
            checksum.update(&data[..Self::BG_CHECKSUM_OFFSET]);
            // Zero'd checksum field.
            checksum.update_u16_le(0);
            // Rest of the block group descriptor.
            checksum.update(&data[Self::BG_CHECKSUM_OFFSET + 2..]);
            // Truncate to the lower 16 bits.
            let checksum = u16::try_from(checksum.finalize() & 0xffff).unwrap();

            if checksum != block_group_descriptor.checksum {
                return Err(CorruptKind::BlockGroupDescriptorChecksum(
                    bgd_index,
                )
                .into());
            }
        } else if sb
            .read_only_compatible_features
            .contains(ReadOnlyCompatibleFeatures::GROUP_DESCRIPTOR_CHECKSUMS)
        {
            // TODO: prior to general checksum metadata being added,
            // there was a separate feature just for block group
            // descriptors. Add support for that here.
        }

        Ok(block_group_descriptor)
    }

    /// Read all block group descriptors.
    pub(crate) fn read_all(
        sb: &Superblock,
        reader: &mut dyn Ext4Read,
    ) -> Result<Vec<Self>, Ext4Error> {
        let mut block_group_descriptors =
            Vec::with_capacity(usize_from_u32(sb.num_block_groups));

        for bgd_index in 0..sb.num_block_groups {
            let bgd = Self::read(sb, reader, bgd_index)?;
            block_group_descriptors.push(bgd);
        }

        Ok(block_group_descriptors)
    }
}

/// Whether block group `group` holds a superblock backup: every group
/// without `SPARSE_SUPERBLOCKS`; with it, groups 0 and 1 and the powers
/// of 3, 5 and 7 (the kernel's `ext4_bg_has_super`).
fn group_has_superblock(sb: &Superblock, group: BlockGroupIndex) -> bool {
    if group <= 1
        || !sb
            .read_only_compatible_features
            .contains(ReadOnlyCompatibleFeatures::SPARSE_SUPERBLOCKS)
    {
        return true;
    }
    if group.checked_rem(2) == Some(0) {
        return false;
    }
    [3u32, 5, 7].iter().any(|&base| is_power_of(group, base))
}

/// Whether `n` is `base` raised to some power of at least 1.
fn is_power_of(mut n: u32, base: u32) -> bool {
    while n > 1 && n.checked_rem(base) == Some(0) {
        // OK to unwrap: `base` is not zero, since `n` is a multiple of it.
        n = n.checked_div(base).unwrap();
    }
    n == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 4 KiB-block, 64-bit superblock (64 descriptors per block) with
    /// groups of 256 blocks, from the test superblock.
    fn sb(meta_bg: bool, sparse: bool, first_meta_bg: u32) -> Superblock {
        let data = include_bytes!("../test_data/raw_superblock.bin");
        let mut sb = Superblock::from_bytes(data).unwrap();
        sb.block_size =
            crate::block_size::BlockSize::from_superblock_value(2).unwrap();
        sb.first_data_block = 0;
        sb.blocks_per_group = 256;
        sb.block_group_descriptor_size = 64;
        sb.num_block_groups = 300;
        sb.first_meta_bg = first_meta_bg;
        sb.incompatible_features
            .set(IncompatibleFeatures::META_BLOCK_GROUPS, meta_bg);
        sb.read_only_compatible_features
            .set(ReadOnlyCompatibleFeatures::SPARSE_SUPERBLOCKS, sparse);
        sb
    }

    fn block_of(sb: &Superblock, bgd_index: BlockGroupIndex) -> u64 {
        BlockGroupDescriptor::get_start_byte(sb, bgd_index).unwrap() / 4096
    }

    #[test]
    fn test_descriptor_location_without_meta_bg() {
        let sb = sb(false, true, 0);
        assert_eq!(block_of(&sb, 0), 1);
        assert_eq!(block_of(&sb, 63), 1);
        assert_eq!(block_of(&sb, 64), 2);
        assert_eq!(block_of(&sb, 200), 4);
    }

    #[test]
    fn test_descriptor_location_meta_bg_sparse_super() {
        let sb = sb(true, true, 0);
        // Meta group 0: group 0 has the superblock.
        assert_eq!(block_of(&sb, 5), 1);
        // Meta group 1 starts at group 64 (no backup), 2 at group 128.
        assert_eq!(block_of(&sb, 64), 64 * 256);
        assert_eq!(block_of(&sb, 130), 128 * 256);
        // Offset within the block.
        assert_eq!(
            BlockGroupDescriptor::get_start_byte(&sb, 65).unwrap(),
            64 * 256 * 4096 + 64
        );
    }

    #[test]
    fn test_descriptor_location_meta_bg_every_group_backed_up() {
        let sb = sb(true, false, 0);
        assert_eq!(block_of(&sb, 64), 64 * 256 + 1);
        assert_eq!(block_of(&sb, 192), 192 * 256 + 1);
    }

    #[test]
    fn test_descriptor_location_first_meta_bg_boundary() {
        let sb = sb(true, true, 2);
        // Descriptor blocks 0 and 1 follow the superblock.
        assert_eq!(block_of(&sb, 0), 1);
        assert_eq!(block_of(&sb, 64), 2);
        // Block 2 and up are placed by meta group.
        assert_eq!(block_of(&sb, 128), 128 * 256);
    }

    #[test]
    fn test_group_has_superblock() {
        let sparse = sb(true, true, 0);
        let backed: Vec<u32> = (0..100)
            .filter(|&g| group_has_superblock(&sparse, g))
            .collect();
        assert_eq!(backed, [0, 1, 3, 5, 7, 9, 25, 27, 49, 81]);
        let full = sb(true, false, 0);
        assert!((0..100).all(|g| group_has_superblock(&full, g)));
    }
}
