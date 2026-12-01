//! Safe index-addressed arena and unit block allocator for `PPMd7`.

use crate::Error;
use crate::ppmd_range::NUM_INDEXES;

pub(crate) const UNIT_SIZE: u32 = 12;
pub(crate) const STATE_SIZE: u32 = 6;
const EMPTY_NODE: u16 = 0;

#[derive(Copy, Clone, PartialEq, Eq, Default)]
pub(crate) struct UnitRef(pub u32);

impl UnitRef {
    pub const NULL: Self = Self(0);

    #[inline]
    pub fn is_null(self) -> bool {
        self.0 == 0
    }

    #[inline]
    pub fn add_units(self, nu: u32) -> Self {
        Self(self.0.wrapping_add(nu.wrapping_mul(UNIT_SIZE)))
    }

    #[inline]
    pub fn as_ctx(self) -> CtxRef {
        CtxRef(self.0)
    }

    #[inline]
    pub fn as_states(self) -> StateRef {
        StateRef(self.0)
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Default)]
pub(crate) struct CtxRef(pub u32);

impl CtxRef {
    pub const NULL: Self = Self(0);

    #[inline]
    pub fn is_null(self) -> bool {
        self.0 == 0
    }

    #[inline]
    pub fn one_state(self) -> StateRef {
        StateRef(self.0.wrapping_add(2))
    }
}

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Default)]
pub(crate) struct StateRef(pub u32);

impl StateRef {
    pub const NULL: Self = Self(0);

    #[inline]
    pub fn add(self, n: u32) -> Self {
        Self(self.0.wrapping_add(n.wrapping_mul(STATE_SIZE)))
    }

    #[inline]
    pub fn next(self) -> Self {
        Self(self.0.wrapping_add(STATE_SIZE))
    }

    #[inline]
    pub fn prev(self) -> Self {
        Self(self.0.wrapping_sub(STATE_SIZE))
    }

    #[inline]
    pub fn as_unit(self) -> UnitRef {
        UnitRef(self.0)
    }
}

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Default)]
pub(crate) struct Successor(pub u32);

impl Successor {
    pub const NULL: Self = Self(0);

    #[inline]
    pub fn is_null(self) -> bool {
        self.0 == 0
    }

    #[inline]
    pub fn is_real_context(self, units_start: u32) -> bool {
        self.0 >= units_start
    }

    #[inline]
    pub fn context(self) -> CtxRef {
        CtxRef(self.0)
    }
}

/// Unified byte arena holding the growing text history and context/state units.
pub(crate) struct Arena {
    bytes: Vec<u8>,
}

impl Arena {
    pub(crate) fn new(size: usize) -> Result<Self, Error> {
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(size).map_err(|_| Error::TooLarge)?;
        bytes.resize(size, 0);
        Ok(Self { bytes })
    }

    #[inline]
    pub(crate) fn text(&self, pos: u32) -> u8 {
        self.bytes.get(pos as usize).copied().unwrap_or(0)
    }

    #[inline]
    pub(crate) fn set_text(&mut self, pos: u32, val: u8) {
        if let Some(slot) = self.bytes.get_mut(pos as usize) {
            *slot = val;
        }
    }

    #[inline]
    fn u16_at(&self, off: u32) -> u16 {
        let i = off as usize;
        let Some(s) = self.bytes.get(i..i + 2) else {
            return 0;
        };
        let Ok(arr) = s.try_into() else {
            return 0;
        };
        u16::from_le_bytes(arr)
    }

    #[inline]
    fn set_u16_at(&mut self, off: u32, val: u16) {
        let i = off as usize;
        if let Some(dst) = self.bytes.get_mut(i..i + 2) {
            dst.copy_from_slice(&val.to_le_bytes());
        }
    }

    #[inline]
    fn u32_at(&self, off: u32) -> u32 {
        let i = off as usize;
        let Some(s) = self.bytes.get(i..i + 4) else {
            return 0;
        };
        let Ok(arr) = s.try_into() else {
            return 0;
        };
        u32::from_le_bytes(arr)
    }

    #[inline]
    fn set_u32_at(&mut self, off: u32, val: u32) {
        let i = off as usize;
        if let Some(dst) = self.bytes.get_mut(i..i + 4) {
            dst.copy_from_slice(&val.to_le_bytes());
        }
    }

    #[inline]
    pub(crate) fn copy_units(&mut self, src: UnitRef, dst: UnitRef, nu: u32) {
        let len = (nu as usize).saturating_mul(UNIT_SIZE as usize);
        let s = src.0 as usize;
        let d = dst.0 as usize;
        if s.saturating_add(len) <= self.bytes.len() && d.saturating_add(len) <= self.bytes.len() {
            self.bytes.copy_within(s..s + len, d);
        }
    }

    #[inline]
    pub(crate) fn state(&self, st: StateRef) -> [u8; 6] {
        let i = st.0 as usize;
        self.bytes
            .get(i..i + 6)
            .and_then(|s| s.try_into().ok())
            .unwrap_or([0; 6])
    }

    #[inline]
    pub(crate) fn set_state(&mut self, st: StateRef, val: [u8; 6]) {
        let i = st.0 as usize;
        if let Some(dst) = self.bytes.get_mut(i..i + 6) {
            dst.copy_from_slice(&val);
        }
    }

    #[inline]
    pub(crate) fn states_slice(&self, stats: StateRef, n: u32) -> &[u8] {
        let start = stats.0 as usize;
        let len = (n as usize).saturating_mul(STATE_SIZE as usize);
        self.bytes
            .get(start..start.saturating_add(len))
            .unwrap_or(&[])
    }

    #[inline]
    pub(crate) fn symbol(&self, st: StateRef) -> u8 {
        self.bytes.get(st.0 as usize).copied().unwrap_or(0)
    }

    #[inline]
    pub(crate) fn set_symbol(&mut self, st: StateRef, val: u8) {
        if let Some(slot) = self.bytes.get_mut(st.0 as usize) {
            *slot = val;
        }
    }

    #[inline]
    pub(crate) fn freq(&self, st: StateRef) -> u8 {
        self.bytes.get(st.0 as usize + 1).copied().unwrap_or(0)
    }

    #[inline]
    pub(crate) fn set_freq(&mut self, st: StateRef, val: u8) {
        if let Some(slot) = self.bytes.get_mut(st.0 as usize + 1) {
            *slot = val;
        }
    }

    #[inline]
    pub(crate) fn successor(&self, st: StateRef) -> Successor {
        Successor(self.u32_at(st.0.wrapping_add(2)))
    }

    #[inline]
    pub(crate) fn set_successor(&mut self, st: StateRef, val: Successor) {
        self.set_u32_at(st.0.wrapping_add(2), val.0);
    }

    #[inline]
    pub(crate) fn swap_states(&mut self, a: StateRef, b: StateRef) {
        let va = self.state(a);
        let vb = self.state(b);
        self.set_state(a, vb);
        self.set_state(b, va);
    }

    #[inline]
    pub(crate) fn num_stats(&self, ctx: CtxRef) -> u32 {
        u32::from(self.u16_at(ctx.0))
    }

    #[inline]
    pub(crate) fn set_num_stats(&mut self, ctx: CtxRef, val: u32) {
        self.set_u16_at(ctx.0, val as u16);
    }

    #[inline]
    pub(crate) fn summ_freq(&self, ctx: CtxRef) -> u32 {
        u32::from(self.u16_at(ctx.0.wrapping_add(2)))
    }

    #[inline]
    pub(crate) fn set_summ_freq(&mut self, ctx: CtxRef, val: u32) {
        self.set_u16_at(ctx.0.wrapping_add(2), val as u16);
    }

    #[inline]
    pub(crate) fn stats(&self, ctx: CtxRef) -> StateRef {
        StateRef(self.u32_at(ctx.0.wrapping_add(4)))
    }

    #[inline]
    pub(crate) fn set_stats(&mut self, ctx: CtxRef, val: StateRef) {
        self.set_u32_at(ctx.0.wrapping_add(4), val.0);
    }

    #[inline]
    pub(crate) fn suffix(&self, ctx: CtxRef) -> CtxRef {
        CtxRef(self.u32_at(ctx.0.wrapping_add(8)))
    }

    #[inline]
    pub(crate) fn set_suffix(&mut self, ctx: CtxRef, val: CtxRef) {
        self.set_u32_at(ctx.0.wrapping_add(8), val.0);
    }

    #[inline]
    pub(crate) fn stamp(&self, node: UnitRef) -> u16 {
        self.u16_at(node.0)
    }

    #[inline]
    pub(crate) fn set_stamp(&mut self, node: UnitRef, val: u16) {
        self.set_u16_at(node.0, val);
    }

    #[inline]
    pub(crate) fn nu(&self, node: UnitRef) -> u32 {
        u32::from(self.u16_at(node.0.wrapping_add(2)))
    }

    #[inline]
    pub(crate) fn set_nu(&mut self, node: UnitRef, val: u32) {
        self.set_u16_at(node.0.wrapping_add(2), val as u16);
    }

    #[inline]
    pub(crate) fn node_next(&self, node: UnitRef) -> UnitRef {
        UnitRef(self.u32_at(node.0.wrapping_add(4)))
    }

    #[inline]
    pub(crate) fn set_node_next(&mut self, node: UnitRef, val: UnitRef) {
        self.set_u32_at(node.0.wrapping_add(4), val.0);
    }

    #[inline]
    pub(crate) fn free_link(&self, node: UnitRef) -> UnitRef {
        UnitRef(self.u32_at(node.0))
    }

    #[inline]
    pub(crate) fn set_free_link(&mut self, node: UnitRef, val: UnitRef) {
        self.set_u32_at(node.0, val.0);
    }
}

/// Slab/bump unit allocator managing `Arena` free lists and coalescing.
pub(crate) struct FreePool {
    pub size: u32,
    pub glue_count: u32,
    pub align_offset: u32,
    pub lo_unit: u32,
    pub hi_unit: u32,
    pub text: u32,
    pub units_start: u32,
    pub index2units: [u8; 40],
    pub units2index: [u8; 128],
    pub free_list: [UnitRef; NUM_INDEXES],
    pub mem: Arena,
}

impl FreePool {
    pub(crate) fn new(
        mem_size: u32,
        index2units: [u8; 40],
        units2index: [u8; 128],
    ) -> Result<Self, Error> {
        let align_offset = 4u32.wrapping_sub(mem_size) & 3;
        let total = (align_offset as usize)
            .checked_add(mem_size as usize)
            .and_then(|t| t.checked_add(UNIT_SIZE as usize))
            .ok_or(Error::TooLarge)?;
        let mem = Arena::new(total)?;
        Ok(Self {
            size: mem_size,
            glue_count: 0,
            align_offset,
            lo_unit: 0,
            hi_unit: 0,
            text: 0,
            units_start: 0,
            index2units,
            units2index,
            free_list: [UnitRef::NULL; NUM_INDEXES],
            mem,
        })
    }

    pub(crate) fn reset_layout(&mut self) -> (CtxRef, StateRef) {
        self.free_list = [UnitRef::NULL; NUM_INDEXES];
        self.text = self.align_offset;
        self.hi_unit = self.text + self.size;
        self.units_start = self.hi_unit - self.size / 8 / UNIT_SIZE * 7 * UNIT_SIZE;
        self.lo_unit = self.units_start;
        self.glue_count = 0;

        self.hi_unit -= UNIT_SIZE;
        let mc = UnitRef(self.hi_unit).as_ctx();
        let s = UnitRef(self.lo_unit).as_states();
        self.lo_unit += (256 / 2) * UNIT_SIZE;
        (mc, s)
    }

    #[inline]
    pub(crate) fn idx2units(&self, idx: usize) -> u32 {
        u32::from(self.index2units.get(idx).copied().unwrap_or(0))
    }

    #[inline]
    pub(crate) fn units2idx(&self, nu_minus_1: usize) -> usize {
        usize::from(self.units2index.get(nu_minus_1).copied().unwrap_or(0))
    }

    pub(crate) fn insert_node(&mut self, node: UnitRef, indx: usize) {
        let head = self.free_list.get(indx).copied().unwrap_or(UnitRef::NULL);
        self.mem.set_free_link(node, head);
        if let Some(slot) = self.free_list.get_mut(indx) {
            *slot = node;
        }
    }

    pub(crate) fn remove_node(&mut self, indx: usize) -> UnitRef {
        let node = self.free_list.get(indx).copied().unwrap_or(UnitRef::NULL);
        let next = self.mem.free_link(node);
        if let Some(slot) = self.free_list.get_mut(indx) {
            *slot = next;
        }
        node
    }

    pub(crate) fn split_block(&mut self, ptr: UnitRef, old_idx: usize, new_idx: usize) {
        let new_u = self.idx2units(new_idx);
        let nu = self.idx2units(old_idx).saturating_sub(new_u);
        if nu == 0 {
            return;
        }
        let tail = ptr.add_units(new_u);
        let mut i = self.units2idx(nu as usize - 1);
        if self.idx2units(i) != nu {
            i = i.saturating_sub(1);
            let k = self.idx2units(i);
            self.insert_node(tail.add_units(k), (nu - k - 1) as usize);
        }
        self.insert_node(tail, i);
    }

    fn glue_free_blocks(&mut self) {
        let mut n = UnitRef::NULL;
        self.glue_count = 255;
        if self.lo_unit != self.hi_unit {
            self.mem.set_stamp(UnitRef(self.lo_unit), 1);
        }
        for i in 0..NUM_INDEXES {
            let nu = self.idx2units(i);
            let mut next = self.free_list.get(i).copied().unwrap_or(UnitRef::NULL);
            if let Some(slot) = self.free_list.get_mut(i) {
                *slot = UnitRef::NULL;
            }
            while !next.is_null() {
                let node = next;
                next = self.mem.free_link(node);
                self.mem.set_stamp(node, EMPTY_NODE);
                self.mem.set_nu(node, nu);
                self.mem.set_node_next(node, n);
                n = node;
            }
        }
        let mut head = n;
        let mut prev: Option<UnitRef> = None;
        while !n.is_null() {
            let node = n;
            let mut nu = self.mem.nu(node);
            n = self.mem.node_next(node);
            if nu == 0 {
                match prev {
                    None => head = n,
                    Some(p) => self.mem.set_node_next(p, n),
                }
            } else {
                prev = Some(node);
                loop {
                    let node2 = node.add_units(nu);
                    if self.mem.stamp(node2) != EMPTY_NODE {
                        break;
                    }
                    let add = self.mem.nu(node2);
                    if nu + add >= 0x10000 {
                        break;
                    }
                    nu += add;
                    self.mem.set_nu(node, nu);
                    self.mem.set_nu(node2, 0);
                }
            }
        }
        let mut cur = head;
        while !cur.is_null() {
            let mut node = cur;
            let mut nu = self.mem.nu(node);
            cur = self.mem.node_next(node);
            if nu == 0 {
                continue;
            }
            while nu > 128 {
                self.insert_node(node, NUM_INDEXES - 1);
                nu -= 128;
                node = node.add_units(128);
            }
            let mut idx = self.units2idx(nu as usize - 1);
            if self.idx2units(idx) != nu {
                idx = idx.saturating_sub(1);
                let k = self.idx2units(idx);
                self.insert_node(node.add_units(k), (nu - k - 1) as usize);
            }
            self.insert_node(node, idx);
        }
    }

    pub(crate) fn alloc_units(&mut self, index: usize) -> Option<UnitRef> {
        if !self
            .free_list
            .get(index)
            .copied()
            .unwrap_or(UnitRef::NULL)
            .is_null()
        {
            return Some(self.remove_node(index));
        }
        let num_bytes = self.idx2units(index) * UNIT_SIZE;
        if self.hi_unit - self.lo_unit >= num_bytes {
            let out = UnitRef(self.lo_unit);
            self.lo_unit += num_bytes;
            return Some(out);
        }
        self.alloc_units_rare(index)
    }

    pub(crate) fn alloc_units_rare(&mut self, index: usize) -> Option<UnitRef> {
        if self.glue_count == 0 {
            self.glue_free_blocks();
            if !self
                .free_list
                .get(index)
                .copied()
                .unwrap_or(UnitRef::NULL)
                .is_null()
            {
                return Some(self.remove_node(index));
            }
        }
        let mut i = index;
        loop {
            i += 1;
            if i >= NUM_INDEXES {
                let num_bytes = self.idx2units(index) * UNIT_SIZE;
                self.glue_count = self.glue_count.wrapping_sub(1);
                return if self.units_start - self.text > num_bytes {
                    self.units_start -= num_bytes;
                    Some(UnitRef(self.units_start))
                } else {
                    None
                };
            }
            if !self
                .free_list
                .get(i)
                .copied()
                .unwrap_or(UnitRef::NULL)
                .is_null()
            {
                break;
            }
        }
        let block = self.remove_node(i);
        self.split_block(block, i, index);
        Some(block)
    }
}
