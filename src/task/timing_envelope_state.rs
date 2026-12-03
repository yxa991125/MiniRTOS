//! Four outstanding task envelopes and one maximum, in four tracking bytes.
#![forbid(unsafe_code)]

pub const MAX_CYCLES: u32 = 0x00ff_ffff;
pub const INVALID: u32 = 1 << 31;
const PENDING: u32 = 0x0f00_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Failure {
    MarkerOrSlot = 1,
    DuplicateStart = 2,
    MissingStart = 3,
    ZeroCycles = 4,
    CycleCapacity = 5,
    TickCapacity = 6,
    CounterRatio = 7,
}

#[repr(transparent)]
pub struct Envelope {
    word: u32,
}

impl Envelope {
    pub const fn new() -> Self { Self { word: 0 } }
    pub fn raw(&self) -> u32 { self.word }
    pub fn pending(&self) -> u32 { (self.word & PENDING).count_ones() }
    pub fn failed(&self) -> bool { self.word & INVALID != 0 }
    pub fn fail(&mut self) { self.reject(Failure::MarkerOrSlot); }
    #[inline(always)]
    fn reject(&mut self, reason: Failure) {
        if !self.failed() { self.word |= INVALID | ((reason as u32) << 28); }
    }
    fn bit(slot: usize) -> Option<u32> { (slot < 4).then(|| 1 << (24 + slot)) }
    pub fn start(&mut self, slot: usize) -> bool {
        let Some(bit) = Self::bit(slot) else { self.fail(); return false };
        if self.failed() || self.word & bit != 0 { self.reject(Failure::DuplicateStart); return false }
        self.word |= bit;
        true
    }
    /// A blocking call stops owning an envelope before returning to PendSV.
    pub fn blocked(&mut self, slot: usize) {
        if let Some(bit) = Self::bit(slot) { self.word &= !bit; }
        else { self.fail(); }
    }
    pub fn finish(&mut self, slot: usize, cycles: u32, ticks: u32) -> bool {
        let Some(bit) = Self::bit(slot) else { self.fail(); return false };
        if self.word & bit == 0 { self.reject(Failure::MissingStart); return false }
        self.word &= !bit;
        // TIM2 runs at DWT/84. Its start precedes the DWT start and its end
        // follows the DWT end, so it supplies an independent rollover bound.
        let reason = if cycles == 0 { Some(Failure::ZeroCycles) }
            else if cycles > MAX_CYCLES { Some(Failure::CycleCapacity) }
            else if ticks > 1_000_000 { Some(Failure::TickCapacity) }
            else if u64::from(cycles) > (u64::from(ticks) + 1) * 84 { Some(Failure::CounterRatio) }
            else { None };
        if let Some(reason) = reason { self.reject(reason); return false }
        self.word = (self.word & !MAX_CYCLES) | (self.word & MAX_CYCLES).max(cycles);
        !self.failed()
    }
}
const _: () = assert!(core::mem::size_of::<Envelope>() == 4);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct MaximumWitness {
    pub cycles: u32,
    pub ticks: u32,
    pub slot: u32,
    pub switches: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PackedWitness {
    pub cycles_slot: u32,
    pub ticks: u32,
    pub switches: u32,
}
impl PackedWitness {
    pub fn cycles(&self) -> u32 { self.cycles_slot & MAX_CYCLES }
    pub fn slot(&self) -> u32 { self.cycles_slot >> 24 }
    pub fn unpack(&self) -> MaximumWitness {
        MaximumWitness { cycles: self.cycles(), ticks: self.ticks,
            slot: self.slot(), switches: self.switches }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZeroSwitchWitness {
    pub cycles_slot: u32,
    pub ticks: u32,
    pub samples: u32,
}
impl ZeroSwitchWitness {
    pub fn cycles(&self) -> u32 { self.cycles_slot & MAX_CYCLES }
    pub fn slot(&self) -> u32 { self.cycles_slot >> 24 }
    pub fn unpack(&self) -> MaximumWitness {
        MaximumWitness { cycles: self.cycles(), ticks: self.ticks, slot: self.slot(), switches: 0 }
    }
}

#[repr(C)]
pub struct Witness {
    // Envelope::finish caps cycles at MAX_CYCLES = 0x00ff_ffff. A Cortex-M4
    // PendSV switch exceeds 256 cycles, so 65,536 switches cannot fit in an
    // accepted sample (at most about 30 fit in 100 us): u16 wrapping is sound.
    starts: [u16; 4],
    overall: PackedWitness,
    zero_switch: ZeroSwitchWitness,
}

impl Witness {
    pub const fn new() -> Self {
        Self { starts: [0; 4], overall: PackedWitness { cycles_slot: 0, ticks: 0, switches: 0 },
            zero_switch: ZeroSwitchWitness { cycles_slot: 0, ticks: 0, samples: 0 } }
    }
    pub fn start(&mut self, slot: usize, switches: u32) -> bool {
        let Some(start) = self.starts.get_mut(slot) else { return false };
        *start = switches as u16;
        true
    }
    /// Called for every sample accepted by the original envelope.
    pub fn record(&mut self, slot: usize, cycles: u32, ticks: u32, switches: u32) -> bool {
        let Some(start) = self.starts.get(slot) else { return false };
        if cycles == 0 || cycles > MAX_CYCLES { return false }
        let delta = u32::from((switches as u16).wrapping_sub(*start));
        let next_samples = if delta == 0 {
            let Some(next_samples) = self.zero_switch.samples.checked_add(1) else { return false };
            next_samples
        } else { self.zero_switch.samples };
        let cycles_slot = cycles | ((slot as u32) << 24);
        if cycles > self.overall.cycles() {
            self.overall = PackedWitness { cycles_slot, ticks, switches: delta };
        }
        if delta == 0 {
            self.zero_switch.samples = next_samples;
            if cycles > self.zero_switch.cycles() {
                self.zero_switch.cycles_slot = cycles_slot;
                self.zero_switch.ticks = ticks;
            }
        }
        true
    }
    pub fn maximum(&self) -> MaximumWitness { self.overall.unpack() }
    pub fn zero_switch(&self) -> ZeroSwitchWitness { self.zero_switch }
}
const _: () = assert!(core::mem::size_of::<PackedWitness>() == 12
    && core::mem::size_of::<ZeroSwitchWitness>() == 12
    && core::mem::size_of::<Witness>() == 32
    && core::mem::offset_of!(Witness, starts) == 0
    && core::mem::offset_of!(Witness, overall) == 8
    && core::mem::offset_of!(Witness, zero_switch) == 20);

/// A validated START arms its registered stack page. The SVC tail fills that
/// word, and only the same task's END consumes it. No task supplies the count.
#[repr(C)]
pub struct Deferred {
    pending: [u32; 8],
    maximum: u32,
}

impl Deferred {
    pub const ARMED: u32 = u32::MAX;
    pub const POISON: u32 = u32::MAX - 1;
    pub const fn new() -> Self { Self { pending: [0; 8], maximum: 0 } }
    pub fn page(stack: usize) -> usize { (stack >> 12) & 7 }
    pub fn pending(&self) -> u32 { self.pending.iter().filter(|n| **n != 0).count() as u32 }
    pub fn maximum(&self) -> u32 { self.maximum }
    pub fn words(&self) -> [u32; 9] {
        core::array::from_fn(|i| if i < 8 { self.pending[i] } else { self.maximum })
    }
    pub fn start(&mut self, page: usize) -> bool {
        let Some(word) = self.pending.get_mut(page) else { return false };
        if *word != 0 { return false }
        *word = Self::ARMED;
        true
    }
    pub fn blocked(&mut self, page: usize) {
        if let Some(word) = self.pending.get_mut(page) { *word = 0; }
    }
    pub fn finish(&mut self, page: usize, envelope_cycles: u32) -> bool {
        let Some(word) = self.pending.get_mut(page) else { return false };
        let cycles = core::mem::replace(word, 0);
        if cycles == 0 || cycles > MAX_CYCLES || cycles > envelope_cycles { return false }
        self.maximum = self.maximum.max(cycles);
        true
    }
    #[cfg(test)]
    fn publish(&mut self, page: usize, cycles: u32) {
        let word = &mut self.pending[page];
        if *word != 0 { *word = if *word == Self::ARMED { cycles } else { Self::POISON }; }
    }
}
pub const DEFERRED_MAXIMUM_OFFSET: usize = core::mem::offset_of!(Deferred, maximum);
const _: () = assert!(core::mem::size_of::<Deferred>() == 36 && DEFERRED_MAXIMUM_OFFSET == 32);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deferred_interleaving_never_uses_another_tasks_count() {
        let mut d = Deferred::new();
        for p in [1, 3, 4, 5] { assert!(d.start(p)); d.publish(p, 8000 + p as u32); }
        for p in [5, 1, 4, 3] { assert!(d.finish(p, 9000)); }
        assert_eq!(d.maximum(), 8005);
        assert_eq!(d.pending(), 0);
    }
    #[test]
    fn deferred_missing_duplicate_blocked_and_bad_counts_are_refused() {
        for cycles in [0, MAX_CYCLES + 1, Deferred::ARMED, Deferred::POISON] {
            let mut d = Deferred::new();
            assert!(d.start(1)); d.publish(1, cycles);
            assert!(!d.finish(1, MAX_CYCLES));
            assert_eq!((d.maximum(), d.pending()), (0, 0));
        }
        let mut d = Deferred::new();
        assert!(!d.start(8) && !d.finish(8, 9000));
        d.publish(1, 8000); assert!(!d.finish(1, 9000));
        assert!(d.start(1)); assert!(!d.start(1));
        assert!(!d.finish(1, 9000)); // No trusted tail yet.
        assert!(d.start(1)); d.publish(1, 8000); d.publish(1, 8100);
        assert!(!d.finish(1, 9000));
        assert!(d.start(1)); d.publish(1, 8000); assert!(!d.finish(1, 7999));
        assert!(d.start(1)); d.blocked(1); d.publish(1, 8000);
        assert_eq!(d.pending(), 0); assert!(!d.finish(1, 9000));
        assert_eq!(d.maximum(), 0);
    }
    #[test]
    fn deferred_exact_bounds_and_replay_preserve_the_maximum() {
        let mut d = Deferred::new();
        assert!(d.start(5)); d.publish(5, MAX_CYCLES);
        assert!(d.finish(5, MAX_CYCLES));
        assert!(!d.finish(5, MAX_CYCLES));
        assert!(d.start(3)); d.publish(3, 1); assert!(d.finish(3, 1));
        assert_eq!(d.maximum(), MAX_CYCLES);
        for (start, bytes, page) in [(0x20019000,4096,1), (0x2001b000,4096,3),
            (0x2001c800,2048,4), (0x2001d800,2048,5)] {
            for sp in (start + 32..=start + bytes - 32).step_by(4) {
                assert_eq!(Deferred::page(sp), page);
            }
        }
    }
    #[test]
    fn witness_joins_the_same_maximum_with_its_own_task_switch_interval() {
        let mut w = Witness::new();
        assert!(w.start(0, 10) && w.start(1, 50));
        assert!(w.record(1, 9000, 108, 52));
        assert!(w.record(0, 8400, 100, 10));
        assert_eq!(w.maximum(), MaximumWitness { cycles: 9000, ticks: 108, slot: 1, switches: 2 });
        assert_eq!(w.zero_switch().unpack(), MaximumWitness { cycles: 8400, ticks: 100, slot: 0, switches: 0 });
        assert_eq!(w.zero_switch().samples, 1);
    }
    #[test]
    fn witness_ties_preserve_the_first_sample_and_switch_count_wraps() {
        for start in [u32::from(u16::MAX - 1), u32::MAX - 1] {
            let mut w = Witness::new();
            assert!(w.start(3, start));
            assert!(w.record(3, 8400, 100, 1));
            assert_eq!(w.maximum().switches, 3);
            assert_eq!(w.zero_switch().samples, 0);
        }
        let mut w = Witness::new();
        assert!(w.start(3, u32::MAX - 1));
        assert!(w.record(3, 8400, 100, 1));
        assert!(w.start(0, 5));
        assert!(w.record(0, 8400, 101, 50));
        assert_eq!(w.maximum(), MaximumWitness { cycles: 8400, ticks: 100, slot: 3, switches: 3 });
        assert!(w.record(0, 8400, 101, 5));
        assert!(w.record(1, 8400, 102, 0));
        assert_eq!(w.zero_switch(), ZeroSwitchWitness { cycles_slot: 8400, ticks: 101, samples: 2 });
    }
    #[test]
    fn witness_bad_slots_and_zero_values_do_not_create_samples() {
        let mut w = Witness::new();
        for slot in [4, usize::MAX] {
            assert!(!w.start(slot, 1));
            assert!(!w.record(slot, 1, 1, 2));
        }
        assert!(!w.record(0, 0, 1, 0));
        assert!(!w.record(0, MAX_CYCLES + 1, 200_000, 0));
        assert_eq!(w.maximum(), MaximumWitness { cycles: 0, ticks: 0, slot: 0, switches: 0 });
    }
    #[test]
    fn witness_layout_and_saturation_are_transactional() {
        assert_eq!(core::mem::size_of::<Witness>(), 32);
        assert_eq!((core::mem::offset_of!(Witness, starts), core::mem::offset_of!(Witness, overall),
            core::mem::offset_of!(Witness, zero_switch)), (0, 8, 20));
        let mut w = Witness::new();
        assert!(w.record(3, 1, 0, 0));
        w.zero_switch.samples = u32::MAX;
        let old = (w.maximum(), w.zero_switch());
        assert!(!w.record(0, MAX_CYCLES, 200_000, 0));
        assert_eq!((w.maximum(), w.zero_switch()), old);
        assert!(w.record(3, MAX_CYCLES, 200_000, 1));
        assert_eq!(w.overall.cycles_slot & 0xfc00_0000, 0);
        assert_eq!(w.maximum().cycles, MAX_CYCLES);
        assert_eq!(w.zero_switch(), old.1);
    }
    #[test]
    fn interleaved_owners_keep_independent_pending_bits() {
        let mut e = Envelope::new();
        for i in 0..4 { assert!(e.start(i)); }
        assert_eq!(e.pending(), 4);
        assert!(e.finish(2, 8400, 100));
        e.blocked(1);
        assert!(e.finish(0, 8200, 98));
        assert!(e.finish(3, 9000, 108));
        assert_eq!(e.raw(), 9000);
    }
    #[test]
    fn duplicate_missing_and_invalid_owners_are_not_samples() {
        for bad in 0..3 {
            let mut e = Envelope::new();
            match bad {
                0 => { assert!(e.start(0)); assert!(!e.start(0)); }
                1 => { assert!(!e.finish(0, 1, 1)); }
                _ => { assert!(!e.start(4)); }
            }
            assert!(e.failed());
        }
    }
    #[test]
    fn independent_wall_bound_rejects_ambiguous_or_stopped_cycles() {
        for (cycles, ticks) in [(0, 1), (85, 0), (MAX_CYCLES + 1, 200_000), (1, 1_000_001)] {
            let mut e = Envelope::new(); assert!(e.start(0));
            assert!(!e.finish(0, cycles, ticks));
            assert!(e.failed()); assert_eq!(e.pending(), 0);
        }
        let mut e = Envelope::new(); assert!(e.start(3));
        assert!(e.finish(3, MAX_CYCLES, 200_000));
    }

    #[test]
    fn first_failure_uses_only_reserved_bits_and_preserves_the_maximum() {
        for (cycles, ticks, reason) in [
            (0, 1, Failure::ZeroCycles),
            (MAX_CYCLES + 1, 200_000, Failure::CycleCapacity),
            (1, 1_000_001, Failure::TickCapacity),
            (85, 0, Failure::CounterRatio),
        ] {
            let mut e = Envelope::new();
            assert!(e.start(0) && e.finish(0, 8400, 100));
            assert!(e.start(1));
            assert!(!e.finish(1, cycles, ticks));
            let expected = INVALID | ((reason as u32) << 28) | 8400;
            assert_eq!(e.raw(), expected);
            e.fail(); assert!(!e.start(1)); assert!(!e.finish(1, 0, 0));
            e.blocked(4);
            assert_eq!(e.raw(), expected);
            assert_eq!(e.pending(), 0);
        }
    }

    #[test]
    fn marker_pairing_and_slot_failure_codes_are_distinct_and_sticky() {
        let mut external = Envelope::new(); external.fail();
        assert_eq!(external.raw(), INVALID | (1 << 28));
        let mut duplicate = Envelope::new(); assert!(duplicate.start(2));
        assert!(!duplicate.start(2));
        assert_eq!(duplicate.raw(), INVALID | (2 << 28) | (1 << 26));
        duplicate.blocked(2); assert_eq!(duplicate.raw(), INVALID | (2 << 28));
        let mut missing = Envelope::new(); assert!(!missing.finish(0, 1, 1));
        assert_eq!(missing.raw(), INVALID | (3 << 28));
        for bad in [4, usize::MAX] {
            let mut slot = Envelope::new(); assert!(!slot.start(bad));
            assert_eq!(slot.raw(), INVALID | (1 << 28));
        }
    }
}
