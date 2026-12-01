//! RAR 5.0 LZ77/Huffman decompression, solid dictionary state, and filters.

use std::io::{Read, Seek, SeekFrom};

use crate::bits::{BitReader, HuffmanTable};
use crate::rar5_filter::{FilterSpec, MAX_FILTERS, apply_rar5_filter, parse_rar5_filter};
use crate::rar5_head::{Rar5Record, scan_catalog};
use crate::{Entry, Error, Limits, Method, read_exact_bytes};

const HUFF_BC: usize = 20;
const HUFF_NC: usize = 306;
const HUFF_DC: usize = 64;
const HUFF_LDC: usize = 16;
const HUFF_RC: usize = 44;
const HUFF_TABLE_SIZE: usize = HUFF_NC + HUFF_DC + HUFF_LDC + HUFF_RC;
const MAX_BLOCK_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone)]
struct Rar5Tables {
    ld: HuffmanTable,
    dd: HuffmanTable,
    ldd: HuffmanTable,
    rd: HuffmanTable,
}

#[derive(Default)]
struct SolidState {
    window: Vec<u8>,
    solid_offset: u64,
    dist_cache: [usize; 4],
    last_len: usize,
    tables: Option<Rar5Tables>,
    next_index: Option<usize>,
}

impl SolidState {
    fn reset(&mut self) {
        self.window.clear();
        self.window.shrink_to_fit();
        self.solid_offset = 0;
        self.dist_cache = [0; 4];
        self.last_len = 0;
        self.tables = None;
        self.next_index = None;
    }

    fn prepare_window(&mut self, dict_size: usize, keep_history: bool) {
        if !keep_history || self.window.is_empty() {
            self.window.clear();
            self.window.resize(dict_size, 0);
            self.solid_offset = 0;
            self.dist_cache = [0; 4];
            self.last_len = 0;
            self.tables = None;
            return;
        }
        // Solid RAR5 windows never shrink; growing remaps under the new mask.
        if dict_size > self.window.len() {
            let old_len = self.window.len();
            let old_mask = (old_len - 1) as u64;
            let new_mask = (dict_size - 1) as u64;
            let mut grown = vec![0u8; dict_size];
            let pos = self.solid_offset;
            for i in 1..=(old_len as u64) {
                let src = (pos.wrapping_sub(i) & old_mask) as usize;
                let dst = (pos.wrapping_sub(i) & new_mask) as usize;
                if let (Some(&b), Some(slot)) = (self.window.get(src), grown.get_mut(dst)) {
                    *slot = b;
                }
            }
            self.window = grown;
        }
    }
}

pub(crate) struct Rar5Archive<R> {
    reader: R,
    limits: Limits,
    archive_solid: bool,
    records: Vec<Rar5Record>,
    entries: Vec<Entry>,
    state: SolidState,
}

impl<R: Read + Seek> Rar5Archive<R> {
    pub(crate) fn open(mut reader: R, sig_offset: u64, limits: Limits) -> Result<Self, Error> {
        let catalog = scan_catalog(&mut reader, sig_offset, limits)?;
        let entries = catalog.records.iter().map(|r| r.entry.clone()).collect();
        Ok(Self {
            reader,
            limits,
            archive_solid: catalog.archive_solid,
            records: catalog.records,
            entries,
            state: SolidState::default(),
        })
    }

    pub(crate) fn is_solid(&self) -> bool {
        self.archive_solid || self.entries.iter().any(|e| e.is_solid)
    }

    pub(crate) fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub(crate) fn rest(&mut self) {
        self.state.reset();
    }

    pub(crate) fn into_inner(self) -> R {
        self.reader
    }

    pub(crate) fn read_entry(&mut self, index: usize) -> Result<Vec<u8>, Error> {
        self.extract_internal(index, None)
    }

    pub(crate) fn read_entry_prefix(
        &mut self,
        index: usize,
        max_bytes: usize,
    ) -> Result<Vec<u8>, Error> {
        let rec = self.records.get(index).ok_or(Error::Invalid)?;
        if rec.entry.is_solid || self.archive_solid {
            let mut full = self.extract_internal(index, None)?;
            if full.len() > max_bytes {
                full.truncate(max_bytes);
            }
            return Ok(full);
        }
        self.extract_internal(index, Some(max_bytes))
    }

    fn extract_internal(
        &mut self,
        index: usize,
        prefix_cap: Option<usize>,
    ) -> Result<Vec<u8>, Error> {
        let target = self.records.get(index).cloned().ok_or(Error::Invalid)?;
        validate_record(&target, self.limits)?;
        if target.entry.is_dir || target.entry.unpacked_size == 0 {
            if !target.entry.is_dir && matches!(target.entry.method, Method::Compressed(_)) {
                self.advance_solid_to(index)?;
                let _ = self.unpack_compressed(&target, Some(0), true)?;
                self.state.next_index = Some(index + 1);
            }
            return Ok(Vec::new());
        }

        if matches!(target.entry.method, Method::Store) {
            return self.read_stored(&target, prefix_cap);
        }

        if let Some(cap) = prefix_cap {
            self.state.reset();
            let out = self.unpack_compressed(&target, Some(cap), false)?;
            self.state.reset();
            return Ok(out);
        }

        self.advance_solid_to(index)?;
        let out = self.unpack_compressed(&target, None, false)?;
        self.state.next_index = Some(index + 1);
        if let Some(expected) = target.entry.crc32
            && crc32fast::hash(&out) != expected
        {
            self.state.reset();
            return Err(Error::CrcMismatch);
        }
        Ok(out)
    }

    fn advance_solid_to(&mut self, target_idx: usize) -> Result<(), Error> {
        let target_solid = self
            .records
            .get(target_idx)
            .is_some_and(|r| r.entry.is_solid);
        if !target_solid {
            self.state.next_index = None;
            return Ok(());
        }
        let mut group_start = target_idx;
        while group_start > 0 {
            let prev = group_start - 1;
            let Some(rec) = self.records.get(prev) else {
                break;
            };
            if matches!(rec.entry.method, Method::Compressed(_)) {
                group_start = prev;
                if !rec.entry.is_solid {
                    break;
                }
            } else {
                group_start = prev;
            }
        }
        let start = match self.state.next_index {
            Some(cur) if cur >= group_start && cur <= target_idx => cur,
            _ => {
                self.state.reset();
                group_start
            }
        };
        for idx in start..target_idx {
            let Some(rec) = self.records.get(idx).cloned() else {
                continue;
            };
            if rec.entry.is_dir || matches!(rec.entry.method, Method::Store) {
                continue;
            }
            validate_record(&rec, self.limits)?;
            let _ = self.unpack_compressed(&rec, None, true)?;
            self.state.next_index = Some(idx + 1);
        }
        Ok(())
    }

    fn read_stored(
        &mut self,
        rec: &Rar5Record,
        prefix_cap: Option<usize>,
    ) -> Result<Vec<u8>, Error> {
        if rec.entry.packed_size != rec.entry.unpacked_size {
            return Err(Error::Invalid);
        }
        let want_u64 = match prefix_cap {
            Some(cap) => rec.entry.unpacked_size.min(cap as u64),
            None => rec.entry.unpacked_size,
        };
        let want = usize::try_from(want_u64).map_err(|_| Error::TooLarge)?;
        self.reader
            .seek(SeekFrom::Start(rec.data_offset))
            .map_err(|_| Error::Invalid)?;
        let mut out = vec![0u8; want];
        read_exact_bytes(&mut self.reader, &mut out)?;
        if prefix_cap.is_none()
            && let Some(expected) = rec.entry.crc32
            && crc32fast::hash(&out) != expected
        {
            return Err(Error::CrcMismatch);
        }
        Ok(out)
    }

    fn unpack_compressed(
        &mut self,
        rec: &Rar5Record,
        prefix_cap: Option<usize>,
        skip_output: bool,
    ) -> Result<Vec<u8>, Error> {
        if rec.comp_version != 0 {
            return Err(Error::Unsupported);
        }
        if rec.entry.is_solid && self.state.window.is_empty() {
            return Err(Error::Invalid);
        }
        let keep = rec.entry.is_solid;
        self.state.prepare_window(rec.dict_size, keep);

        let unpacked_len = usize::try_from(rec.entry.unpacked_size).map_err(|_| Error::TooLarge)?;
        let stop_at = prefix_cap.map_or(unpacked_len, |c| c.min(unpacked_len));
        let mut out = if skip_output {
            Vec::new()
        } else {
            Vec::with_capacity(stop_at.min(8 << 20))
        };
        let mut filters: Vec<FilterSpec> = Vec::new();
        let mut write_ptr = 0usize;

        self.reader
            .seek(SeekFrom::Start(rec.data_offset))
            .map_err(|_| Error::Invalid)?;
        let mut packed_rem = usize::try_from(rec.entry.packed_size).map_err(|_| Error::TooLarge)?;

        while write_ptr < stop_at || (prefix_cap.is_none() && packed_rem > 0) {
            if packed_rem < 3 {
                if write_ptr >= stop_at {
                    break;
                }
                return Err(Error::Invalid);
            }
            let (flags, block_size, hdr_len) = read_block_header(&mut self.reader, packed_rem)?;
            packed_rem -= hdr_len;
            if block_size == 0 || block_size > packed_rem || block_size > MAX_BLOCK_BYTES {
                return Err(Error::Invalid);
            }
            let mut body = vec![0u8; block_size];
            read_exact_bytes(&mut self.reader, &mut body)?;
            packed_rem -= block_size;

            let bit_size = (flags & 0x07) + 1;
            let is_last = (flags & 0x40) != 0;
            let has_tables = (flags & 0x80) != 0;
            let mut br = BitReader::with_last_byte_bits(body, bit_size);
            if has_tables {
                self.state.tables = Some(parse_huff_tables(&mut br)?);
            }
            if self.state.tables.is_none() {
                return Err(Error::Invalid);
            }

            decode_block_symbols(
                &mut self.state,
                &mut br,
                unpacked_len,
                stop_at,
                skip_output,
                &mut write_ptr,
                &mut out,
                &mut filters,
            )?;

            if is_last || (prefix_cap.is_some() && write_ptr >= stop_at) {
                break;
            }
        }

        if prefix_cap.is_none() && write_ptr != unpacked_len {
            return Err(Error::Invalid);
        }

        if !skip_output {
            filters.sort_by_key(|f| f.start);
            let mut border = 0usize;
            for flt in &filters {
                if flt.start < border {
                    continue;
                }
                let end = flt.start.saturating_add(flt.length);
                if end <= out.len() {
                    apply_rar5_filter(flt, &mut out)?;
                    border = end;
                } else if prefix_cap.is_none() {
                    return Err(Error::Invalid);
                }
            }
            if let Some(cap) = prefix_cap
                && out.len() > cap
            {
                out.truncate(cap);
            }
        }

        self.state.solid_offset = self.state.solid_offset.wrapping_add(write_ptr as u64);
        Ok(out)
    }
}

fn validate_record(rec: &Rar5Record, limits: Limits) -> Result<(), Error> {
    if rec.entry.is_encrypted {
        return Err(Error::Encrypted);
    }
    if rec.is_split {
        return Err(Error::Unsupported);
    }
    if rec.entry.unpacked_size > limits.max_entry_bytes {
        return Err(Error::TooLarge);
    }
    if let Method::Compressed(m) = rec.entry.method
        && m > 5
    {
        return Err(Error::Unsupported);
    }
    Ok(())
}

fn read_block_header<R: Read>(
    reader: &mut R,
    packed_rem: usize,
) -> Result<(u8, usize, usize), Error> {
    let mut head2 = [0u8; 2];
    read_exact_bytes(reader, &mut head2)?;
    let [flags, cksum] = head2;
    let byte_count = usize::from((flags >> 3) & 0x07);
    if byte_count > 2 {
        return Err(Error::Invalid);
    }
    let size_bytes_len = byte_count + 1;
    let hdr_len = 2 + size_bytes_len;
    if hdr_len > packed_rem {
        return Err(Error::Invalid);
    }
    let mut size_buf = [0u8; 3];
    let dst = size_buf.get_mut(..size_bytes_len).ok_or(Error::Invalid)?;
    read_exact_bytes(reader, dst)?;
    let [s0, s1, s2] = size_buf;
    let calc = 0x5A ^ flags ^ s0 ^ s1 ^ s2;
    if calc != cksum {
        return Err(Error::Invalid);
    }
    let block_size = u32::from_le_bytes([s0, s1, s2, 0]) as usize;
    Ok((flags, block_size, hdr_len))
}

fn parse_huff_tables(br: &mut BitReader) -> Result<Rar5Tables, Error> {
    let mut bc_len = [0u8; HUFF_BC];
    let mut w = 0usize;
    while w < HUFF_BC {
        let v = br.read_bits(4)? as u8;
        if v == 15 {
            let count = br.read_bits(4)? as usize;
            if count == 0 {
                if let Some(slot) = bc_len.get_mut(w) {
                    *slot = 15;
                }
                w += 1;
            } else {
                let run = (count + 2).min(HUFF_BC - w);
                for slot in bc_len.iter_mut().skip(w).take(run) {
                    *slot = 0;
                }
                w += run;
            }
        } else {
            if let Some(slot) = bc_len.get_mut(w) {
                *slot = v;
            }
            w += 1;
        }
    }
    let bd = HuffmanTable::from_lengths(&bc_len)?;

    let mut table = [0u8; HUFF_TABLE_SIZE];
    let mut i = 0usize;
    while i < HUFF_TABLE_SIZE {
        let sym = bd.decode(br)?;
        if sym < 16 {
            if let Some(slot) = table.get_mut(i) {
                *slot = sym as u8;
            }
            i += 1;
        } else if sym < 18 {
            if i == 0 {
                return Err(Error::Invalid);
            }
            let prev = table.get(i - 1).copied().unwrap_or(0);
            let n = if sym == 16 {
                (br.read_bits(3)? as usize) + 3
            } else {
                (br.read_bits(7)? as usize) + 11
            };
            let run = n.min(HUFF_TABLE_SIZE - i);
            for slot in table.iter_mut().skip(i).take(run) {
                *slot = prev;
            }
            i += run;
        } else {
            let n = if sym == 18 {
                (br.read_bits(3)? as usize) + 3
            } else {
                (br.read_bits(7)? as usize) + 11
            };
            let run = n.min(HUFF_TABLE_SIZE - i);
            for slot in table.iter_mut().skip(i).take(run) {
                *slot = 0;
            }
            i += run;
        }
    }

    let c1 = HUFF_NC;
    let c2 = c1 + HUFF_DC;
    let c3 = c2 + HUFF_LDC;
    Ok(Rar5Tables {
        ld: HuffmanTable::from_lengths(table.get(..c1).ok_or(Error::Invalid)?)?,
        dd: HuffmanTable::from_lengths(table.get(c1..c2).ok_or(Error::Invalid)?)?,
        ldd: HuffmanTable::from_lengths(table.get(c2..c3).ok_or(Error::Invalid)?)?,
        rd: HuffmanTable::from_lengths(table.get(c3..).ok_or(Error::Invalid)?)?,
    })
}

#[allow(clippy::too_many_arguments)]
fn decode_block_symbols(
    state: &mut SolidState,
    br: &mut BitReader,
    unpacked_len: usize,
    stop_at: usize,
    skip_output: bool,
    write_ptr: &mut usize,
    out: &mut Vec<u8>,
    filters: &mut Vec<FilterSpec>,
) -> Result<(), Error> {
    let mask = state.window.len().checked_sub(1).ok_or(Error::Invalid)?;
    while !br.at_end() {
        if stop_at < unpacked_len && *write_ptr >= stop_at && filters.is_empty() {
            break;
        }
        let tables = state.tables.as_ref().ok_or(Error::Invalid)?;
        let num = tables.ld.decode(br)?;
        if num < 256 {
            if *write_ptr >= unpacked_len {
                return Err(Error::Invalid);
            }
            let b = num as u8;
            let idx = (state.solid_offset.wrapping_add(*write_ptr as u64) as usize) & mask;
            if let Some(slot) = state.window.get_mut(idx) {
                *slot = b;
            }
            *write_ptr += 1;
            if !skip_output {
                out.push(b);
            }
        } else if num == 256 {
            let flt = parse_rar5_filter(br, *write_ptr, state.window.len())?;
            if filters.len() >= MAX_FILTERS {
                return Err(Error::Invalid);
            }
            if !skip_output {
                filters.push(flt);
            }
        } else if num == 257 {
            if state.last_len != 0 {
                let [dist, ..] = state.dist_cache;
                copy_lz_match(
                    state,
                    mask,
                    unpacked_len,
                    skip_output,
                    write_ptr,
                    out,
                    state.last_len,
                    dist,
                )?;
            }
        } else if num < 262 {
            let cache_idx = usize::from(num - 258);
            let dist = touch_dist_cache(&mut state.dist_cache, cache_idx);
            let tables = state.tables.as_ref().ok_or(Error::Invalid)?;
            let len_slot = tables.rd.decode(br)?;
            let len = decode_length_slot(br, len_slot)?;
            state.last_len = len;
            copy_lz_match(
                state,
                mask,
                unpacked_len,
                skip_output,
                write_ptr,
                out,
                len,
                dist,
            )?;
        } else {
            let mut len = decode_length_slot(br, num - 262)?;
            let tables = state.tables.as_ref().ok_or(Error::Invalid)?;
            let dist_slot = usize::from(tables.dd.decode(br)?);
            let dist = decode_distance(br, tables, dist_slot)?;
            if dist > 0x100 {
                len += 1;
                if dist > 0x2000 {
                    len += 1;
                    if dist > 0x40000 {
                        len += 1;
                    }
                }
            }
            push_dist_cache(&mut state.dist_cache, dist);
            state.last_len = len;
            copy_lz_match(
                state,
                mask,
                unpacked_len,
                skip_output,
                write_ptr,
                out,
                len,
                dist,
            )?;
        }
    }
    Ok(())
}

fn decode_length_slot(br: &mut BitReader, slot: u16) -> Result<usize, Error> {
    let s = usize::from(slot);
    if s < 8 {
        Ok(2 + s)
    } else {
        let lbits = (s / 4 - 1) as u32;
        if lbits > 24 {
            return Err(Error::Invalid);
        }
        let base = 2 + ((4 | (s & 3)) << lbits);
        let add = br.read_bits(lbits)? as usize;
        Ok(base + add)
    }
}

fn decode_distance(
    br: &mut BitReader,
    tables: &Rar5Tables,
    dist_slot: usize,
) -> Result<usize, Error> {
    if dist_slot < 4 {
        return Ok(1 + dist_slot);
    }
    let dbits = (dist_slot / 2 - 1) as u32;
    if dbits > 30 {
        return Err(Error::Invalid);
    }
    let mut dist = 1usize
        .checked_add((2 | (dist_slot & 1)) << dbits)
        .ok_or(Error::Invalid)?;
    if dbits >= 4 {
        if dbits > 4 {
            let high = (br.read_bits(dbits - 4)? as usize) << 4;
            dist = dist.checked_add(high).ok_or(Error::Invalid)?;
        }
        let low = usize::from(tables.ldd.decode(br)?);
        dist = dist.checked_add(low).ok_or(Error::Invalid)?;
    } else {
        let low = br.read_bits(dbits)? as usize;
        dist = dist.checked_add(low).ok_or(Error::Invalid)?;
    }
    Ok(dist)
}

fn touch_dist_cache(cache: &mut [usize; 4], idx: usize) -> usize {
    let [d0, d1, d2, d3] = *cache;
    match idx {
        0 => d0,
        1 => {
            *cache = [d1, d0, d2, d3];
            d1
        }
        2 => {
            *cache = [d2, d0, d1, d3];
            d2
        }
        _ => {
            *cache = [d3, d0, d1, d2];
            d3
        }
    }
}

fn push_dist_cache(cache: &mut [usize; 4], dist: usize) {
    let [d0, d1, d2, _] = *cache;
    *cache = [dist, d0, d1, d2];
}

#[allow(clippy::too_many_arguments)]
fn copy_lz_match(
    state: &mut SolidState,
    mask: usize,
    unpacked_len: usize,
    skip_output: bool,
    write_ptr: &mut usize,
    out: &mut Vec<u8>,
    len: usize,
    dist: usize,
) -> Result<(), Error> {
    if dist == 0 || dist > state.window.len() {
        return Err(Error::Invalid);
    }
    if *write_ptr > unpacked_len || len > unpacked_len - *write_ptr {
        return Err(Error::Invalid);
    }
    let base = state.solid_offset.wrapping_add(*write_ptr as u64) as usize;
    if !skip_output {
        out.reserve(len);
    }
    for i in 0..len {
        let r_idx = base.wrapping_add(i).wrapping_sub(dist) & mask;
        let w_idx = base.wrapping_add(i) & mask;
        let b = state.window.get(r_idx).copied().unwrap_or(0);
        if let Some(slot) = state.window.get_mut(w_idx) {
            *slot = b;
        }
        if !skip_output {
            out.push(b);
        }
    }
    *write_ptr += len;
    Ok(())
}
