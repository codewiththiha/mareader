//! RAR 3.x/4.x LZSS base/extra-bit tables and Huffman code-table parser.

use crate::Error;
use crate::bits::{BitReader, HuffmanTable};

pub(crate) const PRECODE_SIZE: usize = 20;
pub(crate) const MAIN_SIZE: usize = 299;
pub(crate) const OFFSET_SIZE: usize = 60;
pub(crate) const LOW_OFFSET_SIZE: usize = 17;
pub(crate) const LENGTH_SIZE: usize = 28;
pub(crate) const HUFF_TABLE_SIZE: usize = MAIN_SIZE + OFFSET_SIZE + LOW_OFFSET_SIZE + LENGTH_SIZE;

pub(crate) const SHORT_BASE: [u32; 8] = [0, 4, 8, 16, 32, 64, 128, 192];
pub(crate) const SHORT_EXTRA_BITS: [u8; 8] = [2, 2, 3, 4, 5, 6, 6, 6];

pub(crate) const LENGTH_BASE: [u32; 28] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 12, 14, 16, 20, 24, 28, 32, 40, 48, 56, 64, 80, 96, 112, 128,
    160, 192, 224,
];
pub(crate) const LENGTH_EXTRA_BITS: [u8; 28] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5,
];

pub(crate) const OFFSET_BASE: [u32; 60] = [
    0, 1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128, 192, 256, 384, 512, 768, 1024, 1536,
    2048, 3072, 4096, 6144, 8192, 12288, 16384, 24576, 32768, 49152, 65536, 98304, 131072, 196608,
    262144, 327680, 393216, 458752, 524288, 589824, 655360, 720896, 786432, 851968, 917504, 983040,
    1048576, 1310720, 1572864, 1835008, 2097152, 2359296, 2621440, 2883584, 3145728, 3407872,
    3670016, 3932160,
];
pub(crate) const OFFSET_EXTRA_BITS: [u8; 60] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13, 14, 14, 15, 15, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 18, 18, 18, 18, 18,
    18, 18, 18, 18, 18, 18, 18,
];

pub(crate) struct Rar4Trees {
    pub main: HuffmanTable,
    pub offset: HuffmanTable,
    pub low_offset: HuffmanTable,
    pub length: HuffmanTable,
}

pub(crate) fn parse_lz_tables(
    br: &mut BitReader,
    lengths: &mut [u8; HUFF_TABLE_SIZE],
) -> Result<Rar4Trees, Error> {
    let keep_old = br.read_bits(1)? != 0;
    if !keep_old {
        *lengths = [0; HUFF_TABLE_SIZE];
    }

    let mut precode = [0u8; PRECODE_SIZE];
    let mut i = 0usize;
    while i < PRECODE_SIZE {
        let v = br.read_bits(4)? as u8;
        if v == 0x0F {
            let run = br.read_bits(4)? as usize;
            if run == 0 {
                if let Some(slot) = precode.get_mut(i) {
                    *slot = 0x0F;
                }
                i += 1;
            } else {
                for _ in 0..(run + 2) {
                    if let Some(slot) = precode.get_mut(i) {
                        *slot = 0;
                    }
                    i += 1;
                    if i >= PRECODE_SIZE {
                        break;
                    }
                }
            }
        } else {
            if let Some(slot) = precode.get_mut(i) {
                *slot = v;
            }
            i += 1;
        }
    }

    let pre_tree = HuffmanTable::from_lengths(&precode)?;
    let mut idx = 0usize;
    while idx < HUFF_TABLE_SIZE {
        let sym = pre_tree.decode(br)?;
        match sym {
            0..=15 => {
                if let Some(slot) = lengths.get_mut(idx) {
                    *slot = (slot.wrapping_add(sym as u8)) & 0x0F;
                }
                idx += 1;
            }
            16 | 17 => {
                if idx == 0 {
                    return Err(Error::Invalid);
                }
                let prev = lengths.get(idx - 1).copied().unwrap_or(0);
                let count = if sym == 16 {
                    (br.read_bits(3)? as usize) + 3
                } else {
                    (br.read_bits(7)? as usize) + 11
                };
                for _ in 0..count {
                    let Some(slot) = lengths.get_mut(idx) else {
                        break;
                    };
                    *slot = prev;
                    idx += 1;
                }
            }
            18 | 19 => {
                let count = if sym == 18 {
                    (br.read_bits(3)? as usize) + 3
                } else {
                    (br.read_bits(7)? as usize) + 11
                };
                for _ in 0..count {
                    let Some(slot) = lengths.get_mut(idx) else {
                        break;
                    };
                    *slot = 0;
                    idx += 1;
                }
            }
            _ => return Err(Error::Invalid),
        }
    }

    let main_slice = lengths.get(..MAIN_SIZE).ok_or(Error::Invalid)?;
    let off_slice = lengths
        .get(MAIN_SIZE..MAIN_SIZE + OFFSET_SIZE)
        .ok_or(Error::Invalid)?;
    let low_start = MAIN_SIZE + OFFSET_SIZE;
    let low_slice = lengths
        .get(low_start..low_start + LOW_OFFSET_SIZE)
        .ok_or(Error::Invalid)?;
    let len_start = low_start + LOW_OFFSET_SIZE;
    let len_slice = lengths
        .get(len_start..len_start + LENGTH_SIZE)
        .ok_or(Error::Invalid)?;

    Ok(Rar4Trees {
        main: HuffmanTable::from_lengths(main_slice)?,
        offset: HuffmanTable::from_lengths(off_slice)?,
        low_offset: HuffmanTable::from_lengths(low_slice)?,
        length: HuffmanTable::from_lengths(len_slice)?,
    })
}
