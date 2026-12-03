//! IRQ-only reference writer. The BSP owns TIM5 and its stop/readback sequence.
use core::{cell::UnsafeCell, sync::atomic::{AtomicU32, Ordering}};
use super::{engine, lse_state::{self as state, Capture}};

#[repr(C)]
struct Reference {
    publication: AtomicU32,
    capture: UnsafeCell<Capture>,
}
// Only TIM5/priority zero borrows capture. Its final post-freeze capture closes
// the record before SysTick releases the hardware and publishes FROZEN.
unsafe impl Sync for Reference {}
#[used]
#[unsafe(no_mangle)]
static CORTEXOS_LSE_REFERENCE: Reference = Reference {
    publication: AtomicU32::new(state::UNSTARTED), capture: UnsafeCell::new(Capture::new()),
};
const _: () = assert!(core::mem::size_of::<Reference>() == 60);

fn exception() -> u32 {
    let value: u32;
    unsafe { core::arch::asm!("mrs {0}, ipsr", out(reg) value, options(nostack, nomem, preserves_flags)); }
    value
}

pub fn admit_irq() -> bool {
    let publication = CORTEXOS_LSE_REFERENCE.publication.load(Ordering::Acquire);
    state::irq_admitted(publication, engine::envelope_phase(), exception())
}

pub fn arm_admitted() -> bool {
    state::arm_admitted(CORTEXOS_LSE_REFERENCE.publication.load(Ordering::Acquire),
        engine::envelope_phase(), exception())
}

pub fn is_active() -> bool { CORTEXOS_LSE_REFERENCE.publication.load(Ordering::Acquire) == state::ACTIVE }
pub fn is_frozen() -> bool { CORTEXOS_LSE_REFERENCE.publication.load(Ordering::Acquire) == state::FROZEN }
pub fn is_failed() -> bool { CORTEXOS_LSE_REFERENCE.publication.load(Ordering::Acquire) & state::FAILED != 0 }

pub fn preparation_failed() { fail(0x200); }

fn fail(code: u32) {
    state::mark_failed(&CORTEXOS_LSE_REFERENCE.publication, code);
    engine::lse_failed();
}

pub fn before(status: u32) -> bool {
    if !admit_irq() { return false; }
    match unsafe { (&mut *CORTEXOS_LSE_REFERENCE.capture.get()).check_before(status) } {
        Ok(()) => true,
        Err(error) => { fail(error as u32); false }
    }
}

pub fn record(before: u32, counter: u32, after: u32) -> bool {
    let publication = CORTEXOS_LSE_REFERENCE.publication.load(Ordering::Acquire);
    if !state::irq_admitted(publication,
        engine::envelope_phase(), exception()) { return false; }
    if let Err(error) = unsafe { (&mut *CORTEXOS_LSE_REFERENCE.capture.get()).record(before, counter, after) } {
        fail(error as u32); return false;
    }
    match publication {
        state::UNSTARTED => {
            if CORTEXOS_LSE_REFERENCE.publication.compare_exchange(state::UNSTARTED, state::ACTIVE,
                Ordering::AcqRel, Ordering::Acquire).is_err() { fail(0x101); return false; }
            true
        }
        state::ACTIVE => true,
        state::CLOSING => {
            if !state::publish_finalized(&CORTEXOS_LSE_REFERENCE.publication) { fail(0x102); }
            false
        }
        _ => { fail(0x103); false }
    }
}

pub fn closing_pending() -> bool {
    state::closing_admitted(CORTEXOS_LSE_REFERENCE.publication.load(Ordering::Acquire),
        engine::envelope_phase(), exception())
}

pub fn begin_closing() -> bool {
    closing_pending() && state::begin_closing(&CORTEXOS_LSE_REFERENCE.publication)
}

pub fn finish_pending() -> bool {
    state::finish_admitted(CORTEXOS_LSE_REFERENCE.publication.load(Ordering::Acquire),
        engine::envelope_phase(), exception())
}

/// BSP has disabled CC4 and its interrupt and verified both readbacks.
pub fn publish_stopped() {
    if finish_pending() && !state::publish_frozen(&CORTEXOS_LSE_REFERENCE.publication) { fail(0x100); }
}

pub fn stop_failed() {
    if matches!(exception(), 0 | 15 | 66) { fail(0x100); }
}
