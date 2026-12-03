//! Firmware-owned preparation and a frozen capture bracket for B2 only.
use core::{cell::UnsafeCell, sync::atomic::{AtomicU32, Ordering}};
use cortexos_timing_runtime::{clock::{self, Endpoint}, lse};

#[path = "f411_lse_prepare_state.rs"]
mod protocol;
use protocol::{Error, Io, Owned, Reg};

const PREPARING: u32 = 1;
const READY: u32 = 2;
const ARMED: u32 = 3;
const STOPPED: u32 = 4;

#[repr(C)]
struct Payload { owned: Owned, start: [u32; 2], end: [u32; 2] }
#[repr(C)]
struct Prepared { publication: AtomicU32, payload: UnsafeCell<Payload> }
// Boot Thread then SysTick write in that order. TIM5 never borrows
// this record. Publication follows payload writes; readers use a halted CPU.
unsafe impl Sync for Prepared {}
#[used]
#[unsafe(no_mangle)]
static CORTEXOS_LSE_PREPARED: Prepared = Prepared {
    publication: AtomicU32::new(0),
    payload: UnsafeCell::new(Payload {
        owned: Owned { stage: 0, power_gate: 0, power_cr: 0, backup: 0 }, start: [0; 2], end: [0; 2],
    }),
};
const _: () = assert!(core::mem::size_of::<Prepared>() == 36);

struct Hardware;
fn address(reg: Reg) -> *mut u32 {
    let value: u32 = match reg {
        Reg::Enable => 0x4002_3840, Reg::Reset => 0x4002_3820,
        Reg::Sleep => 0x4002_3860, Reg::Backup => 0x4002_3870,
        Reg::Power => 0x4000_7000, Reg::Freeze => 0xe004_2008,
        Reg::Pending => 0xe000_e204, Reg::Active => 0xe000_e304,
        Reg::ClearPending => 0xe000_e284,
        Reg::Cr1 => 0x4000_0c00, Reg::Cr2 => 0x4000_0c04,
        Reg::Smcr => 0x4000_0c08, Reg::Dier => 0x4000_0c0c,
        Reg::Egr => 0x4000_0c14, Reg::Sr => 0x4000_0c10,
        Reg::Ccmr1 => 0x4000_0c18, Reg::Ccmr2 => 0x4000_0c1c,
        Reg::Ccer => 0x4000_0c20, Reg::Cnt => 0x4000_0c24,
        Reg::Psc => 0x4000_0c28, Reg::Arr => 0x4000_0c2c,
        Reg::Remap => 0x4000_0c50,
    };
    value as *mut u32
}
impl Io for Hardware {
    fn read(&mut self, reg: Reg) -> u32 { unsafe { address(reg).read_volatile() } }
    fn write(&mut self, reg: Reg, value: u32) { unsafe { address(reg).write_volatile(value); } }
    fn delay(&mut self, cycles: u32) { cortex_m::asm::delay(cycles); }
}

fn exception() -> u32 {
    let value: u32;
    unsafe { core::arch::asm!("mrs {0}, ipsr", out(reg) value, options(nostack, nomem, preserves_flags)); }
    value
}
fn words(value: u64) -> [u32; 2] { [value as u32, (value >> 32) as u32] }
fn failed(code: u32) {
    CORTEXOS_LSE_PREPARED.publication.store(0x8000_0000 | code, Ordering::Release);
    clock::fail();
    lse::preparation_failed();
}
fn abort_arm(code: u32) {
    cortex_m::interrupt::free(|_| {
        if !super::stop() { lse::stop_failed(); }
        Hardware.write(Reg::Sr, 0);
        Hardware.write(Reg::ClearPending, protocol::IRQ);
        failed(code);
    });
}

pub(super) fn initialize() -> Result<(), Error> {
    if !clock::privileged_thread() { return Err(Error::InUse); }
    CORTEXOS_LSE_PREPARED.publication.compare_exchange(0, PREPARING, Ordering::AcqRel, Ordering::Acquire)
        .map_err(|_| Error::InUse)?;
    let payload = unsafe { &mut *CORTEXOS_LSE_PREPARED.payload.get() };
    if let Err(error) = protocol::prepare(&mut Hardware, &mut payload.owned) {
        let cleanup = protocol::release(&mut Hardware, &mut payload.owned);
        let code = error as u32 | if cleanup.is_err() { 0x100 } else { 0 };
        CORTEXOS_LSE_PREPARED.publication.store(0x8000_0000 | code, Ordering::Release);
        return Err(error);
    }
    CORTEXOS_LSE_PREPARED.publication.store(READY, Ordering::Release);
    Ok(())
}

pub(super) fn arm() {
    if !clock::privileged_thread() || !lse::arm_admitted()
        || CORTEXOS_LSE_PREPARED.publication.load(Ordering::Acquire) != READY
    { failed(0x200); return; }
    let Ok(start) = clock::capture(Endpoint::Start) else { failed(0x211); return; };
    let payload = unsafe { &mut *CORTEXOS_LSE_PREPARED.payload.get() };
    payload.start = words(start.micros);
    // Mask priority-0 TIM5 through the CCER write/readback transaction.
    CORTEXOS_LSE_PREPARED.publication.store(ARMED, Ordering::Release);
    if let Err(error) = cortex_m::interrupt::free(|_| protocol::arm(&mut Hardware, &payload.owned)) {
        abort_arm(0x200 | error as u32);
        return;
    }
    for _ in 0..10_000 {
        if lse::is_failed() {
            abort_arm(0x213); return;
        }
        if lse::is_active() { return; }
        cortex_m::asm::delay(840);
    }
    cortex_m::interrupt::free(|_| {
        if lse::is_active() { return; }
        if lse::is_failed() { abort_arm(0x213); return; }
        abort_arm(0x212);
    });
}

/// Called only after the existing TIM5 stop readbacks succeed, outside CAPTURE.
#[inline(never)]
pub(super) fn finish() -> bool {
    if exception() != 15 || !lse::finish_pending()
        || CORTEXOS_LSE_PREPARED.publication.load(Ordering::Acquire) != ARMED
    { failed(0x300); return false; }
    let Ok(end) = clock::capture(Endpoint::End) else { failed(0x301); return false; };
    let payload = unsafe { &mut *CORTEXOS_LSE_PREPARED.payload.get() };
    payload.end = words(end.micros);
    if let Err(error) = protocol::validate(&mut Hardware, &payload.owned)
        .and_then(|_| protocol::release(&mut Hardware, &mut payload.owned))
    { failed(0x300 | error as u32); return false; }
    CORTEXOS_LSE_PREPARED.publication.store(STOPPED, Ordering::Release);
    true
}
