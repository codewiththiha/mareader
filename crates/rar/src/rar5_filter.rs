//! RAR 5.0 output filters: Delta, x86 `E8`/`E8E9`, and ARM `BL`.

use crate::Error;
use crate::bits::BitReader;

pub(crate) const MAX_FILTERS: usize = 8192;

const FILTER_DELTA: u8 = 0;
const FILTER_E8: u8 = 1;
const FILTER_E8E9: u8 = 2;
const FILTER_ARM: u8 = 3;

#[derive(Clone, Copy)]
pub(crate) struct FilterSpec {
    pub kind: u8,
    pub channels: usize,
    pub start: usize,
    pub length: usize,
}

fn read_filter_uint(br: &mut BitReader) -> Result<usize, Error> {
    let bytes = (br.read_bits(2)? + 1) as usize;
    let mut val = 0u32;
    for i in 0..bytes {
        let b = br.read_bits(8)?;
        val |= b << (i * 8);
    }
    Ok(val as usize)
}

pub(crate) fn parse_rar5_filter(
    br: &mut BitReader,
    write_ptr: usize,
    window_len: usize,
) -> Result<FilterSpec, Error> {
    let rel_start = read_filter_uint(br)?;
    let length = read_filter_uint(br)?;
    let kind = br.read_bits(3)? as u8;
    let channels = if kind == FILTER_DELTA {
        (br.read_bits(5)? as usize) + 1
    } else {
        0
    };
    let start = write_ptr.checked_add(rel_start).ok_or(Error::Invalid)?;
    if !(4..=0x400_000).contains(&length) || length > (window_len >> 1) {
        return Err(Error::Invalid);
    }
    Ok(FilterSpec {
        kind,
        channels,
        start,
        length,
    })
}

pub(crate) fn apply_rar5_filter(flt: &FilterSpec, out: &mut [u8]) -> Result<(), Error> {
    let end = flt.start.checked_add(flt.length).ok_or(Error::Invalid)?;
    let buf = out.get_mut(flt.start..end).ok_or(Error::Invalid)?;
    match flt.kind {
        FILTER_DELTA => {
            let src = buf.to_vec();
            let mut src_pos = 0usize;
            for ch in 0..flt.channels {
                let mut prev = 0u8;
                let mut dst_pos = ch;
                while dst_pos < flt.length {
                    let b = src.get(src_pos).copied().unwrap_or(0);
                    src_pos += 1;
                    prev = prev.wrapping_sub(b);
                    if let Some(slot) = buf.get_mut(dst_pos) {
                        *slot = prev;
                    }
                    dst_pos += flt.channels;
                }
            }
            Ok(())
        }
        FILTER_E8 | FILTER_E8E9 => {
            let ext = flt.kind == FILTER_E8E9;
            let file_size: u32 = 0x0100_0000;
            let mut i = 0usize;
            while i + 4 < flt.length {
                let b = buf.get(i).copied().unwrap_or(0);
                i += 1;
                if b == 0xE8 || (ext && b == 0xE9) {
                    let offset = ((flt.start + i) as u32) % file_size;
                    let slice = buf.get(i..i + 4).ok_or(Error::Invalid)?;
                    let arr: [u8; 4] = slice.try_into().map_err(|_| Error::Invalid)?;
                    let addr = u32::from_le_bytes(arr);
                    if (addr & 0x8000_0000) != 0 {
                        if (addr.wrapping_add(offset) & 0x8000_0000) == 0
                            && let Some(dst) = buf.get_mut(i..i + 4)
                        {
                            dst.copy_from_slice(&addr.wrapping_add(file_size).to_le_bytes());
                        }
                    } else if (addr.wrapping_sub(file_size) & 0x8000_0000) != 0
                        && let Some(dst) = buf.get_mut(i..i + 4)
                    {
                        dst.copy_from_slice(&addr.wrapping_sub(offset).to_le_bytes());
                    }
                    i += 4;
                }
            }
            Ok(())
        }
        FILTER_ARM => {
            let mut i = 0usize;
            while i + 3 < flt.length {
                if buf.get(i + 3).copied() == Some(0xEB) {
                    let slice = buf.get(i..i + 4).ok_or(Error::Invalid)?;
                    let arr: [u8; 4] = slice.try_into().map_err(|_| Error::Invalid)?;
                    let mut off = u32::from_le_bytes(arr) & 0x00FF_FFFF;
                    let word_pos = ((flt.start + i) / 4) as u32;
                    off = off.wrapping_sub(word_pos);
                    let patched = (off & 0x00FF_FFFF) | 0xEB00_0000;
                    if let Some(dst) = buf.get_mut(i..i + 4) {
                        dst.copy_from_slice(&patched.to_le_bytes());
                    }
                }
                i += 4;
            }
            Ok(())
        }
        _ => Err(Error::Unsupported),
    }
}
