//! Shared MSB-first bit readers and canonical prefix-code Huffman tables.

use crate::Error;

pub(crate) const MAX_CODE_LEN: usize = 15;
const PRIMARY_BITS: u32 = 10;
const PRIMARY_SIZE: usize = 1 << PRIMARY_BITS;
const LUT_LEN_SHIFT: u32 = 11;
const LUT_SYM_MASK: u16 = (1 << LUT_LEN_SHIFT) - 1;

/// MSB-first bitstream reader over a byte buffer with an exact bit ceiling.
pub(crate) struct BitReader {
    data: Vec<u8>,
    byte_pos: usize,
    bit_buf: u64,
    avail: u32,
    bits_left: usize,
}

impl BitReader {
    pub(crate) fn new(data: Vec<u8>) -> Self {
        let bits_left = data.len().saturating_mul(8);
        Self {
            data,
            byte_pos: 0,
            bit_buf: 0,
            avail: 0,
            bits_left,
        }
    }

    pub(crate) fn with_last_byte_bits(data: Vec<u8>, last_bits: u8) -> Self {
        let valid_last = usize::from(last_bits.clamp(1, 8));
        let bits_left = if data.is_empty() {
            0
        } else {
            (data.len() - 1).saturating_mul(8) + valid_last
        };
        Self {
            data,
            byte_pos: 0,
            bit_buf: 0,
            avail: 0,
            bits_left,
        }
    }

    #[inline]
    pub(crate) fn bits_remaining(&self) -> usize {
        self.bits_left
    }

    #[inline]
    pub(crate) fn at_end(&self) -> bool {
        self.bits_left == 0
    }

    fn refill(&mut self) {
        while self.avail <= 56 {
            let Some(&b) = self.data.get(self.byte_pos) else {
                break;
            };
            self.byte_pos += 1;
            self.bit_buf = (self.bit_buf << 8) | u64::from(b);
            self.avail += 8;
        }
    }

    /// Peeks the top `n` (`0..=32`) bits without consuming them.
    #[inline]
    pub(crate) fn peek(&mut self, n: u32) -> Result<u32, Error> {
        if n == 0 {
            return Ok(0);
        }
        if (n as usize) > self.bits_left || n > 32 {
            return Err(Error::Invalid);
        }
        if self.avail < n {
            self.refill();
        }
        if self.avail < n {
            return Err(Error::Invalid);
        }
        let shift = self.avail - n;
        let mask = if n == 32 {
            u64::from(u32::MAX)
        } else {
            (1u64 << n) - 1
        };
        Ok(((self.bit_buf >> shift) & mask) as u32)
    }

    /// Advances past `n` already-peeked bits.
    #[inline]
    pub(crate) fn skip(&mut self, n: u32) -> Result<(), Error> {
        let count = n as usize;
        if count > self.bits_left {
            return Err(Error::Invalid);
        }
        if self.avail < n {
            self.refill();
        }
        if self.avail < n {
            return Err(Error::Invalid);
        }
        self.avail -= n;
        self.bits_left -= count;
        Ok(())
    }

    /// Reads and consumes `n` (`0..=32`) MSB-first bits.
    #[inline]
    pub(crate) fn read_bits(&mut self, n: u32) -> Result<u32, Error> {
        if n == 0 {
            return Ok(0);
        }
        let v = self.peek(n)?;
        self.skip(n)?;
        Ok(v)
    }

    /// Skips remaining partial-byte bits to land on the next byte boundary.
    pub(crate) fn byte_align(&mut self) {
        let rem = self.bits_left & 7;
        if rem != 0 {
            let _ = self.skip(rem as u32);
        }
    }

    /// Reads one byte from a byte-aligned stream (used by PPMd range coder).
    pub(crate) fn read_aligned_byte(&mut self) -> Result<u8, Error> {
        self.read_bits(8).map(|v| v as u8)
    }
}

/// Slice-backed MSB-first bit reader for RAR4 standard VM filter headers.
pub(crate) struct VmBitReader<'a> {
    bytes: &'a [u8],
    offset: usize,
    bits: u64,
    avail: u32,
}

impl<'a> VmBitReader<'a> {
    pub(crate) fn new(bytes: &'a [u8], offset: usize) -> Self {
        Self {
            bytes,
            offset,
            bits: 0,
            avail: 0,
        }
    }

    pub(crate) fn read_bits(&mut self, n: u32) -> Result<u32, Error> {
        if n == 0 {
            return Ok(0);
        }
        while self.avail < n {
            let &b = self.bytes.get(self.offset).ok_or(Error::Invalid)?;
            self.offset += 1;
            self.bits = (self.bits << 8) | u64::from(b);
            self.avail += 8;
        }
        self.avail -= n;
        let mask = if n == 32 {
            u64::from(u32::MAX)
        } else {
            (1u64 << n) - 1
        };
        Ok(((self.bits >> self.avail) & mask) as u32)
    }

    /// Reads a variable-width RARVM integer (`2`-bit length selector).
    pub(crate) fn read_vm_uint(&mut self) -> Result<u32, Error> {
        match self.read_bits(2)? {
            0 => self.read_bits(4),
            1 => {
                let v = self.read_bits(8)?;
                if v >= 16 {
                    Ok(v)
                } else {
                    Ok(0xFFFF_FF00 | (v << 4) | self.read_bits(4)?)
                }
            }
            2 => self.read_bits(16),
            _ => self.read_bits(32),
        }
    }
}

/// Canonical prefix-free Huffman decoder shared by RAR4 and RAR5 streams.
#[derive(Clone)]
pub(crate) struct HuffmanTable {
    counts: [u16; MAX_CODE_LEN + 1],
    first_code: [u32; MAX_CODE_LEN + 1],
    first_idx: [u16; MAX_CODE_LEN + 1],
    symbols: Vec<u16>,
    max_len: u8,
    lut: Box<[u16; PRIMARY_SIZE]>,
}

impl HuffmanTable {
    pub(crate) fn from_lengths(lengths: &[u8]) -> Result<Self, Error> {
        let mut counts = [0u16; MAX_CODE_LEN + 1];
        let mut max_len = 0u8;
        for &len in lengths {
            let l = usize::from(len);
            if l > MAX_CODE_LEN {
                return Err(Error::Invalid);
            }
            if l > 0 {
                if let Some(slot) = counts.get_mut(l) {
                    *slot = slot.saturating_add(1);
                }
                if len > max_len {
                    max_len = len;
                }
            }
        }

        if max_len == 0 {
            return Ok(Self {
                counts,
                first_code: [0; MAX_CODE_LEN + 1],
                first_idx: [0; MAX_CODE_LEN + 1],
                symbols: vec![0; lengths.len()],
                max_len: 0,
                lut: Box::new([0; PRIMARY_SIZE]),
            });
        }

        let mut kraft = 0u32;
        for l in 1..=MAX_CODE_LEN {
            let c = u32::from(counts.get(l).copied().unwrap_or(0));
            kraft = kraft.saturating_add(c << (MAX_CODE_LEN - l));
        }
        if kraft > (1u32 << MAX_CODE_LEN) {
            return Err(Error::Invalid);
        }

        let mut first_code = [0u32; MAX_CODE_LEN + 1];
        let mut first_idx = [0u16; MAX_CODE_LEN + 1];
        let mut code = 0u32;
        let mut idx = 0u16;
        for l in 1..=MAX_CODE_LEN {
            code <<= 1;
            let count = counts.get(l).copied().unwrap_or(0);
            if let Some(fc) = first_code.get_mut(l) {
                *fc = code;
            }
            if let Some(fi) = first_idx.get_mut(l) {
                *fi = idx;
            }
            code += u32::from(count);
            idx = idx.saturating_add(count);
        }

        let mut symbols = vec![0u16; lengths.len()];
        let mut next_idx = first_idx;
        for (sym, &len) in lengths.iter().enumerate() {
            let l = usize::from(len);
            if l > 0
                && let Some(slot_idx) = next_idx.get_mut(l)
            {
                if let Some(dst) = symbols.get_mut(usize::from(*slot_idx)) {
                    *dst = sym as u16;
                }
                *slot_idx = slot_idx.saturating_add(1);
            }
        }

        let mut lut = Box::new([0u16; PRIMARY_SIZE]);
        let mut next_code = first_code;
        for (sym, &len) in lengths.iter().enumerate() {
            let l = usize::from(len);
            if l == 0 {
                continue;
            }
            let Some(cur_code) = next_code.get_mut(l) else {
                continue;
            };
            let c = *cur_code;
            *cur_code += 1;
            if u32::from(len) > PRIMARY_BITS {
                continue;
            }
            let shift = PRIMARY_BITS - u32::from(len);
            let start = (c << shift) as usize;
            let end = start + (1usize << shift);
            let packed = (sym as u16) | (u16::from(len) << LUT_LEN_SHIFT);
            for slot in lut.iter_mut().take(end).skip(start) {
                *slot = packed;
            }
        }

        Ok(Self {
            counts,
            first_code,
            first_idx,
            symbols,
            max_len,
            lut,
        })
    }

    /// Decodes one canonical Huffman symbol from `reader`.
    pub(crate) fn decode(&self, reader: &mut BitReader) -> Result<u16, Error> {
        if self.max_len == 0 {
            return Err(Error::Invalid);
        }
        let max = u32::from(self.max_len);
        let mut min_len = 1u32;

        if let Ok(idx) = reader.peek(PRIMARY_BITS) {
            let entry = self.lut.get(idx as usize).copied().unwrap_or(0);
            let len = u32::from(entry >> LUT_LEN_SHIFT);
            if len > 0 {
                reader.skip(len)?;
                return Ok(entry & LUT_SYM_MASK);
            }
            min_len = PRIMARY_BITS + 1;
        }

        let lookahead = peek_padded(reader, max)?;
        for len in min_len..=max {
            let l = len as usize;
            let count = u32::from(self.counts.get(l).copied().unwrap_or(0));
            if count == 0 {
                continue;
            }
            let first = self.first_code.get(l).copied().unwrap_or(0);
            let code = lookahead >> (max - len);
            if code >= first && code < first + count {
                let base = u32::from(self.first_idx.get(l).copied().unwrap_or(0));
                let pos = (base + (code - first)) as usize;
                let &sym = self.symbols.get(pos).ok_or(Error::Invalid)?;
                reader.skip(len)?;
                return Ok(sym);
            }
        }
        Err(Error::Invalid)
    }
}

fn peek_padded(reader: &mut BitReader, n: u32) -> Result<u32, Error> {
    if let Ok(v) = reader.peek(n) {
        return Ok(v);
    }
    let rem = reader.bits_remaining();
    if rem == 0 {
        return Err(Error::Invalid);
    }
    let avail = (rem as u32).min(n);
    let v = reader.peek(avail)?;
    Ok(v << (n - avail))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_huffman_decodes_short_and_long_codes() {
        let Ok(table) = HuffmanTable::from_lengths(&[2, 1, 3, 3]) else {
            assert_eq!(1, 2, "valid canonical lengths must build");
            return;
        };
        // Codes: sym1=0, sym0=10, sym3=111, sym2=110 (0x5F00).
        let mut br = BitReader::new(vec![0x5F, 0x00]);
        assert_eq!(table.decode(&mut br), Ok(1));
        assert_eq!(table.decode(&mut br), Ok(0));
        assert_eq!(table.decode(&mut br), Ok(3));
        assert_eq!(table.decode(&mut br), Ok(2));
    }

    #[test]
    fn oversubscribed_tree_is_rejected() {
        assert_eq!(
            HuffmanTable::from_lengths(&[1, 1, 2]).err(),
            Some(Error::Invalid)
        );
    }
}
