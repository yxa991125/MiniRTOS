use core::{cell::UnsafeCell, sync::atomic::{AtomicU32, Ordering}};
use cortex_m::{asm, peripheral::DWT};
use stm32f4xx_hal::{pac, prelude::*, rcc::{Config, RccExt}};
use super::{production_timing, reference_capture, reference_contract::{self as contract, Observation, Sample}, reference_packet};

#[repr(C)]
struct Record { status: AtomicU32, words: UnsafeCell<[u32; reference_packet::WORDS - 1]> }
// One trusted boot writer publishes status last; no Rust reader borrows words.
unsafe impl Sync for Record {}
#[used]
#[unsafe(no_mangle)]
static CORTEXOS_REFERENCE_CAPTURE_RESULT: Record = Record {
    status: AtomicU32::new(0), words: UnsafeCell::new([0; reference_packet::WORDS - 1]),
};
const _: () = assert!(core::mem::size_of::<Record>() == reference_packet::WORDS * 4);

pub fn entry() -> ! {
    CORTEXOS_REFERENCE_CAPTURE_RESULT.status.store(1, Ordering::Release);
    let mut samples = [Sample::default(); contract::COUNT];
    let dp = pac::Peripherals::take().unwrap();
    let mut cp = cortex_m::Peripherals::take().unwrap();
    let rcc = dp.RCC.freeze(Config::hsi().sysclk(84.MHz()).pclk1(42.MHz()).pclk2(84.MHz()));
    let initialization = production_timing::initialize(dp.TIM2, rcc.clocks.sysclk().raw(), &mut cp.DCB, &mut cp.DWT);
    let (observation, initialization_error) = match initialization {
        Ok(()) if DWT::cycle_counter_enabled() => (reference_capture::run(dp.TIM11, &mut samples), 0),
        Ok(()) => (Observation { error: contract::Error::Clock as u32, ..Observation::default() }, 0),
        Err(error) => (Observation { error: contract::Error::Clock as u32, ..Observation::default() }, error as u32),
    };
    let words = reference_packet::encode(observation, &samples, initialization_error);
    for (index, value) in words[1..].iter().enumerate() {
        unsafe { CORTEXOS_REFERENCE_CAPTURE_RESULT.words.get().cast::<u32>().add(index).write_volatile(*value); }
    }
    asm::dsb();
    CORTEXOS_REFERENCE_CAPTURE_RESULT.status.store(words[0], Ordering::Release);
    loop { asm::nop(); }
}
