//! Public-domain PPMd variant H (`PPMd7`) context-tree probability model.

use crate::Error;
use crate::bits::BitReader;
use crate::ppmd_mem::{CtxRef, FreePool, STATE_SIZE, StateRef, Successor, UNIT_SIZE, UnitRef};
use crate::ppmd_range::{
    EXP_ESCAPE, INIT_BIN_ESC, MAX_FREQ, PPMD_BIN_SCALE, PPMD_INT_BITS, PPMD_PERIOD_BITS, RangeDec,
    See, SeeRef, build_lookup_tables, hi_bits_flag3, hi_bits_flag4,
};

/// Stateful PPMd-H context model shared across RAR4 blocks and solid files.
pub(crate) struct Ppmd7Model {
    min_context: CtxRef,
    max_context: CtxRef,
    found_state: StateRef,
    order_fall: u32,
    init_esc: u32,
    prev_success: u32,
    max_order: u32,
    hi_bits_flag: u32,
    run_length: i32,
    init_rl: i32,
    ns2bs_index: [u8; 256],
    ns2index: [u8; 256],
    dummy_see: See,
    see: [[See; 16]; 25],
    bin_summ: [[u16; 64]; 128],
    pool: FreePool,
}

impl Ppmd7Model {
    pub(crate) fn new(max_order: u32, mem_size: u32) -> Result<Self, Error> {
        if !(2..=64).contains(&max_order) || mem_size < 2048 {
            return Err(Error::Invalid);
        }
        let (index2units, units2index, ns2bs_index, ns2index) = build_lookup_tables();
        let pool = FreePool::new(mem_size, index2units, units2index)?;
        let mut model = Self {
            min_context: CtxRef::NULL,
            max_context: CtxRef::NULL,
            found_state: StateRef::NULL,
            order_fall: 0,
            init_esc: 0,
            prev_success: 0,
            max_order,
            hi_bits_flag: 0,
            run_length: 0,
            init_rl: 0,
            ns2bs_index,
            ns2index,
            dummy_see: See::default(),
            see: [[See::default(); 16]; 25],
            bin_summ: [[0; 64]; 128],
            pool,
        };
        model.restart_model();
        Ok(model)
    }

    pub(crate) fn set_init_esc(&mut self, val: u32) {
        self.init_esc = val;
    }

    pub(crate) fn decode_symbol(
        &mut self,
        rc: &mut RangeDec,
        br: &mut BitReader,
    ) -> Result<u8, Error> {
        let mut char_mask = [u8::MAX; 256];
        let num_stats = self.pool.mem.num_stats(self.min_context);
        if num_stats == 0 || num_stats > 256 {
            return Err(Error::Invalid);
        }
        if num_stats != 1 {
            if let Some(sym) = self.decode_multi_top(rc, br, num_stats, &mut char_mask)? {
                return Ok(sym);
            }
        } else if let Some(sym) = self.decode_binary_top(rc, br, &mut char_mask)? {
            return Ok(sym);
        }
        self.decode_escaped(rc, br, &mut char_mask)
    }

    fn decode_multi_top(
        &mut self,
        rc: &mut RangeDec,
        br: &mut BitReader,
        num_stats: u32,
        char_mask: &mut [u8; 256],
    ) -> Result<Option<u8>, Error> {
        let stats = self.pool.mem.stats(self.min_context);
        let summ_freq = self.pool.mem.summ_freq(self.min_context);
        let mut count = rc.get_threshold(summ_freq)?;
        let hi_cnt = count;

        let f0 = u32::from(self.pool.mem.freq(stats));
        count = count.wrapping_sub(f0);
        if (count as i32) < 0 {
            rc.decode(br, 0, f0)?;
            self.found_state = stats;
            let sym = self.pool.mem.symbol(stats);
            self.update1_0();
            return Ok(Some(sym));
        }
        self.prev_success = 0;

        let mut s = stats;
        for _ in 1..num_stats {
            s = s.next();
            let freq = u32::from(self.pool.mem.freq(s));
            count = count.wrapping_sub(freq);
            if (count as i32) < 0 {
                let low = hi_cnt.wrapping_sub(count).wrapping_sub(freq);
                rc.decode(br, low, freq)?;
                self.found_state = s;
                let sym = self.pool.mem.symbol(s);
                self.update1();
                return Ok(Some(sym));
            }
        }
        if hi_cnt >= summ_freq {
            return Err(Error::Invalid);
        }
        let used = hi_cnt.wrapping_sub(count);
        rc.decode(br, used, summ_freq.wrapping_sub(used))?;
        self.hi_bits_flag = hi_bits_flag3(u32::from(self.pool.mem.symbol(self.found_state)));
        self.mask_symbols(char_mask, stats, num_stats);
        Ok(None)
    }

    fn decode_binary_top(
        &mut self,
        rc: &mut RangeDec,
        br: &mut BitReader,
        char_mask: &mut [u8; 256],
    ) -> Result<Option<u8>, Error> {
        let s = self.min_context.one_state();
        let (f_idx, c_idx) = self.bin_summ_indices(s);
        let pr = u32::from(self.bin_prob(f_idx, c_idx));
        let bit = rc.decode_bit(br, pr)?;
        let mean = (pr + (1 << (PPMD_PERIOD_BITS - 2))) >> PPMD_PERIOD_BITS;
        let updated = pr - mean;
        if bit == 0 {
            self.set_bin_prob(f_idx, c_idx, (updated + (1 << PPMD_INT_BITS)) as u16);
            let sym = self.pool.mem.symbol(s);
            self.update_bin(s);
            return Ok(Some(sym));
        }
        self.set_bin_prob(f_idx, c_idx, updated as u16);
        let esc_idx = ((updated >> 10) as usize) & 0x0F;
        self.init_esc = u32::from(EXP_ESCAPE.get(esc_idx).copied().unwrap_or(2));
        if let Some(slot) = char_mask.get_mut(usize::from(self.pool.mem.symbol(s))) {
            *slot = 0;
        }
        self.prev_success = 0;
        Ok(None)
    }

    fn decode_escaped(
        &mut self,
        rc: &mut RangeDec,
        br: &mut BitReader,
        char_mask: &mut [u8; 256],
    ) -> Result<u8, Error> {
        loop {
            let mut mc = self.min_context;
            let num_masked = self.pool.mem.num_stats(mc);
            while self.pool.mem.num_stats(mc) == num_masked {
                self.order_fall += 1;
                let sfx = self.pool.mem.suffix(mc);
                if sfx.is_null() {
                    return Err(Error::Invalid);
                }
                mc = sfx;
            }
            let stats = self.pool.mem.stats(mc);
            let num_stats = self.pool.mem.num_stats(mc);
            if num_stats <= num_masked || num_stats > 256 {
                return Err(Error::Invalid);
            }
            self.min_context = mc;

            let mut hi_cnt = 0u32;
            let (chunks, _) = self
                .pool
                .mem
                .states_slice(stats, num_stats)
                .as_chunks::<{ STATE_SIZE as usize }>();
            for &[sym, freq, ..] in chunks {
                let m = char_mask.get(usize::from(sym)).copied().unwrap_or(0);
                hi_cnt += u32::from(freq & m);
            }

            let (see_ref, mut freq_sum) = self.make_esc_freq(num_masked);
            freq_sum += hi_cnt;
            let mut count = rc.get_threshold(freq_sum)?;
            if count < hi_cnt {
                let target = count;
                let mut s = stats;
                let mut chosen_freq = 0u32;
                for _ in 0..num_stats {
                    let sym = self.pool.mem.symbol(s);
                    let m = char_mask.get(usize::from(sym)).copied().unwrap_or(0);
                    chosen_freq = u32::from(self.pool.mem.freq(s) & m);
                    count = count.wrapping_sub(chosen_freq);
                    if (count as i32) < 0 {
                        break;
                    }
                    s = s.next();
                }
                let low = target.wrapping_sub(count).wrapping_sub(chosen_freq);
                rc.decode(br, low, chosen_freq)?;
                self.see_mut(&see_ref).update();
                self.found_state = s;
                let sym = self.pool.mem.symbol(s);
                self.update2();
                return Ok(sym);
            }
            if count >= freq_sum {
                return Err(Error::Invalid);
            }
            rc.decode(br, hi_cnt, freq_sum - hi_cnt)?;
            let see = self.see_mut(&see_ref);
            see.summ = see.summ.wrapping_add(freq_sum as u16);
            self.mask_symbols(char_mask, stats, num_stats);
        }
    }

    fn restart_model(&mut self) {
        let (mc, s) = self.pool.reset_layout();
        self.order_fall = self.max_order;
        self.init_rl = -(self.max_order.min(12) as i32) - 1;
        self.run_length = self.init_rl;
        self.prev_success = 0;

        self.min_context = mc;
        self.max_context = mc;
        self.found_state = s;

        self.pool.mem.set_num_stats(mc, 256);
        self.pool.mem.set_summ_freq(mc, 257);
        self.pool.mem.set_stats(mc, s);
        self.pool.mem.set_suffix(mc, CtxRef::NULL);

        for i in 0..256u32 {
            let st = s.add(i);
            self.pool.mem.set_symbol(st, i as u8);
            self.pool.mem.set_freq(st, 1);
            self.pool.mem.set_successor(st, Successor::NULL);
        }

        for (i, row) in self.bin_summ.iter_mut().enumerate() {
            for (k, &esc) in INIT_BIN_ESC.iter().enumerate() {
                let val = (PPMD_BIN_SCALE - u32::from(esc) / (i as u32 + 2)) as u16;
                for m in (0..64).step_by(8) {
                    if let Some(cell) = row.get_mut(k + m) {
                        *cell = val;
                    }
                }
            }
        }

        for (i, row) in self.see.iter_mut().enumerate() {
            let summ = ((5 * i as u32 + 10) << (PPMD_PERIOD_BITS - 4)) as u16;
            for cell in row.iter_mut() {
                *cell = See {
                    summ,
                    shift: (PPMD_PERIOD_BITS - 4) as u8,
                    count: 4,
                };
            }
        }
        self.dummy_see = See {
            summ: 0,
            shift: PPMD_PERIOD_BITS as u8,
            count: 64,
        };
    }

    fn find_state(&self, ctx: CtxRef, sym: u8) -> StateRef {
        let mut s = self.pool.mem.stats(ctx);
        let n = self.pool.mem.num_stats(ctx);
        for _ in 0..n {
            if self.pool.mem.symbol(s) == sym {
                return s;
            }
            s = s.next();
        }
        s
    }

    fn create_successors(&mut self) -> Option<CtxRef> {
        let mut c = self.min_context;
        let up_branch = self.pool.mem.successor(self.found_state);
        let mut ps = [StateRef::NULL; 64];
        let mut num_ps = 0usize;
        if self.order_fall != 0 {
            let [first, ..] = &mut ps;
            *first = self.found_state;
            num_ps = 1;
        }
        while !self.pool.mem.suffix(c).is_null() {
            c = self.pool.mem.suffix(c);
            let s = if self.pool.mem.num_stats(c) != 1 {
                self.find_state(c, self.pool.mem.symbol(self.found_state))
            } else {
                c.one_state()
            };
            let succ = self.pool.mem.successor(s);
            if succ != up_branch {
                c = succ.context();
                if num_ps == 0 {
                    return Some(c);
                }
                break;
            }
            let slot = ps.get_mut(num_ps)?;
            *slot = s;
            num_ps += 1;
        }

        let new_sym = self.pool.mem.text(up_branch.0);
        let next_branch = Successor(up_branch.0 + 1);
        let new_freq = if self.pool.mem.num_stats(c) == 1 {
            self.pool.mem.freq(c.one_state())
        } else {
            let s = self.find_state(c, new_sym);
            let cf = u32::from(self.pool.mem.freq(s)).saturating_sub(1);
            let s0 = self.pool.mem.summ_freq(c) - self.pool.mem.num_stats(c) - cf;
            let add = if 2 * cf <= s0 {
                u32::from(5 * cf > s0)
            } else {
                (2 * cf + s0 - 1) / (2 * s0.max(1)) + 1
            };
            (1 + add) as u8
        };

        while num_ps > 0 {
            let [fl0, ..] = self.pool.free_list;
            let unit = if self.pool.hi_unit != self.pool.lo_unit {
                self.pool.hi_unit -= UNIT_SIZE;
                UnitRef(self.pool.hi_unit)
            } else if !fl0.is_null() {
                self.pool.remove_node(0)
            } else {
                self.pool.alloc_units_rare(0)?
            };
            let c1 = unit.as_ctx();
            self.pool.mem.set_num_stats(c1, 1);
            let st = c1.one_state();
            self.pool.mem.set_symbol(st, new_sym);
            self.pool.mem.set_freq(st, new_freq);
            self.pool.mem.set_successor(st, next_branch);
            self.pool.mem.set_suffix(c1, c);
            num_ps -= 1;
            if let Some(&parent_st) = ps.get(num_ps) {
                self.pool.mem.set_successor(parent_st, Successor(c1.0));
            }
            c = c1;
        }
        Some(c)
    }

    fn update_model(&mut self) {
        let mc = self.min_context;
        let found_freq = self.pool.mem.freq(self.found_state);
        let found_symbol = self.pool.mem.symbol(self.found_state);

        if found_freq < MAX_FREQ / 4 && !self.pool.mem.suffix(mc).is_null() {
            let c = self.pool.mem.suffix(mc);
            if self.pool.mem.num_stats(c) == 1 {
                let s = c.one_state();
                let f = self.pool.mem.freq(s);
                if f < 32 {
                    self.pool.mem.set_freq(s, f + 1);
                }
            } else {
                let mut s = self.pool.mem.stats(c);
                if self.pool.mem.symbol(s) != found_symbol {
                    s = self.find_state(c, found_symbol);
                    if self.pool.mem.freq(s) >= self.pool.mem.freq(s.prev()) {
                        self.pool.mem.swap_states(s, s.prev());
                        s = s.prev();
                    }
                }
                let f = self.pool.mem.freq(s);
                if f < MAX_FREQ - 9 {
                    self.pool.mem.set_freq(s, f + 2);
                    self.pool
                        .mem
                        .set_summ_freq(c, self.pool.mem.summ_freq(c) + 2);
                }
            }
        }

        if self.order_fall == 0 {
            let Some(next_mc) = self.create_successors() else {
                self.restart_model();
                return;
            };
            self.min_context = next_mc;
            self.max_context = next_mc;
            self.pool
                .mem
                .set_successor(self.found_state, Successor(next_mc.0));
            return;
        }

        self.pool.mem.set_text(self.pool.text, found_symbol);
        self.pool.text += 1;
        if self.pool.text >= self.pool.units_start {
            self.restart_model();
            return;
        }
        let mut max_succ = Successor(self.pool.text);
        let mut min_succ = self.pool.mem.successor(self.found_state);
        if min_succ.is_null() {
            self.pool.mem.set_successor(self.found_state, max_succ);
            min_succ = Successor(self.min_context.0);
        } else {
            if min_succ <= max_succ {
                let Some(ctx) = self.create_successors() else {
                    self.restart_model();
                    return;
                };
                min_succ = Successor(ctx.0);
            }
            self.order_fall -= 1;
            if self.order_fall == 0 {
                max_succ = min_succ;
                if self.max_context != self.min_context {
                    self.pool.text -= 1;
                }
            }
        }

        let c = self.max_context;
        self.min_context = min_succ.context();
        self.max_context = self.min_context;
        if c == mc {
            return;
        }
        let ns = self.pool.mem.num_stats(mc);
        let ff = u32::from(self.pool.mem.freq(self.found_state));
        let s0 = self.pool.mem.summ_freq(mc) - ns - (ff - 1);
        self.grow_intermediate_contexts((c, mc), (ns, ff, s0), found_symbol, max_succ);
    }

    fn grow_intermediate_contexts(
        &mut self,
        (mut c, mc): (CtxRef, CtxRef),
        (ns, found_freq, s0): (u32, u32, u32),
        found_symbol: u8,
        max_succ: Successor,
    ) {
        while c != mc {
            let ns1 = self.pool.mem.num_stats(c);
            let mut sum = if ns1 != 1 {
                if (ns1 & 1) == 0 {
                    let old_nu = ns1 >> 1;
                    let i = self.pool.units2idx(old_nu as usize - 1);
                    if i != self.pool.units2idx(old_nu as usize) {
                        let Some(ptr) = self.pool.alloc_units(i + 1) else {
                            self.restart_model();
                            return;
                        };
                        let old_ptr = self.pool.mem.stats(c).as_unit();
                        self.pool.mem.copy_units(old_ptr, ptr, old_nu);
                        self.pool.insert_node(old_ptr, i);
                        self.pool.mem.set_stats(c, ptr.as_states());
                    }
                }
                let base = self.pool.mem.summ_freq(c);
                base + u32::from(2 * ns1 < ns) + 2 * u32::from(4 * ns1 <= ns && base <= 8 * ns1)
            } else {
                let Some(unit) = self.pool.alloc_units(0) else {
                    self.restart_model();
                    return;
                };
                let s = unit.as_states();
                let one = c.one_state();
                let mut freq = u32::from(self.pool.mem.freq(one));
                self.pool.mem.set_symbol(s, self.pool.mem.symbol(one));
                self.pool.mem.set_successor(s, self.pool.mem.successor(one));
                self.pool.mem.set_stats(c, s);
                freq = if freq < u32::from(MAX_FREQ / 4 - 1) {
                    freq << 1
                } else {
                    u32::from(MAX_FREQ - 4)
                };
                self.pool.mem.set_freq(s, freq as u8);
                freq + self.init_esc + u32::from(ns > 3)
            };

            let s = self.pool.mem.stats(c).add(ns1);
            let mut cf = 2 * (sum + 6) * found_freq;
            let sf = s0 + sum;
            self.pool.mem.set_symbol(s, found_symbol);
            self.pool.mem.set_num_stats(c, ns1 + 1);
            self.pool.mem.set_successor(s, max_succ);
            if cf < 6 * sf {
                cf = 1 + u32::from(cf > sf) + u32::from(cf >= 4 * sf);
                sum += 3;
            } else {
                cf = 4
                    + u32::from(cf >= 9 * sf)
                    + u32::from(cf >= 12 * sf)
                    + u32::from(cf >= 15 * sf);
                sum += cf;
            }
            self.pool.mem.set_summ_freq(c, sum);
            self.pool.mem.set_freq(s, cf as u8);
            c = self.pool.mem.suffix(c);
        }
    }

    fn rescale(&mut self) {
        let mc = self.min_context;
        let stats = self.pool.mem.stats(mc);
        let mut s = self.found_state;
        if s != stats {
            let tmp = self.pool.mem.state(s);
            while s != stats {
                let prev = s.prev();
                self.pool.mem.set_state(s, self.pool.mem.state(prev));
                s = prev;
            }
            self.pool.mem.set_state(s, tmp);
        }

        let mut sum_freq = u32::from(self.pool.mem.freq(s));
        let mut esc_freq = self.pool.mem.summ_freq(mc) - sum_freq;
        let adder = u32::from(self.order_fall != 0);
        sum_freq = (sum_freq + 4 + adder) >> 1;
        let count = self.pool.mem.num_stats(mc) - 1;
        self.pool.mem.set_freq(s, sum_freq as u8);

        for _ in 0..count {
            s = s.next();
            let mut freq = u32::from(self.pool.mem.freq(s));
            esc_freq -= freq;
            freq = (freq + adder) >> 1;
            sum_freq += freq;
            self.pool.mem.set_freq(s, freq as u8);
            if freq > u32::from(self.pool.mem.freq(s.prev())) {
                let tmp = self.pool.mem.state(s);
                let mut s1 = s;
                loop {
                    let prev = s1.prev();
                    self.pool.mem.set_state(s1, self.pool.mem.state(prev));
                    s1 = prev;
                    if !(s1 != stats && freq > u32::from(self.pool.mem.freq(s1.prev()))) {
                        break;
                    }
                }
                self.pool.mem.set_state(s1, tmp);
            }
        }

        if self.pool.mem.freq(s) == 0 {
            let mut removed = 0u32;
            while self.pool.mem.freq(s) == 0 {
                removed += 1;
                s = s.prev();
            }
            esc_freq += removed;
            let num_stats = self.pool.mem.num_stats(mc);
            let num_new = num_stats - removed;
            self.pool.mem.set_num_stats(mc, num_new);
            let n0 = (num_stats + 1) >> 1;
            if num_new == 1 {
                let mut freq = u32::from(self.pool.mem.freq(stats));
                loop {
                    esc_freq >>= 1;
                    freq = (freq + 1) >> 1;
                    if esc_freq <= 1 {
                        break;
                    }
                }
                let one = mc.one_state();
                self.pool.mem.set_state(one, self.pool.mem.state(stats));
                self.pool.mem.set_freq(one, freq as u8);
                self.found_state = one;
                self.pool
                    .insert_node(stats.as_unit(), self.pool.units2idx(n0 as usize - 1));
                return;
            }
            let n1 = (num_new + 1) >> 1;
            if n0 != n1 {
                let i0 = self.pool.units2idx(n0 as usize - 1);
                let i1 = self.pool.units2idx(n1 as usize - 1);
                if i0 != i1 {
                    if !self
                        .pool
                        .free_list
                        .get(i1)
                        .copied()
                        .unwrap_or(UnitRef::NULL)
                        .is_null()
                    {
                        let ptr = self.pool.remove_node(i1);
                        self.pool.mem.set_stats(mc, ptr.as_states());
                        self.pool.mem.copy_units(stats.as_unit(), ptr, n1);
                        self.pool.insert_node(stats.as_unit(), i0);
                    } else {
                        self.pool.split_block(stats.as_unit(), i0, i1);
                    }
                }
            }
        }

        self.pool
            .mem
            .set_summ_freq(mc, sum_freq + esc_freq - (esc_freq >> 1));
        self.found_state = self.pool.mem.stats(mc);
    }

    fn make_esc_freq(&mut self, num_masked: u32) -> (SeeRef, u32) {
        let num_stats = self.pool.mem.num_stats(self.min_context);
        if num_stats == 256 {
            return (SeeRef::Dummy, 1);
        }
        let non_masked = num_stats - num_masked;
        let base_idx = usize::from(
            self.ns2index
                .get(non_masked as usize - 1)
                .copied()
                .unwrap_or(0),
        );
        let mc = self.min_context;
        let sfx_stats = self.pool.mem.num_stats(self.pool.mem.suffix(mc));
        let summ = self.pool.mem.summ_freq(mc);
        let diff = i64::from(sfx_stats) - i64::from(num_stats);
        let hash = usize::from(i64::from(non_masked) < diff)
            + 2 * usize::from(summ < 11 * num_stats)
            + 4 * usize::from(num_masked > non_masked)
            + self.hi_bits_flag as usize;
        let see_ref = SeeRef::Cell(base_idx, hash);
        let see = self.see_mut(&see_ref);
        let cur = u32::from(see.summ);
        let r = cur >> u32::from(see.shift);
        see.summ = (cur - r) as u16;
        (see_ref, r + u32::from(r == 0))
    }

    fn see_mut(&mut self, r: &SeeRef) -> &mut See {
        match *r {
            SeeRef::Dummy => &mut self.dummy_see,
            SeeRef::Cell(i, k) => self
                .see
                .get_mut(i)
                .and_then(|row| row.get_mut(k))
                .unwrap_or(&mut self.dummy_see),
        }
    }

    fn next_context(&mut self) {
        let succ = self.pool.mem.successor(self.found_state);
        if self.order_fall == 0 && succ.is_real_context(self.pool.units_start) {
            self.min_context = succ.context();
            self.max_context = succ.context();
        } else {
            self.update_model();
        }
    }

    fn update1(&mut self) {
        let mut s = self.found_state;
        let freq = u32::from(self.pool.mem.freq(s)) + 4;
        let mc = self.min_context;
        self.pool
            .mem
            .set_summ_freq(mc, self.pool.mem.summ_freq(mc) + 4);
        self.pool.mem.set_freq(s, freq as u8);
        if freq > u32::from(self.pool.mem.freq(s.prev())) {
            self.pool.mem.swap_states(s, s.prev());
            s = s.prev();
            self.found_state = s;
            if freq > u32::from(MAX_FREQ) {
                self.rescale();
            }
        }
        self.next_context();
    }

    fn update1_0(&mut self) {
        let s = self.found_state;
        let mc = self.min_context;
        let freq = u32::from(self.pool.mem.freq(s));
        let summ = self.pool.mem.summ_freq(mc);
        self.prev_success = u32::from(2 * freq > summ);
        self.run_length += self.prev_success as i32;
        self.pool.mem.set_summ_freq(mc, summ + 4);
        let next_f = freq + 4;
        self.pool.mem.set_freq(s, next_f as u8);
        if next_f > u32::from(MAX_FREQ) {
            self.rescale();
        }
        self.next_context();
    }

    fn update2(&mut self) {
        let s = self.found_state;
        let mc = self.min_context;
        let freq = u32::from(self.pool.mem.freq(s)) + 4;
        self.run_length = self.init_rl;
        self.pool
            .mem
            .set_summ_freq(mc, self.pool.mem.summ_freq(mc) + 4);
        self.pool.mem.set_freq(s, freq as u8);
        if freq > u32::from(MAX_FREQ) {
            self.rescale();
        }
        self.update_model();
    }

    fn update_bin(&mut self, s: StateRef) {
        let freq = self.pool.mem.freq(s);
        self.found_state = s;
        self.prev_success = 1;
        self.run_length += 1;
        self.pool.mem.set_freq(s, freq + u8::from(freq < 128));
        self.next_context();
    }

    fn mask_symbols(&self, char_mask: &mut [u8; 256], stats: StateRef, num_stats: u32) {
        let (chunks, _) = self
            .pool
            .mem
            .states_slice(stats, num_stats)
            .as_chunks::<{ STATE_SIZE as usize }>();
        for &[sym, ..] in chunks {
            if let Some(slot) = char_mask.get_mut(usize::from(sym)) {
                *slot = 0;
            }
        }
    }

    fn bin_summ_indices(&mut self, s: StateRef) -> (usize, usize) {
        let hb3 = hi_bits_flag3(u32::from(self.pool.mem.symbol(self.found_state)));
        let hb4 = hi_bits_flag4(u32::from(self.pool.mem.symbol(s)));
        self.hi_bits_flag = hb3;
        let freq_idx = usize::from(self.pool.mem.freq(s)).saturating_sub(1);
        let sfx_ns = self
            .pool
            .mem
            .num_stats(self.pool.mem.suffix(self.min_context)) as usize;
        let ns_bs = u32::from(
            self.ns2bs_index
                .get(sfx_ns.saturating_sub(1))
                .copied()
                .unwrap_or(0),
        );
        let ctx_idx =
            (self.prev_success + ((self.run_length as u32 >> 26) & 0x20) + ns_bs + hb4 + hb3)
                as usize;
        (freq_idx, ctx_idx)
    }

    fn bin_prob(&self, f_idx: usize, c_idx: usize) -> u16 {
        self.bin_summ
            .get(f_idx)
            .and_then(|r| r.get(c_idx))
            .copied()
            .unwrap_or(0)
    }

    fn set_bin_prob(&mut self, f_idx: usize, c_idx: usize, val: u16) {
        if let Some(slot) = self.bin_summ.get_mut(f_idx).and_then(|r| r.get_mut(c_idx)) {
            *slot = val;
        }
    }
}
