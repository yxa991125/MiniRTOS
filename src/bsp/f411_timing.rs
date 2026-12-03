//! TIM2 belongs exclusively to this explicit measurement firmware.
use core::{cell::UnsafeCell, sync::atomic::{AtomicU32, Ordering}};
use cortex_m::peripheral::{DCB, DWT};
use stm32f4xx_hal::pac;
use crate::kernel::timing_clock;

#[path = "f411_timing_config.rs"]
mod config;
use config::{Clocks, Error, TimerReadback};

#[repr(C)]
struct BootRecord {
    status: AtomicU32,
    words: UnsafeCell<[u32; 15]>,
}
// Only the successful 0->1 boot claimant writes words, before task publication.
// No Rust reader borrows the payload; a halted debugger can copy this record.
unsafe impl Sync for BootRecord {}
#[used]
#[unsafe(no_mangle)]
static CORTEXOS_TIMING_CLOCK: BootRecord = BootRecord {
    status: AtomicU32::new(0), words: UnsafeCell::new([0; 15]),
};
const _: () = assert!(core::mem::size_of::<BootRecord>() == 64);

pub(super) fn initialize(timer: pac::TIM2, cpu_hz: u32, dcb: &mut DCB, dwt: &mut DWT)
    -> Result<(), Error>
{
    if !timing_clock::privileged_thread() { return Err(Error::WrongContext); }
    CORTEXOS_TIMING_CLOCK.status.compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
        .map_err(|_| Error::AlreadyStarted)?;
    let result = configure(timer, cpu_hz, dcb, dwt);
    match result {
        Ok(words) => {
            unsafe { CORTEXOS_TIMING_CLOCK.words.get().write_volatile(words); }
            let counter = unsafe { (*pac::TIM2::ptr()).cnt().as_ptr() };
            if unsafe { timing_clock::install_counter(counter) }.is_err() {
                timing_clock::fail();
                CORTEXOS_TIMING_CLOCK.status.store(0x8000_0000 | Error::Epoch as u32, Ordering::Release);
                return Err(Error::Epoch);
            }
            CORTEXOS_TIMING_CLOCK.status.store(2, Ordering::Release);
            Ok(())
        }
        Err(error) => {
            CORTEXOS_TIMING_CLOCK.status.store(0x8000_0000 | error as u32, Ordering::Release);
            Err(error)
        }
    }
}

pub(super) fn on_tick() {
    if CORTEXOS_TIMING_CLOCK.status.load(Ordering::Acquire) != 2 { return; }
    let before = DWT::cycle_count();
    if !configuration_valid() || timing_clock::checkpoint().is_err()
        || DWT::cycle_count().wrapping_sub(before) == 0
    {
        timing_clock::fail();
    }
    #[cfg(feature = "mpu-lse-reference")]
    super::lse::on_tick();
}

fn configuration_valid() -> bool {
    // Immutable after status=2; the one-shot initializer cannot write again.
    let words = unsafe { &*CORTEXOS_TIMING_CLOCK.words.get() };
    let rcc = unsafe { &*pac::RCC::ptr() };
    let timer = unsafe { &*pac::TIM2::ptr() };
    rcc.cfgr().read().bits() == words[2] && rcc.dckcfgr().read().bits() == words[3]
        && rcc.pllcfgr().read().bits() == words[4] && rcc.cr().read().bits() == words[5]
        && rcc.apb1enr().read().bits() & 1 != 0 && rcc.apb1lpenr().read().bits() & 1 != 0
        && rcc.apb1rstr().read().bits() & 1 == 0
        && timer.psc().read().bits() == words[8] && timer.arr().read().bits() == words[9]
        && timer.cr1().read().bits() == 1 && timer.cr2().read().bits() == 0
        && timer.smcr().read().bits() == 0 && timer.dier().read().bits() == 0
        && timer.ccer().read().bits() == 0
        && unsafe { (0xE004_2008 as *const u32).read_volatile() } & 1 == 0
        && DWT::cycle_counter_enabled()
        && unsafe { (*DCB::PTR).demcr.read() } & (1 << 24) != 0
}

#[cfg(feature = "mpu-lse-prepared")]
#[inline(never)]
pub(super) fn witness_clock_valid() -> bool {
    CORTEXOS_TIMING_CLOCK.status.load(Ordering::Acquire) == 2 && configuration_valid()
}

#[inline(never)]
fn configure(timer: pac::TIM2, cpu_hz: u32, dcb: &mut DCB, dwt: &mut DWT)
    -> Result<[u32; 15], Error>
{
    let rcc = unsafe { &*pac::RCC::ptr() };
    let clocks = Clocks { cr: rcc.cr().read().bits(), pllcfgr: rcc.pllcfgr().read().bits(),
        cfgr: rcc.cfgr().read().bits(), dckcfgr: rcc.dckcfgr().read().bits() };
    let plan = config::plan(clocks, cpu_hz)?;
    timing_clock::initialize(dcb, dwt).map_err(|error| match error {
        timing_clock::Error::WrongContext => Error::WrongContext,
        timing_clock::Error::Missing => Error::CoreMissing,
        timing_clock::Error::Disabled => Error::CoreDisabled,
        timing_clock::Error::Stopped => Error::CoreStopped,
    })?;
    unsafe {
        rcc.apb1enr().modify(|r, w| w.bits(r.bits() | 1));
        let _ = rcc.apb1enr().read();
        rcc.apb1lpenr().modify(|r, w| w.bits(r.bits() | 1));
        rcc.apb1rstr().modify(|r, w| w.bits(r.bits() | 1));
        rcc.apb1rstr().modify(|r, w| w.bits(r.bits() & !1));
        timer.cr1().write(|w| w.bits(0));
        timer.cr2().write(|w| w.bits(0));
        timer.smcr().write(|w| w.bits(0));
        timer.dier().write(|w| w.bits(0));
        timer.ccer().write(|w| w.bits(0));
        timer.psc().write(|w| w.bits(plan.prescaler));
        timer.arr().write(|w| w.bits(u32::MAX));
        timer.egr().write(|w| w.bits(1));
        timer.sr().write(|w| w.bits(0));
        timer.cnt().write(|w| w.bits(0));
        timer.cr1().write(|w| w.bits(1));
    }
    cortex_m::asm::dsb();
    config::validate_timer(plan, TimerReadback {
        clock_enable: rcc.apb1enr().read().bits(), sleep_enable: rcc.apb1lpenr().read().bits(),
        reset: rcc.apb1rstr().read().bits(), cr1: timer.cr1().read().bits(),
        cr2: timer.cr2().read().bits(), smcr: timer.smcr().read().bits(),
        dier: timer.dier().read().bits(), ccer: timer.ccer().read().bits(),
        prescaler: timer.psc().read().bits(), auto_reload: timer.arr().read().bits(),
    })?;
    let cycles_before = DWT::cycle_count();
    let progress = config::wait_for_progress(|| timer.cnt().read().bits(), 100_000)?;
    let cycles = DWT::cycle_count().wrapping_sub(cycles_before);
    if cycles == 0 { return Err(Error::CounterStopped); }
    if clocks != (Clocks { cr: rcc.cr().read().bits(), pllcfgr: rcc.pllcfgr().read().bits(),
        cfgr: rcc.cfgr().read().bits(), dckcfgr: rcc.dckcfgr().read().bits() }) {
        return Err(Error::ClockChanged);
    }
    // The consumed PAC singleton is deliberately never returned to drivers.
    Ok([plan.cpu_hz, plan.timer_hz, clocks.cfgr, clocks.dckcfgr, clocks.pllcfgr,
        clocks.cr, dwt.ctrl.read(), dcb.demcr.read(), plan.prescaler, u32::MAX,
        timer.cr1().read().bits(), timer.dier().read().bits(), progress, cycles,
        unsafe { (0xE004_2008 as *const u32).read_volatile() }])
}
