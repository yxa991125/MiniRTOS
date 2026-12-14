//! Error-only receipts for an already sampled F411 USART status word.
#![forbid(unsafe_code)]

use core::sync::atomic::{AtomicU32, Ordering};

pub const ERROR_MASK: u32 = 0x0f;
pub const RXNE: u32 = 1 << 5;

/// Eight fixed words in kernel RAM, written only by the owning USART ISR.
/// Live debugger reads are not an atomic snapshot and do not identify wire bytes.
#[repr(C)]
pub struct RxErrorCounters {
    samples: AtomicU32,
    parity: AtomicU32,
    framing: AtomicU32,
    noise: AtomicU32,
    overrun: AtomicU32,
    without_rxne: AtomicU32,
    first_status: AtomicU32,
    last_status: AtomicU32,
}

const _: () = assert!(core::mem::size_of::<RxErrorCounters>() == 32);
const _: () = assert!(core::mem::align_of::<RxErrorCounters>() == 4);

fn increment(counter: &AtomicU32) {
    let _ = counter.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
        Some(value.saturating_add(1))
    });
}

impl RxErrorCounters {
    pub const fn new() -> Self {
        Self {
            samples: AtomicU32::new(0),
            parity: AtomicU32::new(0),
            framing: AtomicU32::new(0),
            noise: AtomicU32::new(0),
            overrun: AtomicU32::new(0),
            without_rxne: AtomicU32::new(0),
            first_status: AtomicU32::new(0),
            last_status: AtomicU32::new(0),
        }
    }

    /// Called after the existing DR read; never reads SR/DR or resets receipts.
    pub fn observe(&self, status: u32) {
        if status & ERROR_MASK == 0 {
            return;
        }
        increment(&self.samples);
        for (bit, counter) in [(0, &self.parity), (1, &self.framing),
                               (2, &self.noise), (3, &self.overrun)] {
            if status & (1 << bit) != 0 {
                increment(counter);
            }
        }
        if status & RXNE == 0 {
            increment(&self.without_rxne);
        }
        // Error status is never zero, so zero is an unambiguous initial sentinel.
        let _ = self.first_status.compare_exchange(0, status, Ordering::Relaxed, Ordering::Relaxed);
        self.last_status.store(status, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(state: &RxErrorCounters) -> [u32; 8] {
        [&state.samples, &state.parity, &state.framing, &state.noise,
         &state.overrun, &state.without_rxne, &state.first_status, &state.last_status]
            .map(|value| value.load(Ordering::Relaxed))
    }

    #[test]
    fn clean_samples_do_not_change_any_receipt() {
        let state = RxErrorCounters::new();
        for status in [0, RXNE, 0xffff_fff0] {
            state.observe(status);
        }
        assert_eq!(words(&state), [0; 8]);
    }

    #[test]
    fn every_error_combination_is_classified_independently_with_and_without_rxne() {
        for errors in 1..=ERROR_MASK {
            for rxne in [0, RXNE] {
                let status = 0x80 | errors | rxne;
                let state = RxErrorCounters::new();
                state.observe(status);
                assert_eq!(words(&state), [1, errors & 1, (errors >> 1) & 1,
                    (errors >> 2) & 1, (errors >> 3) & 1, u32::from(rxne == 0), status, status]);
            }
        }
    }

    #[test]
    fn first_error_is_sticky_and_last_status_is_the_full_original_word() {
        let state = RxErrorCounters::new();
        state.observe(0x108);
        state.observe(RXNE);
        state.observe(0xa7);
        assert_eq!(words(&state), [2, 1, 1, 1, 1, 1, 0x108, 0xa7]);
    }

    #[test]
    fn each_counter_saturates_without_resetting_first_status() {
        let state = RxErrorCounters::new();
        for counter in [&state.samples, &state.parity, &state.framing, &state.noise,
                        &state.overrun, &state.without_rxne] {
            counter.store(u32::MAX - 1, Ordering::Relaxed);
        }
        state.observe(0x8f);
        state.observe(0x10f);
        assert_eq!(words(&state), [u32::MAX, u32::MAX, u32::MAX, u32::MAX,
            u32::MAX, u32::MAX, 0x8f, 0x10f]);
    }

    #[test]
    fn ports_have_independent_receipts_and_exact_fixed_word_layout() {
        let app = RxErrorCounters::new();
        let other = RxErrorCounters::new();
        app.observe(0x28);
        assert_eq!(words(&other), [0; 8]);
        other.observe(1);
        assert_eq!(words(&app), [1, 0, 0, 0, 1, 0, 0x28, 0x28]);
        assert_eq!(core::mem::offset_of!(RxErrorCounters, samples), 0);
        assert_eq!(core::mem::offset_of!(RxErrorCounters, parity), 4);
        assert_eq!(core::mem::offset_of!(RxErrorCounters, framing), 8);
        assert_eq!(core::mem::offset_of!(RxErrorCounters, noise), 12);
        assert_eq!(core::mem::offset_of!(RxErrorCounters, overrun), 16);
        assert_eq!(core::mem::offset_of!(RxErrorCounters, without_rxne), 20);
        assert_eq!(core::mem::offset_of!(RxErrorCounters, first_status), 24);
        assert_eq!(core::mem::offset_of!(RxErrorCounters, last_status), 28);
    }
}
