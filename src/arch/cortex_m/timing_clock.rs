//! Trusted hardware timebase. Test I/O exists only in the dedicated QEMU build.
use cortex_m::peripheral::{DCB, DWT};
use core::sync::atomic::{AtomicU32, Ordering};

#[path = "timing_epoch.rs"]
pub mod epoch;
pub use epoch::{Capture, Endpoint};
#[used]
#[unsafe(no_mangle)]
static CORTEXOS_TIMING_EPOCH: epoch::Clock = epoch::Clock::new();
#[used]
#[unsafe(no_mangle)]
static CORTEXOS_TIMING_SOURCE: AtomicU32 = AtomicU32::new(0);

struct Hardware;
impl epoch::Counters for Hardware {
    #[inline(always)]
    fn micros(&self) -> u32 {
        let address = CORTEXOS_TIMING_SOURCE.load(Ordering::Relaxed);
        if address==0 || address&3!=0 {
            CORTEXOS_TIMING_EPOCH.fail();
            return 0;
        }
        unsafe { (address as *const u32).read_volatile() }
    }
    #[inline(always)]
    fn cycles(&self) -> u32 { DWT::cycle_count() }
}

/// # Safety
/// `counter` is a live, exclusively owned, 32-bit 1 MHz upcounter register;
/// its clock/configuration remain fixed for this boot. No user may map it.
pub unsafe fn install_counter(counter: *const u32) -> Result<(), epoch::Error> {
    if !privileged_thread() || counter.is_null() || counter as usize & 3 != 0 {
        return Err(epoch::Error::NotStarted);
    }
    CORTEXOS_TIMING_EPOCH.initialize(|| {
        CORTEXOS_TIMING_SOURCE.store(counter as u32, Ordering::Relaxed);
        unsafe { counter.read_volatile() }
    })
}

pub fn fail() { CORTEXOS_TIMING_EPOCH.fail(); }

/// Only the trusted SysTick path may advance the anchor; never take a lock.
pub fn checkpoint() -> Result<(), epoch::Error> {
    let exception: u32;
    unsafe { core::arch::asm!("mrs {0}, ipsr", out(reg) exception, options(nostack, nomem, preserves_flags)); }
    if exception != 15 { return Err(epoch::Error::NotStarted); }
    CORTEXOS_TIMING_EPOCH.checkpoint(&Hardware)
}

#[inline(always)]
pub fn capture(endpoint: Endpoint) -> Result<Capture, epoch::Error> {
    #[cfg(feature="test-io")]
    {
        unsafe extern "C" {fn __cortexos_timing_fixture_sequence()->u32;}
        let _=endpoint;
        let n=unsafe{__cortexos_timing_fixture_sequence()};
        return if n==0{Err(epoch::Error::NotStarted)}else{Ok(Capture{micros:u64::from(n),cycles:n.wrapping_mul(84)})};
    }
    #[cfg(not(feature="test-io"))]
    CORTEXOS_TIMING_EPOCH.capture(&Hardware, endpoint)
}

#[derive(Clone, Copy, Debug)]
pub enum Error { WrongContext, Missing, Disabled, Stopped }

pub fn privileged_thread() -> bool {
    let (ipsr, control): (u32, u32);
    unsafe {
        core::arch::asm!("mrs {0}, ipsr", "mrs {1}, control", out(reg) ipsr,
            out(reg) control, options(nostack, nomem, preserves_flags));
    }
    ipsr == 0 && control & 1 == 0
}

pub fn initialize(dcb: &mut DCB, dwt: &mut DWT) -> Result<(), Error> {
    if !privileged_thread() { return Err(Error::WrongContext); }
    // DWT reads are UNKNOWN while DEMCR.TRCENA is clear, including capability bits.
    dcb.enable_trace();
    cortex_m::asm::dsb();
    cortex_m::asm::isb();
    if dcb.demcr.read() & (1 << 24) == 0 { return Err(Error::Disabled); }
    if !DWT::has_cycle_counter() { return Err(Error::Missing); }
    dwt.disable_cycle_counter();
    dwt.set_cycle_count(0);
    dwt.enable_cycle_counter();
    cortex_m::asm::dsb();
    cortex_m::asm::isb();
    if !DWT::cycle_counter_enabled() || dcb.demcr.read() & (1 << 24) == 0 {
        return Err(Error::Disabled);
    }
    let before = DWT::cycle_count();
    cortex_m::asm::delay(256);
    if DWT::cycle_count().wrapping_sub(before) == 0 { return Err(Error::Stopped); }
    Ok(())
}
