//! RAR 4.x/3.x block headers, Unicode filenames, and catalog scan.

use std::io::{Read, Seek, SeekFrom};

use crate::{Entry, Error, Limits, Method, RAR4_MAGIC, read_exact_bytes, read_up_to};

const MARK_HEAD: u8 = 0x72;
const MAIN_HEAD: u8 = 0x73;
const FILE_HEAD: u8 = 0x74;
const NEWSUB_HEAD: u8 = 0x7A;
const ENDARC_HEAD: u8 = 0x7B;

const HD_ADD_SIZE_PRESENT: u16 = 0x8000;
const MHD_SOLID: u16 = 0x0008;
const MHD_PASSWORD: u16 = 0x0080;

const FHD_SPLIT_BEFORE: u16 = 0x0001;
const FHD_SPLIT_AFTER: u16 = 0x0002;
const FHD_PASSWORD: u16 = 0x0004;
const FHD_SOLID: u16 = 0x0010;
const FHD_DICT_MASK: u16 = 0x00E0;
const FHD_DIRECTORY: u16 = 0x00E0;
const FHD_LARGE: u16 = 0x0100;
const FHD_UNICODE: u16 = 0x0200;

const OS_MSDOS: u8 = 0;
const OS_WIN32: u8 = 2;
const OS_UNIX: u8 = 3;
const METHOD_STORE: u8 = 0x30;

#[derive(Clone)]
pub(crate) struct Rar4Record {
    pub entry: Entry,
    pub data_offset: u64,
    pub dict_size: u64,
    pub unp_ver: u8,
    pub is_split: bool,
}

pub(crate) struct Rar4Catalog {
    pub archive_solid: bool,
    pub records: Vec<Rar4Record>,
}

pub(crate) fn scan_catalog<R: Read + Seek>(
    reader: &mut R,
    sig_offset: u64,
    limits: Limits,
) -> Result<Rar4Catalog, Error> {
    let start = sig_offset.checked_add(7).ok_or(Error::Invalid)?;
    reader
        .seek(SeekFrom::Start(start))
        .map_err(|_| Error::Invalid)?;

    let mut archive_solid = false;
    let mut seen_main = false;
    let mut records = Vec::new();

    loop {
        let mut head7 = [0u8; 7];
        let n = read_up_to(reader, &mut head7)?;
        if n == 0 {
            break;
        }
        if n < 7 {
            if seen_main {
                break;
            }
            return Err(Error::Invalid);
        }

        let [c0, c1, head_type, f0, f1, s0, s1] = head7;
        let expected_crc16 = u16::from_le_bytes([c0, c1]);
        let flags = u16::from_le_bytes([f0, f1]);
        let head_size = usize::from(u16::from_le_bytes([s0, s1]));
        if head_size < 7 {
            return Err(Error::Invalid);
        }

        match head_type {
            MARK_HEAD => {
                if head7.as_slice() != RAR4_MAGIC {
                    return Err(Error::Invalid);
                }
            }
            MAIN_HEAD => {
                if (flags & MHD_PASSWORD) != 0 {
                    return Err(Error::Encrypted);
                }
                if head_size < 13 {
                    return Err(Error::Invalid);
                }
                let mut rest = vec![0u8; head_size - 7];
                read_exact_bytes(reader, &mut rest)?;
                verify_header_crc16(&head7, &rest, expected_crc16)?;
                archive_solid = (flags & MHD_SOLID) != 0;
                seen_main = true;
            }
            FILE_HEAD | NEWSUB_HEAD => {
                if !seen_main || head_size < 32 {
                    return Err(Error::Invalid);
                }
                let mut rest = vec![0u8; head_size - 7];
                read_exact_bytes(reader, &mut rest)?;
                verify_header_crc16(&head7, &rest, expected_crc16)?;
                let data_offset = reader.stream_position().map_err(|_| Error::Invalid)?;
                let rec = parse_file_header(flags, &rest, data_offset)?;
                let next_pos = data_offset
                    .checked_add(rec.entry.packed_size)
                    .ok_or(Error::Invalid)?;
                if head_type == FILE_HEAD {
                    if records.len() >= limits.max_entries {
                        return Err(Error::TooLarge);
                    }
                    records.push(rec);
                }
                let file_end = reader.seek(SeekFrom::End(0)).map_err(|_| Error::Invalid)?;
                if next_pos > file_end {
                    return Err(Error::Invalid);
                }
                reader
                    .seek(SeekFrom::Start(next_pos))
                    .map_err(|_| Error::Invalid)?;
            }
            ENDARC_HEAD => break,
            _ => {
                let mut rest = vec![0u8; head_size - 7];
                read_exact_bytes(reader, &mut rest)?;
                let add_size = if (flags & HD_ADD_SIZE_PRESENT) != 0 {
                    u64::from(le_u32(&rest, 0)?)
                } else {
                    0
                };
                if add_size > 0 {
                    let cur = reader.stream_position().map_err(|_| Error::Invalid)?;
                    let next_pos = cur.checked_add(add_size).ok_or(Error::Invalid)?;
                    reader
                        .seek(SeekFrom::Start(next_pos))
                        .map_err(|_| Error::Invalid)?;
                }
            }
        }
    }

    if !seen_main {
        return Err(Error::Invalid);
    }
    Ok(Rar4Catalog {
        archive_solid,
        records,
    })
}

fn verify_header_crc16(head7: &[u8; 7], rest: &[u8], expected: u16) -> Result<(), Error> {
    let mut hasher = crc32fast::Hasher::new();
    if let Some(tail5) = head7.get(2..) {
        hasher.update(tail5);
    }
    hasher.update(rest);
    if (hasher.finalize() as u16) != expected {
        return Err(Error::Invalid);
    }
    Ok(())
}

fn parse_file_header(flags: u16, rest: &[u8], data_offset: u64) -> Result<Rar4Record, Error> {
    let pack_lo = le_u32(rest, 0)?;
    let unp_lo = le_u32(rest, 4)?;
    let host_os = *rest.get(8).ok_or(Error::Invalid)?;
    let file_crc = le_u32(rest, 9)?;
    let unp_ver = *rest.get(17).ok_or(Error::Invalid)?;
    let method_byte = *rest.get(18).ok_or(Error::Invalid)?;
    let name_size = usize::from(le_u16(rest, 19)?);
    let file_attr = le_u32(rest, 21)?;

    let mut pos = 25usize;
    let (packed_size, unpacked_size) = if (flags & FHD_LARGE) != 0 {
        let pack_hi = le_u32(rest, pos)?;
        let unp_hi = le_u32(rest, pos + 4)?;
        pos += 8;
        (
            (u64::from(pack_hi) << 32) | u64::from(pack_lo),
            (u64::from(unp_hi) << 32) | u64::from(unp_lo),
        )
    } else {
        (u64::from(pack_lo), u64::from(unp_lo))
    };

    let name_end = pos.checked_add(name_size).ok_or(Error::Invalid)?;
    let name_raw = rest.get(pos..name_end).ok_or(Error::Invalid)?;
    let name = decode_filename(name_raw, (flags & FHD_UNICODE) != 0)?;

    let dict_dir = (flags & FHD_DICT_MASK) == FHD_DIRECTORY;
    let unix_dir = host_os == OS_UNIX && (file_attr & 0o170_000) == 0o040_000;
    let win_dir = (host_os == OS_MSDOS || host_os == OS_WIN32)
        && (file_attr & 0x10) != 0
        && unpacked_size == 0;
    let is_dir = dict_dir || unix_dir || win_dir;
    let is_symlink = host_os == OS_UNIX && (file_attr & 0o170_000) == 0o120_000;
    let is_encrypted = (flags & FHD_PASSWORD) != 0;
    let is_solid = (flags & FHD_SOLID) != 0;
    let is_split = (flags & (FHD_SPLIT_BEFORE | FHD_SPLIT_AFTER)) != 0;
    let dict_size = if dict_dir {
        64 * 1024
    } else {
        (64 * 1024_u64) << ((flags >> 5) & 0x07)
    };

    let method = if method_byte == METHOD_STORE {
        Method::Store
    } else if (0x31..=0x35).contains(&method_byte) {
        Method::Compressed(method_byte - METHOD_STORE)
    } else {
        return Err(Error::Unsupported);
    };

    Ok(Rar4Record {
        entry: Entry {
            name,
            unpacked_size,
            packed_size,
            crc32: Some(file_crc),
            is_dir,
            is_symlink,
            is_encrypted,
            is_solid,
            method,
        },
        data_offset,
        dict_size,
        unp_ver,
        is_split,
    })
}

fn decode_filename(raw: &[u8], unicode_flag: bool) -> Result<String, Error> {
    if raw.is_empty() {
        return Err(Error::Invalid);
    }
    let decoded = if unicode_flag {
        if let Some(nul_pos) = raw.iter().position(|&b| b == 0) {
            let ascii = raw.get(..nul_pos).unwrap_or_default();
            let enc = raw.get(nul_pos + 1..).unwrap_or_default();
            decode_dual_unicode(ascii, enc)
        } else {
            String::from_utf8_lossy(raw).into_owned()
        }
    } else if let Ok(utf8) = std::str::from_utf8(raw) {
        utf8.to_owned()
    } else {
        raw.iter().map(|&b| char::from(b)).collect()
    };
    Ok(decoded.replace('\\', "/"))
}

/// Decodes WinRAR's compressed UTF-16 filename paired with OEM bytes.
fn decode_dual_unicode(ascii: &[u8], enc: &[u8]) -> String {
    let high_byte = enc.first().copied().unwrap_or(0);
    let mut offset = usize::from(!enc.is_empty());
    let mut flag_byte = 0u8;
    let mut flag_bits = 0u8;
    let mut utf16: Vec<u16> = Vec::with_capacity(ascii.len().max(enc.len()));
    let max_units = ascii.len().saturating_add(enc.len()).saturating_mul(2) + 2;

    while offset < enc.len() && utf16.len() < max_units {
        if flag_bits == 0 {
            flag_byte = enc.get(offset).copied().unwrap_or(0);
            offset += 1;
            flag_bits = 8;
        }
        flag_bits -= 2;
        match (flag_byte >> flag_bits) & 3 {
            0 => {
                let Some(&lo) = enc.get(offset) else {
                    break;
                };
                offset += 1;
                if lo == 0 {
                    break;
                }
                utf16.push(u16::from(lo));
            }
            1 => {
                let Some(&lo) = enc.get(offset) else {
                    break;
                };
                offset += 1;
                utf16.push((u16::from(high_byte) << 8) | u16::from(lo));
            }
            2 => {
                let (Some(&lo), Some(&hi)) = (enc.get(offset), enc.get(offset + 1)) else {
                    break;
                };
                offset += 2;
                utf16.push((u16::from(hi) << 8) | u16::from(lo));
            }
            _ => {
                let Some(&len_flag) = enc.get(offset) else {
                    break;
                };
                offset += 1;
                let (corr, hi) = if (len_flag & 0x80) != 0 {
                    let Some(&c) = enc.get(offset) else {
                        break;
                    };
                    offset += 1;
                    (c, high_byte)
                } else {
                    (0u8, 0u8)
                };
                let count = usize::from(len_flag & 0x7F) + 2;
                for _ in 0..count {
                    if utf16.len() >= max_units {
                        break;
                    }
                    let base = ascii.get(utf16.len()).copied().unwrap_or(0);
                    let lo = base.wrapping_add(corr);
                    if hi == 0 && lo == 0 {
                        return String::from_utf16_lossy(&utf16);
                    }
                    utf16.push((u16::from(hi) << 8) | u16::from(lo));
                }
            }
        }
    }
    String::from_utf16_lossy(&utf16)
}

fn le_u16(buf: &[u8], off: usize) -> Result<u16, Error> {
    let s = buf.get(off..off + 2).ok_or(Error::Invalid)?;
    let arr: [u8; 2] = s.try_into().map_err(|_| Error::Invalid)?;
    Ok(u16::from_le_bytes(arr))
}

fn le_u32(buf: &[u8], off: usize) -> Result<u32, Error> {
    let s = buf.get(off..off + 4).ok_or(Error::Invalid)?;
    let arr: [u8; 4] = s.try_into().map_err(|_| Error::Invalid)?;
    Ok(u32::from_le_bytes(arr))
}
