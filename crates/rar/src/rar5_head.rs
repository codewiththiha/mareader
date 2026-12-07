//! RAR 5.0 header framing, variable-length integers, and catalog scanning.

use std::io::{Read, Seek, SeekFrom};

use crate::{Entry, Error, Limits, Method, read_exact_bytes, read_up_to};

const MAX_HEADER_BYTES: usize = 2 * 1024 * 1024;
const MAX_NAME_BYTES: usize = 8192;

const HEAD_MAIN: u64 = 1;
const HEAD_FILE: u64 = 2;
const HEAD_SERVICE: u64 = 3;
const HEAD_CRYPT: u64 = 4;
const HEAD_ENDARC: u64 = 5;

const HFL_EXTRA_DATA: u64 = 0x0001;
const HFL_DATA: u64 = 0x0002;
const HFL_SPLIT_BEFORE: u64 = 0x0008;
const HFL_SPLIT_AFTER: u64 = 0x0010;

const MAIN_SOLID: u64 = 0x0004;

const FFL_DIRECTORY: u64 = 0x0001;
const FFL_UTIME: u64 = 0x0002;
const FFL_CRC32: u64 = 0x0004;
const FFL_UNKNOWN_SIZE: u64 = 0x0008;

const COMP_SOLID: u64 = 0x0040;
const HOST_WINDOWS: u64 = 0;
const HOST_UNIX: u64 = 1;

const EX_CRYPT: u64 = 0x01;
const EX_REDIR: u64 = 0x05;

#[derive(Clone)]
pub(crate) struct Rar5Record {
    pub entry: Entry,
    pub data_offset: u64,
    pub dict_size: usize,
    pub comp_version: u8,
    pub is_split: bool,
}

pub(crate) struct Rar5Catalog {
    pub archive_solid: bool,
    pub records: Vec<Rar5Record>,
}

pub(crate) fn scan_catalog<R: Read + Seek>(
    reader: &mut R,
    sig_offset: u64,
    limits: Limits,
) -> Result<Rar5Catalog, Error> {
    let start = sig_offset.checked_add(8).ok_or(Error::Invalid)?;
    reader
        .seek(SeekFrom::Start(start))
        .map_err(|_| Error::Invalid)?;

    let mut archive_solid = false;
    let mut seen_main = false;
    let mut records = Vec::new();

    loop {
        let mut crc_bytes = [0u8; 4];
        let n = read_up_to(reader, &mut crc_bytes)?;
        if n == 0 {
            break;
        }
        if n < 4 {
            return Err(Error::Invalid);
        }
        let expected_crc = u32::from_le_bytes(crc_bytes);
        let (raw_hdr_size, size_vint) = read_stream_vint(reader)?;
        if raw_hdr_size == 0 || raw_hdr_size > MAX_HEADER_BYTES as u64 {
            return Err(Error::Invalid);
        }
        let hdr_len = raw_hdr_size as usize;
        let mut body = vec![0u8; hdr_len];
        read_exact_bytes(reader, &mut body)?;

        let mut hasher = crc32fast::Hasher::new();
        hasher.update(&size_vint);
        hasher.update(&body);
        if hasher.finalize() != expected_crc {
            return Err(Error::Invalid);
        }

        let body_end_pos = reader.stream_position().map_err(|_| Error::Invalid)?;
        let mut cur = VintSlice::new(&body);
        let header_id = cur.read_vint()?;
        let header_flags = cur.read_vint()?;
        let extra_size = if (header_flags & HFL_EXTRA_DATA) != 0 {
            cur.read_vint()?
        } else {
            0
        };
        let data_size = if (header_flags & HFL_DATA) != 0 {
            cur.read_vint()?
        } else {
            0
        };
        let next_pos = body_end_pos.checked_add(data_size).ok_or(Error::Invalid)?;

        match header_id {
            HEAD_MAIN => {
                let arc_flags = cur.read_vint()?;
                archive_solid = (arc_flags & MAIN_SOLID) != 0;
                seen_main = true;
            }
            HEAD_CRYPT => return Err(Error::Encrypted),
            HEAD_FILE => {
                if !seen_main {
                    return Err(Error::Invalid);
                }
                if records.len() >= limits.max_entries {
                    return Err(Error::TooLarge);
                }
                let rec = parse_file_record(
                    &mut cur,
                    header_flags,
                    extra_size,
                    data_size,
                    body_end_pos,
                    limits,
                )?;
                records.push(rec);
            }
            HEAD_SERVICE => {}
            HEAD_ENDARC => break,
            _ => {}
        }

        if data_size > 0 {
            let end = reader.seek(SeekFrom::End(0)).map_err(|_| Error::Invalid)?;
            if next_pos > end {
                return Err(Error::Invalid);
            }
            reader
                .seek(SeekFrom::Start(next_pos))
                .map_err(|_| Error::Invalid)?;
        }
    }

    if !seen_main {
        return Err(Error::Invalid);
    }
    Ok(Rar5Catalog {
        archive_solid,
        records,
    })
}

fn parse_file_record(
    cur: &mut VintSlice<'_>,
    header_flags: u64,
    extra_size: u64,
    data_size: u64,
    data_offset: u64,
    limits: Limits,
) -> Result<Rar5Record, Error> {
    let is_split = (header_flags & (HFL_SPLIT_BEFORE | HFL_SPLIT_AFTER)) != 0;
    let file_flags = cur.read_vint()?;
    let unpacked_size = cur.read_vint()?;
    if (file_flags & FFL_UNKNOWN_SIZE) != 0 {
        return Err(Error::Unsupported);
    }
    let is_dir = (file_flags & FFL_DIRECTORY) != 0;
    if is_dir && (unpacked_size != 0 || data_size != 0) {
        return Err(Error::Invalid);
    }
    if !is_dir && (header_flags & HFL_DATA) == 0 {
        return Err(Error::Invalid);
    }

    let file_attr = cur.read_vint()?;
    if (file_flags & FFL_UTIME) != 0 {
        let _ = cur.read_u32()?;
    }
    let crc32 = if (file_flags & FFL_CRC32) != 0 {
        Some(cur.read_u32()?)
    } else {
        None
    };

    let comp_info = cur.read_vint()?;
    let comp_version = (comp_info & 0x3F) as u8;
    let is_solid = (comp_info & COMP_SOLID) != 0;
    let method_raw = ((comp_info >> 7) & 0x07) as u8;
    let method = if method_raw == 0 {
        Method::Store
    } else {
        Method::Compressed(method_raw)
    };

    let dict_size = if is_dir {
        0
    } else {
        decode_dict_size(comp_info, comp_version, limits.max_dict_bytes)?
    };

    let host_os = cur.read_vint()?;
    if host_os != HOST_WINDOWS && host_os != HOST_UNIX {
        return Err(Error::Invalid);
    }
    let unix_symlink = host_os == HOST_UNIX && (file_attr & 0o170_000) == 0o120_000;

    let name_len = usize::try_from(cur.read_vint()?).map_err(|_| Error::Invalid)?;
    if name_len == 0 || name_len > MAX_NAME_BYTES {
        return Err(Error::Invalid);
    }
    let name_raw = cur.read_slice(name_len)?;
    let name = String::from_utf8_lossy(name_raw).replace('\\', "/");

    let mut is_encrypted = false;
    let mut is_symlink = unix_symlink;
    if extra_size > 0 {
        let extra_len = usize::try_from(extra_size).map_err(|_| Error::Invalid)?;
        let extra_bytes = cur.read_slice(extra_len)?;
        parse_extra_records(extra_bytes, &mut is_encrypted, &mut is_symlink)?;
    }

    Ok(Rar5Record {
        entry: Entry {
            name,
            unpacked_size,
            packed_size: data_size,
            crc32,
            is_dir,
            is_symlink,
            is_encrypted,
            is_solid,
            method,
        },
        data_offset,
        dict_size,
        comp_version,
        is_split,
    })
}

fn decode_dict_size(comp_info: u64, comp_version: u8, max_dict: usize) -> Result<usize, Error> {
    let base: u64 = 0x20000;
    let bytes = if comp_version == 0 {
        let shift = (comp_info >> 10) & 0x0F;
        base.checked_shl(shift as u32).ok_or(Error::Invalid)?
    } else if comp_version == 1 {
        let shift = (comp_info >> 10) & 0x1F;
        let frac = (comp_info >> 15) & 0x1F;
        let raw = base
            .checked_shl(shift as u32)
            .and_then(|b| b.checked_mul(32 + frac))
            .map(|v| v / 32)
            .ok_or(Error::Invalid)?;
        raw.checked_next_power_of_two().ok_or(Error::TooLarge)?
    } else {
        return Err(Error::Unsupported);
    };
    if bytes > 64 * 1024 * 1024 && comp_version == 0 {
        return Err(Error::Invalid);
    }
    let sz = usize::try_from(bytes).map_err(|_| Error::TooLarge)?;
    if sz == 0 {
        return Err(Error::Invalid);
    }
    if sz > max_dict {
        return Err(Error::TooLarge);
    }
    Ok(sz)
}

fn parse_extra_records(
    bytes: &[u8],
    is_encrypted: &mut bool,
    is_symlink: &mut bool,
) -> Result<(), Error> {
    let mut cur = VintSlice::new(bytes);
    while !cur.is_empty() {
        let field_size = usize::try_from(cur.read_vint()?).map_err(|_| Error::Invalid)?;
        if field_size == 0 || field_size > cur.remaining() {
            return Err(Error::Invalid);
        }
        let payload = cur.read_slice(field_size)?;
        let mut sub = VintSlice::new(payload);
        let field_id = sub.read_vint()?;
        match field_id {
            EX_CRYPT => *is_encrypted = true,
            EX_REDIR => {
                let redir_type = sub.read_vint()?;
                if (1..=4).contains(&redir_type) {
                    *is_symlink = true;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn read_stream_vint<R: Read>(reader: &mut R) -> Result<(u64, Vec<u8>), Error> {
    let mut raw = Vec::with_capacity(10);
    let mut result = 0u64;
    let mut shift = 0u32;
    for _ in 0..10 {
        let mut b = [0u8; 1];
        read_exact_bytes(reader, &mut b)?;
        let [byte] = b;
        raw.push(byte);
        let low = u64::from(byte & 0x7F);
        let term = if shift >= 64 {
            if low != 0 {
                return Err(Error::Invalid);
            }
            0
        } else {
            let shifted = low.checked_shl(shift).ok_or(Error::Invalid)?;
            if (shifted >> shift) != low {
                return Err(Error::Invalid);
            }
            shifted
        };
        result = result.checked_add(term).ok_or(Error::Invalid)?;
        if (byte & 0x80) == 0 {
            return Ok((result, raw));
        }
        shift += 7;
    }
    Err(Error::Invalid)
}

struct VintSlice<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> VintSlice<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn is_empty(&self) -> bool {
        self.pos >= self.data.len()
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    fn read_slice(&mut self, len: usize) -> Result<&'a [u8], Error> {
        let end = self.pos.checked_add(len).ok_or(Error::Invalid)?;
        let out = self.data.get(self.pos..end).ok_or(Error::Invalid)?;
        self.pos = end;
        Ok(out)
    }

    fn read_u32(&mut self) -> Result<u32, Error> {
        let s = self.read_slice(4)?;
        let arr: [u8; 4] = s.try_into().map_err(|_| Error::Invalid)?;
        Ok(u32::from_le_bytes(arr))
    }

    fn read_vint(&mut self) -> Result<u64, Error> {
        let mut result = 0u64;
        let mut shift = 0u32;
        for _ in 0..10 {
            let &byte = self.data.get(self.pos).ok_or(Error::Invalid)?;
            self.pos += 1;
            let low = u64::from(byte & 0x7F);
            let term = if shift >= 64 {
                if low != 0 {
                    return Err(Error::Invalid);
                }
                0
            } else {
                let shifted = low.checked_shl(shift).ok_or(Error::Invalid)?;
                if (shifted >> shift) != low {
                    return Err(Error::Invalid);
                }
                shifted
            };
            result = result.checked_add(term).ok_or(Error::Invalid)?;
            if (byte & 0x80) == 0 {
                return Ok(result);
            }
            shift += 7;
        }
        Err(Error::Invalid)
    }
}
