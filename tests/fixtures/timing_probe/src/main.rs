#![no_std]
#![no_main]
#[cfg(feature = "test-io")]
compile_error!("timing hardware fixture must not contain test I/O");

use core::{cell::UnsafeCell, sync::atomic::{AtomicU32, Ordering}};
use cortex_m::{asm, peripheral::{DWT, syst::SystClkSource}};
use cortex_m_rt::{entry, exception};
use panic_halt as _;
use stm32f4xx_hal::{pac, prelude::*, rcc::{Config, RccExt}};

#[path = "../../../../src/arch/cortex_m/timing_clock.rs"]
pub(crate) mod timing_clock_impl;
mod kernel { pub(crate) use crate::timing_clock_impl as timing_clock; }
#[path = "../../../../src/bsp/f411_timing.rs"]
mod production_timing;
mod contract;
use contract::{Case, Sample};

#[used]
#[unsafe(no_mangle)]
#[unsafe(link_section = ".cortexos.identity")]
static CORTEXOS_FIRMWARE_IDENTITY: [u8; 32] = *include_bytes!(concat!(env!("OUT_DIR"), "/firmware_identity.bin"));

#[repr(C)]
struct Record { status: AtomicU32, words: UnsafeCell<[u32; 143]> }
unsafe impl Sync for Record {}
#[used]
#[unsafe(no_mangle)]
static CORTEXOS_TIMING_PROBE_RESULT: Record = Record {
    status: AtomicU32::new(0), words: UnsafeCell::new([0; 143]),
};
const _: () = assert!(core::mem::size_of::<Record>() == 576);
static TICKS: AtomicU32 = AtomicU32::new(0);

fn put(index: usize, value: u32) {
    assert!((1..144).contains(&index));
    unsafe { CORTEXOS_TIMING_PROBE_RESULT.words.get().cast::<u32>().add(index - 1).write_volatile(value); }
}
fn timer() -> u32 { unsafe { (*pac::TIM2::ptr()).cnt().read().bits() } }
fn capture() -> u32 {
    match timing_clock_impl::capture(timing_clock_impl::Endpoint::End) {
        Ok(_) => 0, Err(timing_clock_impl::epoch::Error::Failed) => 1, Err(_) => 2,
    }
}
fn wait_ticks(count: u32) {
    let start = TICKS.load(Ordering::Acquire);
    let cycles = DWT::cycle_count();
    while TICKS.load(Ordering::Acquire).wrapping_sub(start) < count {
        if DWT::cycle_count().wrapping_sub(cycles) > 84_000_000 { finish(0x8000_0002); }
        asm::nop();
    }
}
fn finish(status: u32) -> ! {
    unsafe { (*cortex_m::peripheral::SYST::PTR).csr.write(0); }
    asm::dsb();
    CORTEXOS_TIMING_PROBE_RESULT.status.store(status, Ordering::Release);
    loop { asm::nop(); }
}

#[exception]
fn SysTick() {
    production_timing::on_tick();
    TICKS.fetch_add(1, Ordering::Release);
}

#[cfg(not(any(reference_capture, lse_capture)))] #[entry]
fn main() -> ! {
    CORTEXOS_TIMING_PROBE_RESULT.status.store(1, Ordering::Release);
    let case = match env!("CORTEXOS_TIMING_CASE") {
        "wfi" => Case::Wfi, "stopped" => Case::Stopped,
        "prescaler" => Case::Prescaler, "sleep-gate" => Case::SleepGate,
        _ => finish(0x8000_0001),
    };
    put(1, 1); put(2, case as u32);
    let dp = pac::Peripherals::take().unwrap();
    let mut cp = cortex_m::Peripherals::take().unwrap();
    let rcc = dp.RCC.freeze(Config::hsi().sysclk(84.MHz()).pclk1(42.MHz()).pclk2(84.MHz()));
    if production_timing::initialize(dp.TIM2, rcc.clocks.sysclk().raw(), &mut cp.DCB, &mut cp.DWT).is_err() {
        finish(0x8000_0003);
    }
    cp.SCB.clear_sleepdeep(); cp.SCB.clear_sleeponexit();
    if !DWT::has_profiling_counter() { finish(0x8000_0004); }
    unsafe { cp.DWT.ctrl.modify(|value| value | (1 << 19)); }
    cp.SYST.set_clock_source(SystClkSource::Core);
    cp.SYST.set_reload(84_000 - 1);
    cp.SYST.clear_current(); cp.SYST.enable_interrupt(); cp.SYST.enable_counter();
    wait_ticks(3);
    let initial = capture();
    let hardware = unsafe { &*pac::TIM2::ptr() };
    let clocks = unsafe { &*pac::RCC::ptr() };
    match case {
        Case::Stopped => unsafe { hardware.cr1().write(|w| w.bits(0)); },
        Case::Prescaler => unsafe { hardware.psc().write(|w| w.bits(84)); },
        Case::SleepGate => unsafe { clocks.apb1lpenr().modify(|r, w| w.bits(r.bits() & !1)); },
        Case::Wfi => {},
    }
    asm::dsb();
    let mut samples = [Sample::default(); 16];
    let count = if matches!(case, Case::Wfi | Case::SleepGate) { 16 } else { 1 };
    for (index, sample) in samples[..count].iter_mut().enumerate() {
        if count == 16 { wait_ticks(1); }
        sample.tick_before = TICKS.load(Ordering::Acquire);
        sample.timer_before = timer(); sample.cycles_before = DWT::cycle_count();
        sample.sleep_before = DWT::sleep_count() as u32;
        if count == 16 { asm::dsb(); asm::wfi(); asm::isb(); } else { wait_ticks(2); }
        sample.sleep_after = DWT::sleep_count() as u32;
        sample.cycles_after = DWT::cycle_count(); sample.timer_after = timer();
        sample.tick_after = TICKS.load(Ordering::Acquire);
        for (offset, value) in sample.words().into_iter().enumerate() { put(16 + index * 8 + offset, value); }
    }
    let final_capture = capture();
    let (psc, cr1, lpen) = (hardware.psc().read().bits(), hardware.cr1().read().bits(), clocks.apb1lpenr().read().bits());
    put(4, count as u32); put(5, samples[..count].iter().filter(|s| s.slept()).count() as u32);
    put(6, initial); put(7, final_capture);
    put(8, clocks.cfgr().read().bits()); put(9, clocks.pllcfgr().read().bits());
    put(10, psc); put(11, cr1); put(12, lpen);
    put(13, unsafe { (0xE0042004 as *const u32).read_volatile() });
    put(14, unsafe { (0xE0042008 as *const u32).read_volatile() });
    put(15, cp.DWT.ctrl.read());
    if unsafe { (0xE0042004 as *const u32).read_volatile() } & 1 != 0
        || unsafe { (0xE0042008 as *const u32).read_volatile() } & 0x1801 != 0
    { finish(0x8000_0006); }
    if !contract::valid(case, &samples[..count], initial, final_capture, psc, cr1, lpen) {
        put(3, 1); finish(0x8000_0005);
    }
    finish(2)
}

#[allow(dead_code)]
mod reference_contract;
#[allow(dead_code)]
mod reference_capture;

#[cfg(reference_capture)]
mod reference_output;
#[cfg(reference_capture)]
mod reference_packet;

#[cfg(reference_capture)]
#[entry]
fn reference_main() -> ! { reference_output::entry() }

#[cfg(lse_capture)]
mod lse_capture;
#[cfg(lse_capture)]
#[entry]
fn lse_main() -> ! { lse_capture::entry() }
