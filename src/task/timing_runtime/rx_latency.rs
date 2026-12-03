//! Three fixed stage receipts for the explicitly identified reference diagnostic.
use cortex_m::peripheral::{DCB, DWT};
use super::rx_latency_state::Probe;

#[used]
#[unsafe(no_mangle)]
pub static CORTEXOS_RX_LATENCY: Probe = Probe::new();

pub fn initialize(dcb: &mut DCB, dwt: &mut DWT, cpu_hz: u32) {
    assert!(DWT::has_cycle_counter());
    dcb.enable_trace();
    dwt.disable_cycle_counter();
    dwt.set_cycle_count(0);
    dwt.enable_cycle_counter();
    cortex_m::asm::dsb();
    cortex_m::asm::isb();
    let before = DWT::cycle_count();
    cortex_m::asm::delay(256);
    assert!(DWT::cycle_counter_enabled() && DWT::cycle_count().wrapping_sub(before) != 0);
    assert!(CORTEXOS_RX_LATENCY.begin(cpu_hz));
}

#[inline(never)]
pub fn start() -> u32 { if CORTEXOS_RX_LATENCY.active() { DWT::cycle_count() } else { 0 } }

#[inline(never)]
pub fn finish(stage: usize, operation: u32, before: u32) {
    if before != 0 { CORTEXOS_RX_LATENCY.record(stage, operation, before, DWT::cycle_count()); }
}

pub fn freeze() { CORTEXOS_RX_LATENCY.freeze(); }

pub struct SvcGuard { before: u32, pub operation: u32 }
impl SvcGuard {
    #[inline(never)]
    pub fn new() -> Self { Self { before: start(), operation: 0 } }
}
impl Drop for SvcGuard {
    #[inline(never)]
    fn drop(&mut self) { finish(0, self.operation, self.before); }
}
