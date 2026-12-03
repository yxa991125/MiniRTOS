//! Fixed cycle receipts, not a calibrated clock or a latency acceptance gate.
#![forbid(unsafe_code)]
use core::sync::atomic::{AtomicU32, Ordering};

pub const WORDS: usize = 44;
pub const MAGIC: u32 = 0x5258_4c31;
#[repr(C)]
pub struct Probe(pub [AtomicU32; WORDS]);

impl Probe {
    pub const fn new() -> Self {
        Self([const { AtomicU32::new(0) }; WORDS])
    }
    pub fn begin(&self, cpu_hz: u32) -> bool {
        if cpu_hz == 0 || self.0[2].compare_exchange(0, 3, Ordering::Relaxed, Ordering::Relaxed).is_err() {
            return false;
        }
        self.0[0].store(MAGIC, Ordering::Relaxed);
        self.0[1].store(1, Ordering::Relaxed);
        self.0[4].store(cpu_hz, Ordering::Relaxed);
        self.0[2].store(1, Ordering::Release);
        true
    }
    pub fn active(&self) -> bool { self.0[2].load(Ordering::Acquire) == 1 }
    pub fn record(&self, stage: usize, operation: u32, before: u32, after: u32) {
        if !self.active() { return; }
        let elapsed = after.wrapping_sub(before);
        if stage >= 3 || operation >= 30 || elapsed == 0 || elapsed >= 0x8000_0000 {
            self.0[3].fetch_or(1, Ordering::Relaxed);
            return;
        }
        let count = &self.0[5 + stage];
        count.store(count.load(Ordering::Relaxed).saturating_add(1), Ordering::Relaxed);
        self.0[8 + stage].fetch_max(elapsed, Ordering::Relaxed);
        self.0[11 + stage].store(elapsed, Ordering::Relaxed);
        if stage == 0 { self.0[14 + operation as usize].fetch_max(elapsed, Ordering::Relaxed); }
        // A higher-priority capture IRQ can freeze an in-flight SVC receipt.
        // Such a publication is diagnostic-only and must never look valid.
        if !self.active() { self.0[3].fetch_or(2, Ordering::Release); }
    }
    pub fn freeze(&self) { let _ = self.0[2].compare_exchange(1, 2, Ordering::Release, Ordering::Relaxed); }
}
