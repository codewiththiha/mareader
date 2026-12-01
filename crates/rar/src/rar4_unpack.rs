//! RAR 4.x/3.x Store, v29 LZSS, PPMd-H, and solid member extraction.

use std::io::{Read, Seek, SeekFrom};

use crate::bits::BitReader;
use crate::ppmd_range::RangeDec;
use crate::ppmd7::Ppmd7Model;
use crate::rar4_filter::Rar4FilterBank;
use crate::rar4_head::{Rar4Record, scan_catalog};
use crate::rar4_tables::{
    HUFF_TABLE_SIZE, LENGTH_BASE, LENGTH_EXTRA_BITS, OFFSET_BASE, OFFSET_EXTRA_BITS, Rar4Trees,
    SHORT_BASE, SHORT_EXTRA_BITS, parse_lz_tables,
};
use crate::{Entry, Error, Limits, Method, read_exact_bytes};

const DICT_SIZE: usize = 0x400_000;
const DICT_MASK: usize = DICT_SIZE - 1;

#[derive(Clone, Copy, PartialEq, Eq)]
enum BlockMode {
    Lz,
    Ppmd,
}

enum Segment {
    NewTable,
    NewTableThenEnd,
    MemberEnd,
}

struct PpmdState {
    model: Ppmd7Model,
    escape: u8,
}

struct Rar4DecoderState {
    window: Vec<u8>,
    window_pos: usize,
    lengths: [u8; HUFF_TABLE_SIZE],
    trees: Option<Rar4Trees>,
    old_offsets: [u32; 4],
    last_offset: u32,
    last_length: u32,
    last_low_offset: u32,
    num_low_offset_repeats: u32,
    tables_read: bool,
    mode: BlockMode,
    ppmd: Option<PpmdState>,
    filters: Rar4FilterBank,
}

impl Default for Rar4DecoderState {
    fn default() -> Self {
        Self {
            window: Vec::new(),
            window_pos: 0,
            lengths: [0; HUFF_TABLE_SIZE],
            trees: None,
            old_offsets: [1; 4],
            last_offset: 0,
            last_length: 0,
            last_low_offset: 0,
            num_low_offset_repeats: 0,
            tables_read: false,
            mode: BlockMode::Lz,
            ppmd: None,
            filters: Rar4FilterBank::default(),
        }
    }
}

impl Rar4DecoderState {
    fn ensure_window(&mut self) -> Result<(), Error> {
        if self.window.is_empty() {
            self.window
                .try_reserve_exact(DICT_SIZE)
                .map_err(|_| Error::TooLarge)?;
            self.window.resize(DICT_SIZE, 0);
        }
        Ok(())
    }

    fn clear_counters(&mut self) {
        self.window_pos = 0;
        self.lengths = [0; HUFF_TABLE_SIZE];
        self.trees = None;
        self.old_offsets = [1; 4];
        self.last_offset = 0;
        self.last_length = 0;
        self.last_low_offset = 0;
        self.num_low_offset_repeats = 0;
        self.tables_read = false;
        self.mode = BlockMode::Lz;
        self.ppmd = None;
        self.filters.reset_all();
    }

    fn reset_non_solid(&mut self) -> Result<(), Error> {
        self.ensure_window()?;
        self.window.fill(0);
        self.clear_counters();
        Ok(())
    }

    fn release_memory(&mut self) {
        self.window.clear();
        self.window.shrink_to_fit();
        self.clear_counters();
    }
}

pub(crate) struct Rar4Archive<R> {
    reader: R,
    limits: Limits,
    entries: Vec<Entry>,
    records: Vec<Rar4Record>,
    archive_solid: bool,
    solid_cursor: Option<usize>,
    state: Rar4DecoderState,
}

impl<R: Read + Seek> Rar4Archive<R> {
    pub(crate) fn open(mut reader: R, sig_offset: u64, limits: Limits) -> Result<Self, Error> {
        let catalog = scan_catalog(&mut reader, sig_offset, limits)?;
        let entries = catalog.records.iter().map(|r| r.entry.clone()).collect();
        Ok(Self {
            reader,
            limits,
            entries,
            records: catalog.records,
            archive_solid: catalog.archive_solid,
            solid_cursor: None,
            state: Rar4DecoderState::default(),
        })
    }

    pub(crate) fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub(crate) fn is_solid(&self) -> bool {
        self.archive_solid || self.entries.iter().any(|e| e.is_solid)
    }

    pub(crate) fn rest(&mut self) {
        self.solid_cursor = None;
        self.state.release_memory();
    }

    pub(crate) fn into_inner(self) -> R {
        self.reader
    }

    pub(crate) fn read_entry(&mut self, index: usize) -> Result<Vec<u8>, Error> {
        let rec = self.records.get(index).ok_or(Error::Invalid)?.clone();
        self.validate_record(&rec)?;
        if rec.entry.is_dir || rec.entry.unpacked_size == 0 {
            if !rec.entry.is_dir && rec.entry.method != Method::Store && rec.entry.packed_size > 0 {
                return self.extract_compressed(index);
            }
            return Ok(Vec::new());
        }
        match rec.entry.method {
            Method::Store => self.read_stored(&rec, rec.entry.unpacked_size as usize, true),
            Method::Compressed(_) => self.extract_compressed(index),
        }
    }

    pub(crate) fn read_entry_prefix(
        &mut self,
        index: usize,
        max_bytes: usize,
    ) -> Result<Vec<u8>, Error> {
        let rec = self.records.get(index).ok_or(Error::Invalid)?.clone();
        if rec.entry.is_encrypted {
            return Err(Error::Encrypted);
        }
        if rec.is_split {
            return Err(Error::Unsupported);
        }
        if rec.entry.is_dir || rec.entry.unpacked_size == 0 || max_bytes == 0 {
            return Ok(Vec::new());
        }
        if rec.entry.method == Method::Store {
            let want = (rec.entry.unpacked_size as usize).min(max_bytes);
            return self.read_stored(&rec, want, false);
        }
        let mut full = self.read_entry(index)?;
        full.truncate(max_bytes);
        Ok(full)
    }

    fn validate_record(&self, rec: &Rar4Record) -> Result<(), Error> {
        if rec.entry.is_encrypted {
            return Err(Error::Encrypted);
        }
        if rec.is_split {
            return Err(Error::Unsupported);
        }
        if rec.entry.unpacked_size > self.limits.max_entry_bytes {
            return Err(Error::TooLarge);
        }
        if rec.dict_size > self.limits.max_dict_bytes as u64 {
            return Err(Error::TooLarge);
        }
        if rec.entry.method != Method::Store && rec.unp_ver != 29 && rec.unp_ver != 36 {
            return Err(Error::Unsupported);
        }
        Ok(())
    }

    fn read_stored(
        &mut self,
        rec: &Rar4Record,
        len: usize,
        verify_crc: bool,
    ) -> Result<Vec<u8>, Error> {
        if (len as u64) > rec.entry.packed_size {
            return Err(Error::Invalid);
        }
        self.reader
            .seek(SeekFrom::Start(rec.data_offset))
            .map_err(|_| Error::Invalid)?;
        let mut out = Vec::new();
        out.try_reserve_exact(len).map_err(|_| Error::TooLarge)?;
        out.resize(len, 0);
        read_exact_bytes(&mut self.reader, &mut out)?;
        if verify_crc
            && let Some(expected) = rec.entry.crc32
            && crc32fast::hash(&out) != expected
        {
            return Err(Error::CrcMismatch);
        }
        Ok(out)
    }

    fn extract_compressed(&mut self, target: usize) -> Result<Vec<u8>, Error> {
        let start = self.find_solid_start(target);
        let solid_cap = self.limits.max_entry_bytes.saturating_mul(8);
        let mut solid_walked = 0u64;
        for idx in start..=target {
            let rec = self.records.get(idx).ok_or(Error::Invalid)?.clone();
            if rec.entry.is_dir || rec.entry.method == Method::Store {
                if idx == target {
                    return self.read_stored(&rec, rec.entry.unpacked_size as usize, true);
                }
                continue;
            }
            self.validate_record(&rec)?;
            if idx != target {
                solid_walked = solid_walked.saturating_add(rec.entry.unpacked_size);
                if solid_walked > solid_cap {
                    return Err(Error::TooLarge);
                }
                self.unpack_member(&rec, None)?;
                self.solid_cursor = Some(idx);
            } else {
                let cap = usize::try_from(rec.entry.unpacked_size).map_err(|_| Error::TooLarge)?;
                let mut out = Vec::new();
                out.try_reserve_exact(cap).map_err(|_| Error::TooLarge)?;
                self.unpack_member(&rec, Some(&mut out))?;
                self.solid_cursor = Some(idx);
                if let Some(expected) = rec.entry.crc32
                    && crc32fast::hash(&out) != expected
                {
                    self.rest();
                    return Err(Error::CrcMismatch);
                }
                return Ok(out);
            }
        }
        Err(Error::Invalid)
    }

    fn find_solid_start(&self, target: usize) -> usize {
        let Some(rec) = self.records.get(target) else {
            return target;
        };
        if !rec.entry.is_solid {
            return target;
        }
        if let Some(cur) = self.solid_cursor
            && cur < target
        {
            let broken = (cur + 1..=target).any(|k| {
                self.records.get(k).is_some_and(|r| {
                    !r.entry.is_dir && r.entry.method != Method::Store && !r.entry.is_solid
                })
            });
            if !broken {
                return cur + 1;
            }
        }
        let mut k = target;
        while k > 0 {
            let cur_solid = self.records.get(k).is_some_and(|r| r.entry.is_solid);
            if !cur_solid {
                break;
            }
            k -= 1;
        }
        k
    }

    fn unpack_member(
        &mut self,
        rec: &Rar4Record,
        mut out: Option<&mut Vec<u8>>,
    ) -> Result<(), Error> {
        let packed_len = usize::try_from(rec.entry.packed_size).map_err(|_| Error::TooLarge)?;
        if rec.entry.packed_size > self.limits.max_entry_bytes.saturating_add(1024 * 1024) {
            return Err(Error::TooLarge);
        }
        self.reader
            .seek(SeekFrom::Start(rec.data_offset))
            .map_err(|_| Error::Invalid)?;
        let mut payload = Vec::new();
        payload
            .try_reserve_exact(packed_len)
            .map_err(|_| Error::TooLarge)?;
        payload.resize(packed_len, 0);
        read_exact_bytes(&mut self.reader, &mut payload)?;

        if !rec.entry.is_solid {
            self.state.reset_non_solid()?;
        } else {
            self.state.ensure_window()?;
            self.state.filters.clear_pending();
        }

        let target_len = usize::try_from(rec.entry.unpacked_size).map_err(|_| Error::TooLarge)?;
        let mut br = BitReader::new(payload);
        let mut produced = 0usize;
        let group_solid = self.archive_solid || rec.entry.is_solid;

        if !self.state.tables_read {
            parse_block_header(&mut self.state, &mut br, self.limits.max_dict_bytes)?;
        }

        loop {
            let seg = match self.state.mode {
                BlockMode::Lz => expand_lz(
                    &mut self.state,
                    &mut br,
                    &mut produced,
                    target_len,
                    out.as_deref_mut(),
                    group_solid,
                )?,
                BlockMode::Ppmd => expand_ppmd(
                    &mut self.state,
                    &mut br,
                    &mut produced,
                    target_len,
                    out.as_deref_mut(),
                    group_solid,
                )?,
            };
            match seg {
                Segment::NewTable => {
                    parse_block_header(&mut self.state, &mut br, self.limits.max_dict_bytes)?;
                }
                Segment::NewTableThenEnd => {
                    parse_block_header(&mut self.state, &mut br, self.limits.max_dict_bytes)?;
                    break;
                }
                Segment::MemberEnd => break,
            }
        }

        if produced != target_len {
            return Err(Error::Invalid);
        }
        if let Some(buf) = out {
            self.state.filters.apply_all(buf)?;
        } else {
            self.state.filters.clear_pending();
        }
        Ok(())
    }
}

fn parse_block_header(
    state: &mut Rar4DecoderState,
    br: &mut BitReader,
    max_dict_bytes: usize,
) -> Result<(), Error> {
    br.byte_align();
    state.last_low_offset = 0;
    state.num_low_offset_repeats = 0;

    if br.read_bits(1)? != 0 {
        let model_bits = br.read_bits(7)? as u8;
        let reset = (model_bits & 0x20) != 0;
        let has_escape = (model_bits & 0x40) != 0;
        let mut max_order = u32::from(model_bits & 0x1F) + 1;
        if max_order > 16 {
            max_order = 16 + (max_order - 16) * 3;
        }
        if reset && max_order < 2 {
            return Err(Error::Invalid);
        }
        let max_mb = if reset { br.read_bits(8)? + 1 } else { 0 };
        let escape_opt = if has_escape {
            Some(br.read_bits(8)? as u8)
        } else {
            None
        };
        if reset {
            let mem_bytes = max_mb.checked_mul(1024 * 1024).ok_or(Error::TooLarge)?;
            if (mem_bytes as usize) > max_dict_bytes {
                return Err(Error::TooLarge);
            }
            let mut model = Ppmd7Model::new(max_order, mem_bytes)?;
            if let Some(esc) = escape_opt {
                model.set_init_esc(u32::from(esc));
            }
            let escape = escape_opt.unwrap_or(2);
            state.ppmd = Some(PpmdState { model, escape });
        } else {
            let pb = state.ppmd.as_mut().ok_or(Error::Invalid)?;
            if let Some(esc) = escape_opt {
                pb.escape = esc;
            }
        }
        state.mode = BlockMode::Ppmd;
        state.tables_read = false;
        return Ok(());
    }

    state.mode = BlockMode::Lz;
    state.trees = Some(parse_lz_tables(br, &mut state.lengths)?);
    state.tables_read = true;
    Ok(())
}

fn expand_lz(
    state: &mut Rar4DecoderState,
    br: &mut BitReader,
    produced: &mut usize,
    target_len: usize,
    mut out: Option<&mut Vec<u8>>,
    solid: bool,
) -> Result<Segment, Error> {
    loop {
        if *produced >= target_len {
            if solid {
                return finish_lz_solid(state, br);
            }
            return Ok(Segment::MemberEnd);
        }
        let trees = state.trees.as_ref().ok_or(Error::Invalid)?;
        let sym = trees.main.decode(br)?;
        if sym < 256 {
            emit_byte(state, sym as u8, produced, out.as_deref_mut());
            continue;
        }
        match sym {
            256 => {
                if br.read_bits(1)? != 0 {
                    return Ok(Segment::NewTable);
                }
                if solid {
                    let next_has_header = br.read_bits(1)? != 0;
                    state.tables_read = !next_has_header;
                }
                return Ok(Segment::MemberEnd);
            }
            257 => read_filter_lz(state, br, *produced)?,
            258 => {
                if state.last_length == 0 {
                    return Err(Error::Invalid);
                }
                emit_match(
                    state,
                    (state.last_offset, state.last_length),
                    produced,
                    target_len,
                    out.as_deref_mut(),
                )?;
            }
            259..=262 => {
                let idx = usize::from(sym - 259);
                let offs = promote_offset(&mut state.old_offsets, idx);
                let trees = state.trees.as_ref().ok_or(Error::Invalid)?;
                let lsym = usize::from(trees.length.decode(br)?);
                let lbase = LENGTH_BASE.get(lsym).copied().ok_or(Error::Invalid)? + 2;
                let lbits = u32::from(LENGTH_EXTRA_BITS.get(lsym).copied().ok_or(Error::Invalid)?);
                let length = lbase + br.read_bits(lbits)?;
                state.last_offset = offs;
                state.last_length = length;
                emit_match(
                    state,
                    (offs, length),
                    produced,
                    target_len,
                    out.as_deref_mut(),
                )?;
            }
            263..=270 => {
                let idx = usize::from(sym - 263);
                let sbase = SHORT_BASE.get(idx).copied().ok_or(Error::Invalid)?;
                let sbits = u32::from(SHORT_EXTRA_BITS.get(idx).copied().ok_or(Error::Invalid)?);
                let offs = sbase + br.read_bits(sbits)? + 1;
                push_offset(&mut state.old_offsets, offs);
                state.last_offset = offs;
                state.last_length = 2;
                emit_match(state, (offs, 2), produced, target_len, out.as_deref_mut())?;
            }
            271..=298 => {
                let (offs, length) = decode_long_match(state, br, usize::from(sym - 271))?;
                push_offset(&mut state.old_offsets, offs);
                state.last_offset = offs;
                state.last_length = length;
                emit_match(
                    state,
                    (offs, length),
                    produced,
                    target_len,
                    out.as_deref_mut(),
                )?;
            }
            _ => return Err(Error::Invalid),
        }
    }
}

fn decode_long_match(
    state: &mut Rar4DecoderState,
    br: &mut BitReader,
    idx: usize,
) -> Result<(u32, u32), Error> {
    let lbase = LENGTH_BASE.get(idx).copied().ok_or(Error::Invalid)? + 3;
    let lbits = u32::from(LENGTH_EXTRA_BITS.get(idx).copied().ok_or(Error::Invalid)?);
    let mut length = lbase + br.read_bits(lbits)?;

    let trees = state.trees.as_ref().ok_or(Error::Invalid)?;
    let osym = usize::from(trees.offset.decode(br)?);
    let mut offs = OFFSET_BASE.get(osym).copied().ok_or(Error::Invalid)? + 1;
    let obits = u32::from(OFFSET_EXTRA_BITS.get(osym).copied().ok_or(Error::Invalid)?);

    if osym > 9 {
        if obits > 4 {
            let high = br.read_bits(obits - 4)?;
            offs = offs.wrapping_add(high << 4);
        }
        if state.num_low_offset_repeats > 0 {
            state.num_low_offset_repeats -= 1;
            offs = offs.wrapping_add(state.last_low_offset);
        } else {
            let trees = state.trees.as_ref().ok_or(Error::Invalid)?;
            let lowsym = u32::from(trees.low_offset.decode(br)?);
            if lowsym == 16 {
                state.num_low_offset_repeats = 15;
                offs = offs.wrapping_add(state.last_low_offset);
            } else {
                offs = offs.wrapping_add(lowsym);
                state.last_low_offset = lowsym;
            }
        }
    } else if obits > 0 {
        offs = offs.wrapping_add(br.read_bits(obits)?);
    }

    if offs >= 0x40000 {
        length += 1;
    }
    if offs >= 0x2000 {
        length += 1;
    }
    Ok((offs, length))
}

fn finish_lz_solid(state: &mut Rar4DecoderState, br: &mut BitReader) -> Result<Segment, Error> {
    let trees = state.trees.as_ref().ok_or(Error::Invalid)?;
    if br.at_end() {
        return Ok(Segment::MemberEnd);
    }
    let Ok(sym) = trees.main.decode(br) else {
        return Ok(Segment::MemberEnd);
    };
    if sym != 256 {
        return Ok(Segment::MemberEnd);
    }
    if br.read_bits(1)? != 0 {
        return Ok(Segment::NewTableThenEnd);
    }
    let next_has_header = br.read_bits(1)? != 0;
    state.tables_read = !next_has_header;
    Ok(Segment::MemberEnd)
}

fn expand_ppmd(
    state: &mut Rar4DecoderState,
    br: &mut BitReader,
    produced: &mut usize,
    target_len: usize,
    mut out: Option<&mut Vec<u8>>,
    solid: bool,
) -> Result<Segment, Error> {
    br.byte_align();
    let mut rc = RangeDec::init(br)?;
    loop {
        if *produced >= target_len {
            if !solid {
                return Ok(Segment::MemberEnd);
            }
            let pb = state.ppmd.as_mut().ok_or(Error::Invalid)?;
            let esc_sym = pb.model.decode_symbol(&mut rc, br)?;
            if esc_sym != pb.escape {
                return Err(Error::Invalid);
            }
            let code = pb.model.decode_symbol(&mut rc, br)?;
            return match code {
                2 => Ok(Segment::MemberEnd),
                0 => Ok(Segment::NewTableThenEnd),
                _ => Err(Error::Invalid),
            };
        }

        let (sym, escape) = {
            let pb = state.ppmd.as_mut().ok_or(Error::Invalid)?;
            (pb.model.decode_symbol(&mut rc, br)?, pb.escape)
        };
        if sym != escape {
            emit_byte(state, sym, produced, out.as_deref_mut());
            continue;
        }
        let code = state
            .ppmd
            .as_mut()
            .ok_or(Error::Invalid)?
            .model
            .decode_symbol(&mut rc, br)?;
        match code {
            0 => return Ok(Segment::NewTable),
            2 => return Ok(Segment::MemberEnd),
            3 => read_filter_ppmd(state, &mut rc, br, *produced)?,
            4 => {
                let (d2, d1, d0, len_b) = {
                    let m = &mut state.ppmd.as_mut().ok_or(Error::Invalid)?.model;
                    (
                        u32::from(m.decode_symbol(&mut rc, br)?),
                        u32::from(m.decode_symbol(&mut rc, br)?),
                        u32::from(m.decode_symbol(&mut rc, br)?),
                        u32::from(m.decode_symbol(&mut rc, br)?),
                    )
                };
                let dist = ((d2 << 16) | (d1 << 8) | d0) + 2;
                emit_match(
                    state,
                    (dist, len_b + 32),
                    produced,
                    target_len,
                    out.as_deref_mut(),
                )?;
            }
            5 => {
                let len_b = u32::from(
                    state
                        .ppmd
                        .as_mut()
                        .ok_or(Error::Invalid)?
                        .model
                        .decode_symbol(&mut rc, br)?,
                );
                emit_match(
                    state,
                    (1, len_b + 4),
                    produced,
                    target_len,
                    out.as_deref_mut(),
                )?;
            }
            _ => emit_byte(state, escape, produced, out.as_deref_mut()),
        }
    }
}

fn read_filter_lz(
    state: &mut Rar4DecoderState,
    br: &mut BitReader,
    current_pos: usize,
) -> Result<(), Error> {
    let flags = br.read_bits(8)? as u8;
    let mut len = usize::from(flags & 0x07) + 1;
    if len == 7 {
        len = (br.read_bits(8)? as usize) + 7;
    } else if len == 8 {
        len = br.read_bits(16)? as usize;
    }
    if len == 0 {
        return Err(Error::Invalid);
    }
    let mut payload = Vec::with_capacity(len);
    for _ in 0..len {
        payload.push(br.read_bits(8)? as u8);
    }
    state
        .filters
        .parse_declaration(flags, &payload, current_pos, DICT_SIZE)
}

fn read_filter_ppmd(
    state: &mut Rar4DecoderState,
    rc: &mut RangeDec,
    br: &mut BitReader,
    current_pos: usize,
) -> Result<(), Error> {
    let flags = state
        .ppmd
        .as_mut()
        .ok_or(Error::Invalid)?
        .model
        .decode_symbol(rc, br)?;
    let mut len = usize::from(flags & 0x07) + 1;
    if len == 7 {
        let extra = state
            .ppmd
            .as_mut()
            .ok_or(Error::Invalid)?
            .model
            .decode_symbol(rc, br)?;
        len = usize::from(extra) + 7;
    } else if len == 8 {
        let m = &mut state.ppmd.as_mut().ok_or(Error::Invalid)?.model;
        let hi = usize::from(m.decode_symbol(rc, br)?);
        let lo = usize::from(m.decode_symbol(rc, br)?);
        len = (hi << 8) | lo;
    }
    if len == 0 {
        return Err(Error::Invalid);
    }
    let mut payload = Vec::with_capacity(len);
    {
        let m = &mut state.ppmd.as_mut().ok_or(Error::Invalid)?.model;
        for _ in 0..len {
            payload.push(m.decode_symbol(rc, br)?);
        }
    }
    state
        .filters
        .parse_declaration(flags, &payload, current_pos, DICT_SIZE)
}

#[inline]
fn emit_byte(
    state: &mut Rar4DecoderState,
    byte: u8,
    produced: &mut usize,
    out: Option<&mut Vec<u8>>,
) {
    if let Some(slot) = state.window.get_mut(state.window_pos) {
        *slot = byte;
    }
    state.window_pos = (state.window_pos + 1) & DICT_MASK;
    *produced += 1;
    if let Some(buf) = out {
        buf.push(byte);
    }
}

fn emit_match(
    state: &mut Rar4DecoderState,
    (offset, length): (u32, u32),
    produced: &mut usize,
    target_len: usize,
    mut out: Option<&mut Vec<u8>>,
) -> Result<(), Error> {
    let off = offset as usize;
    if off == 0 || off > DICT_SIZE {
        return Err(Error::Invalid);
    }
    let count = (length as usize).min(target_len.saturating_sub(*produced));
    for _ in 0..count {
        let src_pos = state.window_pos.wrapping_sub(off) & DICT_MASK;
        let b = state.window.get(src_pos).copied().unwrap_or(0);
        emit_byte(state, b, produced, out.as_deref_mut());
    }
    Ok(())
}

fn promote_offset(cache: &mut [u32; 4], idx: usize) -> u32 {
    let [d0, d1, d2, d3] = *cache;
    *cache = match idx {
        0 => [d0, d1, d2, d3],
        1 => [d1, d0, d2, d3],
        2 => [d2, d0, d1, d3],
        _ => [d3, d0, d1, d2],
    };
    let [front, ..] = *cache;
    front
}

fn push_offset(cache: &mut [u32; 4], offs: u32) {
    let [d0, d1, d2, _] = *cache;
    *cache = [offs, d0, d1, d2];
}
