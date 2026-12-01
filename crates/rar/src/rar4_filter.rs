//! Native execution of standard RAR 3.x/4.x VM filters by fingerprint.

use crate::Error;
use crate::bits::VmBitReader;

const WORK_LIMIT: usize = 0x40000;
const USER_GLOBAL_LIMIT: u32 = 0x2000 - 0x40;
const MAX_PROGS: usize = 4096;
const MAX_PENDING: usize = 8192;

const FP_DELTA: u64 = 0x1D_0E06_077D;
const FP_E8: u64 = 0x35_AD57_6887;
const FP_E8E9: u64 = 0x39_3CD7_E57E;
const FP_RGB: u64 = 0x95_1C2C_5DC8;
const FP_AUDIO: u64 = 0xD8_BC85_E701;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum StdFilter {
    Delta,
    E8,
    E8E9,
    Rgb,
    Audio,
}

#[derive(Clone, Copy)]
struct ProgramSlot {
    kind: StdFilter,
    old_length: usize,
}

#[derive(Clone, Copy)]
pub(crate) struct PendingRar4Filter {
    pub kind: StdFilter,
    pub start: usize,
    pub length: usize,
    pub reg0: u32,
    pub reg1: u32,
}

#[derive(Default)]
pub(crate) struct Rar4FilterBank {
    programs: Vec<ProgramSlot>,
    last_slot: usize,
    pub pending: Vec<PendingRar4Filter>,
}

impl Rar4FilterBank {
    pub(crate) fn reset_all(&mut self) {
        self.programs.clear();
        self.last_slot = 0;
        self.pending.clear();
    }

    pub(crate) fn clear_pending(&mut self) {
        self.pending.clear();
    }

    pub(crate) fn parse_declaration(
        &mut self,
        flags: u8,
        payload: &[u8],
        current_pos: usize,
        dict_size: usize,
    ) -> Result<(), Error> {
        let mut br = VmBitReader::new(payload, 0);
        let slot_idx = if (flags & 0x80) != 0 {
            let mut num = br.read_vm_uint()? as usize;
            if num == 0 {
                self.programs.clear();
                self.pending.clear();
            } else {
                num -= 1;
            }
            if num > self.programs.len() {
                return Err(Error::Invalid);
            }
            self.last_slot = num;
            num
        } else {
            self.last_slot
        };

        let is_new_prog = slot_idx == self.programs.len();
        if slot_idx > self.programs.len() {
            return Err(Error::Invalid);
        }

        let mut rel_start = br.read_vm_uint()? as usize;
        if (flags & 0x40) != 0 {
            rel_start = rel_start.checked_add(258).ok_or(Error::Invalid)?;
        }
        let start = current_pos.checked_add(rel_start).ok_or(Error::Invalid)?;

        let block_len = if (flags & 0x20) != 0 {
            br.read_vm_uint()? as usize
        } else {
            self.programs.get(slot_idx).map_or(0, |p| p.old_length)
        };
        if block_len > dict_size || block_len > WORK_LIMIT {
            return Err(Error::Invalid);
        }

        let mut regs = [0u32; 7];
        if (flags & 0x10) != 0 {
            let mask = br.read_bits(7)? as u8;
            for (i, slot) in regs.iter_mut().enumerate() {
                if (mask & (1u8 << i)) != 0 {
                    *slot = br.read_vm_uint()?;
                }
            }
        }

        let kind = if is_new_prog {
            if self.programs.len() >= MAX_PROGS {
                return Err(Error::Invalid);
            }
            let code_len = br.read_vm_uint()? as usize;
            if code_len == 0 || code_len > 0x10000 {
                return Err(Error::Invalid);
            }
            let mut bytecode = Vec::with_capacity(code_len);
            for _ in 0..code_len {
                bytecode.push(br.read_bits(8)? as u8);
            }
            let recognized = recognize_bytecode(&bytecode)?;
            self.programs.push(ProgramSlot {
                kind: recognized,
                old_length: block_len,
            });
            recognized
        } else {
            let slot = self.programs.get_mut(slot_idx).ok_or(Error::Invalid)?;
            slot.old_length = block_len;
            slot.kind
        };

        if (flags & 0x08) != 0 {
            let global_len = br.read_vm_uint()?;
            if global_len > USER_GLOBAL_LIMIT {
                return Err(Error::Invalid);
            }
            for _ in 0..global_len {
                let _ = br.read_bits(8)?;
            }
        }

        if self.pending.len() >= MAX_PENDING {
            return Err(Error::Invalid);
        }
        let [reg0, reg1, ..] = regs;
        self.pending.push(PendingRar4Filter {
            kind,
            start,
            length: block_len,
            reg0,
            reg1,
        });
        Ok(())
    }

    pub(crate) fn apply_all(&mut self, out: &mut [u8]) -> Result<(), Error> {
        self.pending.sort_by_key(|f| f.start);
        let mut border = 0usize;
        for flt in &self.pending {
            if flt.length == 0 || flt.start < border {
                continue;
            }
            let end = flt.start.checked_add(flt.length).ok_or(Error::Invalid)?;
            let slice = out.get_mut(flt.start..end).ok_or(Error::Invalid)?;
            execute_std_filter(flt, slice)?;
            border = end;
        }
        self.pending.clear();
        Ok(())
    }
}

fn recognize_bytecode(bytes: &[u8]) -> Result<StdFilter, Error> {
    let Some((&first, tail)) = bytes.split_first() else {
        return Err(Error::Invalid);
    };
    let mut xor = 0u8;
    for &b in tail {
        xor ^= b;
    }
    if xor != first {
        return Err(Error::Invalid);
    }
    let fp = ((bytes.len() as u64) << 32) | u64::from(crc32fast::hash(bytes));
    match fp {
        FP_DELTA => Ok(StdFilter::Delta),
        FP_E8 => Ok(StdFilter::E8),
        FP_E8E9 => Ok(StdFilter::E8E9),
        FP_RGB => Ok(StdFilter::Rgb),
        FP_AUDIO => Ok(StdFilter::Audio),
        _ => Err(Error::Unsupported),
    }
}

fn execute_std_filter(flt: &PendingRar4Filter, buf: &mut [u8]) -> Result<(), Error> {
    match flt.kind {
        StdFilter::Delta => run_delta(buf, flt.reg0 as usize),
        StdFilter::E8 => run_e8(buf, flt.start, false),
        StdFilter::E8E9 => run_e8(buf, flt.start, true),
        StdFilter::Rgb => run_rgb(buf, flt.reg0 as usize, flt.reg1 as usize),
        StdFilter::Audio => run_audio(buf, flt.reg0 as usize),
    }
}

fn run_delta(buf: &mut [u8], channels: usize) -> Result<(), Error> {
    if !(1..=1024).contains(&channels) || buf.len() > WORK_LIMIT / 2 {
        return Err(Error::Invalid);
    }
    let src = buf.to_vec();
    let mut src_idx = 0usize;
    for ch in 0..channels {
        let mut last = 0u8;
        let mut dst_idx = ch;
        while dst_idx < buf.len() {
            let d = src.get(src_idx).copied().unwrap_or(0);
            src_idx += 1;
            last = last.wrapping_sub(d);
            if let Some(slot) = buf.get_mut(dst_idx) {
                *slot = last;
            }
            dst_idx += channels;
        }
    }
    Ok(())
}

fn run_e8(buf: &mut [u8], base_pos: usize, e9_also: bool) -> Result<(), Error> {
    if buf.len() <= 4 {
        return Ok(());
    }
    let file_size: i32 = 0x0100_0000;
    let mut i = 0usize;
    while i <= buf.len() - 5 {
        let op = buf.get(i).copied().unwrap_or(0);
        if op == 0xE8 || (e9_also && op == 0xE9) {
            let cur_pos = (base_pos + i + 1) as u32;
            let s = buf.get(i + 1..i + 5).ok_or(Error::Invalid)?;
            let arr: [u8; 4] = s.try_into().map_err(|_| Error::Invalid)?;
            let addr = i32::from_le_bytes(arr);
            if addr < 0 {
                let neg_mag = (!addr as u32).wrapping_add(1);
                if cur_pos >= neg_mag
                    && let Some(dst) = buf.get_mut(i + 1..i + 5)
                {
                    dst.copy_from_slice(&addr.wrapping_add(file_size).to_le_bytes());
                }
            } else if addr < file_size
                && let Some(dst) = buf.get_mut(i + 1..i + 5)
            {
                let patched = (addr as u32).wrapping_sub(cur_pos);
                dst.copy_from_slice(&patched.to_le_bytes());
            }
            i += 5;
        } else {
            i += 1;
        }
    }
    Ok(())
}

fn run_rgb(buf: &mut [u8], stride: usize, byte_offset: usize) -> Result<(), Error> {
    let len = buf.len();
    if !(3..=WORK_LIMIT / 2).contains(&len) || stride > len || byte_offset > 2 {
        return Err(Error::Invalid);
    }
    let src = buf.to_vec();
    let mut src_idx = 0usize;
    for ch in 0..3usize {
        let mut cur = 0u8;
        let mut j = ch;
        while j < len {
            if j >= stride {
                let p0_idx = j - stride;
                let p0 = i32::from(buf.get(p0_idx).copied().unwrap_or(0));
                let p3 = i32::from(buf.get(p0_idx + 3).copied().unwrap_or(0));
                let b = i32::from(cur);
                let d1 = (p3 - p0).abs();
                let d2 = (b - p0).abs();
                let d3 = (p3 - p0 + b - p0).abs();
                if d1 > d2 || d1 > d3 {
                    cur = if d2 <= d3 { p3 as u8 } else { p0 as u8 };
                }
            }
            let diff = src.get(src_idx).copied().unwrap_or(0);
            src_idx += 1;
            cur = cur.wrapping_sub(diff);
            if let Some(slot) = buf.get_mut(j) {
                *slot = cur;
            }
            j += 3;
        }
    }
    let mut k = byte_offset;
    while k + 2 < len {
        let g = buf.get(k + 1).copied().unwrap_or(0);
        if let Some(r) = buf.get_mut(k) {
            *r = r.wrapping_add(g);
        }
        if let Some(b) = buf.get_mut(k + 2) {
            *b = b.wrapping_add(g);
        }
        k += 3;
    }
    Ok(())
}

fn run_audio(buf: &mut [u8], channels: usize) -> Result<(), Error> {
    if !(1..=128).contains(&channels) || buf.len() > WORK_LIMIT / 2 {
        return Err(Error::Invalid);
    }
    let src = buf.to_vec();
    let mut src_idx = 0usize;
    for ch in 0..channels {
        let mut weight = [0i32; 3];
        let mut delta = [0i32; 3];
        let mut err = [0i32; 7];
        let mut last_delta = 0i32;
        let mut last_byte = 0i32;
        let mut count = 0u32;
        let mut j = ch;
        while j < buf.len() {
            let d = (src.get(src_idx).copied().unwrap_or(0) as i8) as i32;
            src_idx += 1;
            let [d0, d1, _] = delta;
            delta = [last_delta, last_delta - d0, d1];
            let [nd0, nd1, nd2] = delta;
            let [w0, w1, w2] = weight;
            let pred = ((8 * last_byte + w0 * nd0 + w1 * nd1 + w2 * nd2) >> 3) & 0xFF;
            let byte = (pred - d) & 0xFF;
            let pe = d * 8;
            let [e0, e1, e2, e3, e4, e5, e6] = err;
            err = [
                e0 + pe.abs(),
                e1 + (pe - nd0).abs(),
                e2 + (pe + nd0).abs(),
                e3 + (pe - nd1).abs(),
                e4 + (pe + nd1).abs(),
                e5 + (pe - nd2).abs(),
                e6 + (pe + nd2).abs(),
            ];
            last_delta = ((byte - last_byte) as i8) as i32;
            last_byte = byte;
            if let Some(slot) = buf.get_mut(j) {
                *slot = byte as u8;
            }
            if (count & 0x1F) == 0 {
                let mut best = 0usize;
                let mut best_val = err.first().copied().unwrap_or(0);
                for (k, &v) in err.iter().enumerate().skip(1) {
                    if v < best_val {
                        best = k;
                        best_val = v;
                    }
                }
                err = [0; 7];
                adjust_audio_weight(&mut weight, best);
            }
            count += 1;
            j += channels;
        }
    }
    Ok(())
}

fn adjust_audio_weight(weight: &mut [i32; 3], best: usize) {
    let [w0, w1, w2] = weight;
    match best {
        1 if *w0 >= -16 => *w0 -= 1,
        2 if *w0 < 16 => *w0 += 1,
        3 if *w1 >= -16 => *w1 -= 1,
        4 if *w1 < 16 => *w1 += 1,
        5 if *w2 >= -16 => *w2 -= 1,
        6 if *w2 < 16 => *w2 += 1,
        _ => {}
    }
}
