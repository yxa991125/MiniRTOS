//! TIM5 belongs to the explicit LSE measurement configuration only.
use cortexos_timing_runtime::lse;
use stm32f4xx_hal::pac::{self, interrupt};

#[cfg(feature = "mpu-lse-prepared")]
#[path = "f411_lse_prepared.rs"]
mod prepared;
#[cfg(feature = "mpu-lse-prepared")]
pub(super) fn prepare() { prepared::initialize().expect("LSE preparation failed"); }
#[cfg(feature = "mpu-lse-prepared")]
pub(super) fn start_capture() { prepared::arm(); }

const DIER: *mut u32 = 0x4000_0c0c as *mut u32;
const SR: *const u32 = 0x4000_0c10 as *const u32;
const CCER: *mut u32 = 0x4000_0c20 as *mut u32;
const CCR4: *const u32 = 0x4000_0c40 as *const u32;

pub(super) fn reserve(_timer: pac::TIM5) {
    let enable = unsafe { (0x4002_3840 as *const u32).read_volatile() };
    assert_eq!(enable & 8, 0, "TIM5 already owned");
    pac::NVIC::unpend(pac::Interrupt::TIM5);
    unsafe { pac::NVIC::unmask(pac::Interrupt::TIM5); }
}

fn stop() -> bool {
    unsafe {
        DIER.write_volatile(0);
        CCER.write_volatile(0);
        DIER.read_volatile() == 0 && CCER.read_volatile() == 0
    }
}

pub(super) fn on_tick() {
    if lse::closing_pending() {
        if !lse::begin_closing() { lse::stop_failed(); }
    } else if lse::finish_pending() {
        if stop() {
            #[cfg(feature = "mpu-lse-prepared")]
            if !prepared::finish() { lse::stop_failed(); return; }
            lse::publish_stopped();
        } else { lse::stop_failed(); }
    }
}

#[interrupt]
fn TIM5() {
    let keep = if lse::admit_irq() {
        let before = unsafe { SR.read_volatile() };
        if lse::before(before) {
            let counter = unsafe { CCR4.read_volatile() };
            let after = unsafe { SR.read_volatile() };
            lse::record(before, counter, after)
        } else { false }
    } else { false };
    if !keep && !stop() { lse::stop_failed(); }
}
