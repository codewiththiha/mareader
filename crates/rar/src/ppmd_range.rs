//! Subbotin carryless range decoder and probability tables for `PPMd7`.

use crate::Error;
use crate::bits::BitReader;

pub(crate) const PPMD_INT_BITS: u32 = 7;
pub(crate) const PPMD_PERIOD_BITS: u32 = 7;
pub(crate) const PPMD_BIN_SCALE: u32 = 1 << (PPMD_INT_BITS + PPMD_PERIOD_BITS);
pub(crate) const MAX_FREQ: u8 = 124;
pub(crate) const NUM_INDEXES: usize = 38;

const TOP_VALUE: u32 = 1 << 24;
const BOT_VALUE: u32 = 1 << 15;

pub(crate) const EXP_ESCAPE: [u8; 16] = [25, 14, 9, 7, 5, 5, 4, 4, 4, 3, 3, 3, 2, 2, 2, 2];
pub(crate) const INIT_BIN_ESC: [u16; 8] = [
    0x3CDD, 0x1F3F, 0x59BF, 0x48F3, 0x64A1, 0x5ABC, 0x6632, 0x6051,
];

#[derive(Copy, Clone, Default)]
pub(crate) struct See {
    pub summ: u16,
    pub shift: u8,
    pub count: u8,
}

impl See {
    pub(crate) fn update(&mut self) {
        if self.shift < 7 {
            self.count = self.count.wrapping_sub(1);
            if self.count == 0 {
                self.summ = self.summ.wrapping_shl(1);
                let prev = self.shift;
                self.shift = self.shift.wrapping_add(1);
                self.count = 3u8.wrapping_shl(u32::from(prev));
            }
        }
    }
}

pub(crate) enum SeeRef {
    Dummy,
    Cell(usize, usize),
}

/// Subbotin carryless range decoder used by RAR 3.x / 4.x PPMd streams.
pub(crate) struct RangeDec {
    range: u32,
    code: u32,
    low: u32,
}

impl RangeDec {
    pub(crate) fn init(br: &mut BitReader) -> Result<Self, Error> {
        let mut code = 0u32;
        for _ in 0..4 {
            code = (code << 8) | u32::from(br.read_aligned_byte()?);
        }
        Ok(Self {
            range: u32::MAX,
            code,
            low: 0,
        })
    }

    #[inline]
    pub(crate) fn get_threshold(&mut self, total: u32) -> Result<u32, Error> {
        if total == 0 {
            return Err(Error::Invalid);
        }
        self.range /= total;
        if self.range == 0 {
            return Err(Error::Invalid);
        }
        Ok(self.code.wrapping_sub(self.low) / self.range)
    }

    #[inline]
    pub(crate) fn normalize(&mut self, br: &mut BitReader) -> Result<(), Error> {
        let mut steps = 0u32;
        loop {
            if (self.low ^ self.low.wrapping_add(self.range)) >= TOP_VALUE {
                if self.range >= BOT_VALUE {
                    break;
                }
                self.range = self.low.wrapping_neg() & (BOT_VALUE - 1);
            }
            let b = u32::from(br.read_aligned_byte()?);
            self.code = (self.code << 8) | b;
            self.range <<= 8;
            self.low <<= 8;
            steps += 1;
            if steps > 64 {
                return Err(Error::Invalid);
            }
        }
        Ok(())
    }

    #[inline]
    pub(crate) fn decode(
        &mut self,
        br: &mut BitReader,
        start: u32,
        size: u32,
    ) -> Result<(), Error> {
        self.low = self.low.wrapping_add(start.wrapping_mul(self.range));
        self.range = self.range.wrapping_mul(size);
        self.normalize(br)
    }

    #[inline]
    pub(crate) fn decode_bit(&mut self, br: &mut BitReader, size0: u32) -> Result<u32, Error> {
        let value = self.get_threshold(PPMD_BIN_SCALE)?;
        if value < size0 {
            self.decode(br, 0, size0)?;
            Ok(0)
        } else {
            self.decode(br, size0, PPMD_BIN_SCALE - size0)?;
            Ok(1)
        }
    }
}

pub(crate) const fn hi_bits_flag3(symbol: u32) -> u32 {
    ((symbol + 0xC0) >> 5) & 0x08
}

pub(crate) const fn hi_bits_flag4(symbol: u32) -> u32 {
    ((symbol + 0xC0) >> 4) & 0x10
}

pub(crate) fn build_lookup_tables() -> ([u8; 40], [u8; 128], [u8; 256], [u8; 256]) {
    let mut units2index = [0u8; 128];
    let mut index2units = [0u8; 40];
    let mut k = 0usize;
    for i in 0..NUM_INDEXES {
        let step = if i >= 12 { 4 } else { (i >> 2) + 1 };
        for _ in 0..step {
            if let Some(slot) = units2index.get_mut(k) {
                *slot = i as u8;
            }
            k += 1;
        }
        if let Some(slot) = index2units.get_mut(i) {
            *slot = k as u8;
        }
    }

    let mut ns2bs = [6u8; 256];
    let [b0, b1, ..] = &mut ns2bs;
    *b0 = 0;
    *b1 = 2;
    for slot in ns2bs.iter_mut().take(11).skip(2) {
        *slot = 4;
    }

    let mut ns2idx = [0u8; 256];
    let [n0, n1, n2, ..] = &mut ns2idx;
    *n0 = 0;
    *n1 = 1;
    *n2 = 2;
    let mut m = 3u8;
    let mut rem = 1u8;
    for slot in ns2idx.iter_mut().skip(3) {
        *slot = m;
        rem -= 1;
        if rem == 0 {
            m += 1;
            rem = m - 2;
        }
    }
    (index2units, units2index, ns2bs, ns2idx)
}
