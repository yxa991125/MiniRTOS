//! One bounded, trusted LSE/TIM5 observation. No RTC selection or HSI trim.
use core::{cell::UnsafeCell, sync::atomic::{AtomicU32, Ordering}};
use cortex_m::{asm, peripheral::DWT};
use stm32f4xx_hal::{pac, prelude::*, rcc::{Config, RccExt}};

const COUNT: usize = 129;
const WORDS: usize = 64 + COUNT * 7;
const START_LIMIT: u32 = 504_000_000;
const WINDOW_LIMIT: u32 = 8_400_000;
const TIM5: u32 = 1 << 3;
const PWREN: u32 = 1 << 28;

#[repr(C)]
struct Record { status: AtomicU32, words: UnsafeCell<[u32; WORDS - 1]> }
// Single startup writer; readers observe the release-published final status.
unsafe impl Sync for Record {}
#[used]
#[unsafe(no_mangle)]
static CORTEXOS_LSE_CAPTURE_RESULT: Record = Record {
    status: AtomicU32::new(0), words: UnsafeCell::new([0; WORDS - 1]),
};

fn put(i: usize, value: u32) {
    assert!((1..WORDS).contains(&i));
    unsafe { CORTEXOS_LSE_CAPTURE_RESULT.words.get().cast::<u32>().add(i - 1).write_volatile(value); }
}
fn clocks() -> [u32; 8] {
    let r = unsafe { &*pac::RCC::ptr() };
    [r.cr().read().bits(), r.pllcfgr().read().bits(), r.cfgr().read().bits(),
     r.dckcfgr().read().bits(), r.apb1enr().read().bits(), r.apb1rstr().read().bits(),
     r.bdcr().read().bits(), if r.apb1enr().read().bits() & PWREN != 0 {
         unsafe { (*pac::PWR::ptr()).cr().read().bits() }
     } else { 0 }]
}
fn snapshot(at: usize, values: [u32; 8]) {
    for (i, value) in values.into_iter().enumerate() { put(at + i, value); }
}
fn finish(error: u32, cleanup: u32) -> ! {
    put(3, error); put(4, cleanup);
    asm::dsb();
    CORTEXOS_LSE_CAPTURE_RESULT.status.store(
        if error == 0 && cleanup == 0 { 2 } else { 0x8000_0000 | error | (cleanup << 16) }, Ordering::Release);
    loop { asm::nop(); }
}
fn tim2() -> u32 { unsafe { (*pac::TIM2::ptr()).cnt().read().bits() } }

pub fn entry() -> ! {
    CORTEXOS_LSE_CAPTURE_RESULT.status.store(1, Ordering::Release);
    put(1, 1); put(2, 6); put(6, WORDS as u32);
    put(45, COUNT as u32); put(46, 8); put(47, 1024); put(48, WINDOW_LIMIT);
    let dp = pac::Peripherals::take().unwrap();
    let mut cp = cortex_m::Peripherals::take().unwrap();
    let rcc = dp.RCC.freeze(Config::hsi().sysclk(84.MHz()).pclk1(42.MHz()).pclk2(84.MHz()));
    if let Err(error) = super::production_timing::initialize(
        dp.TIM2, rcc.clocks.sysclk().raw(), &mut cp.DCB, &mut cp.DWT) {
        put(7, error as u32); finish(1, 0);
    }
    let before = clocks();
    snapshot(8, before);
    let (ipsr, control, primask, basepri, faultmask): (u32, u32, u32, u32, u32);
    unsafe {
        core::arch::asm!("mrs {0}, IPSR", "mrs {1}, CONTROL", "mrs {2}, PRIMASK",
            "mrs {3}, BASEPRI", "mrs {4}, FAULTMASK", out(reg) ipsr, out(reg) control,
            out(reg) primask, out(reg) basepri, out(reg) faultmask,
            options(nomem, nostack, preserves_flags));
    }
    for (i, v) in [ipsr, control, primask, basepri, faultmask].into_iter().enumerate() { put(50 + i, v); }
    put(55, cp.DWT.ctrl.read()); put(56, cp.DCB.demcr.read()); put(57, cp.SYST.csr.read());
    let nvic = (0..8).fold(0, |mask, bank| mask | unsafe { (0xE000_E100 as *const u32).add(bank).read_volatile() });
    put(58, nvic);
    let debug = unsafe { (0xE004_2004 as *const u32).read_volatile() };
    let freeze = unsafe { (0xE004_2008 as *const u32).read_volatile() };
    put(59, debug); put(60, freeze);
    if [ipsr, control, primask, basepri, faultmask] != [0; 5] || nvic != 0
        || cp.SYST.csr.read() & 3 != 0 || debug != 0 || freeze != 0
        || before[4] & TIM5 != 0 || before[5] & TIM5 != 0 || before[6] != 0
        || before[0] & 0xF0000 != 0 || !DWT::cycle_counter_enabled() {
        snapshot(24, clocks()); finish(2, 0);
    }
    // The host arms only after complete Flash verification and a checked reset.
    let waiting = DWT::cycle_count();
    loop {
        let armed = unsafe { CORTEXOS_LSE_CAPTURE_RESULT.words.get().cast::<u32>().add(62).read_volatile() };
        if armed == 0x4C53_4531 { break; }
        if armed != 0 || DWT::cycle_count().wrapping_sub(waiting) >= 840_000_000 { finish(7, 0); }
    }
    let r = unsafe { &*pac::RCC::ptr() };
    let p = dp.PWR;
    let t = dp.TIM5;
    let mut acquired = false;
    // Read PWR only after acquiring its clock; never reset the backup domain.
    unsafe { r.apb1enr().modify(|v, w| w.bits(v.bits() | PWREN)); }
    let _ = r.apb1enr().read().bits();
    let original_pwr = p.cr().read().bits();
    put(62, original_pwr);
    let result: Result<(), u32> = (|| {
        put(49, 1);
        unsafe { p.cr().modify(|v, w| w.bits(v.bits() | (1 << 8))); }
        if p.cr().read().bits() & (1 << 8) == 0 { return Err(3); }
        unsafe { r.bdcr().modify(|v, w| w.bits(v.bits() | 1)); }
        let start = DWT::cycle_count();
        let mut ready = false;
        for polls in 1..=50_000_000u32 {
            put(61, polls);
            if r.bdcr().read().bits() & 2 != 0 { ready = true; break; }
            if DWT::cycle_count().wrapping_sub(start) >= START_LIMIT { break; }
        }
        if !ready { return Err(4); }
        put(49, 2);
        unsafe {
            r.apb1enr().modify(|v, w| w.bits(v.bits() | TIM5));
            let _ = r.apb1enr().read().bits();
            acquired = true;
            r.apb1rstr().modify(|v, w| w.bits(v.bits() | TIM5));
            r.apb1rstr().modify(|v, w| w.bits(v.bits() & !TIM5));
            t.cr1().write(|w| w.bits(0)); t.dier().write(|w| w.bits(0));
            t.ccer().write(|w| w.bits(0)); t.psc().write(|w| w.bits(0));
            t.arr().write(|w| w.bits(u32::MAX)); t.smcr().write(|w| w.bits(0));
            // CC4S=01 (TI4), IC4PSC=11 (each eighth rising edge), no filter.
            t.ccmr2_input().write(|w| w.bits(13 << 8));
            t.or().write(|w| w.bits(2 << 6));
            t.egr().write(|w| w.bits(1)); t.sr().write(|w| w.bits(0));
            t.cnt().write(|w| w.bits(0));
        }
        let start = DWT::cycle_count(); put(40, start); put(42, tim2());
        unsafe { t.cr1().write(|w| w.bits(1)); t.ccer().write(|w| w.bits(1 << 12)); }
        for (i, value) in [t.cr1().read().bits(), t.dier().read().bits(), t.ccmr2_input().read().bits(),
            t.ccer().read().bits(), t.psc().read().bits(), t.arr().read().bits(),
            t.or().read().bits(), t.smcr().read().bits()].into_iter().enumerate() { put(32 + i, value); }
        snapshot(16, clocks());
        put(44, unsafe { (*pac::TIM2::ptr()).psc().read().bits() });
        put(49, 3);
        for i in 0..COUNT {
            loop {
                if DWT::cycle_count().wrapping_sub(start) >= WINDOW_LIMIT { return Err(5); }
                let sr = t.sr().read().bits();
                if sr & (1 << 12) != 0 { return Err(6); }
                if sr & (1 << 4) != 0 {
                    let at = 64 + i * 7;
                    put(at + 1, sr); put(at + 3, DWT::cycle_count()); put(at + 5, tim2());
                    put(at, t.ccr4().read().bits());
                    put(at + 6, tim2()); put(at + 4, DWT::cycle_count());
                    let after = t.sr().read().bits(); put(at + 2, after);
                    put(5, i as u32 + 1);
                    if after & (1 << 12) != 0 { return Err(6); }
                    break;
                }
            }
        }
        put(43, tim2()); put(41, DWT::cycle_count()); put(49, 4);
        Ok(())
    })();
    // Restore only acquired TIM5/LSE/DBP fields, leaving RTC selection untouched.
    let mut cleanup = 0;
    let during = clocks();
    if during[..4] != before[..4] || during[5] != before[5]
        || during[6] & !3 != before[6] || during[4] & !(TIM5 | PWREN) != before[4] & !(TIM5 | PWREN) {
        cleanup = 1;
    } else {
        unsafe {
            if acquired {
                t.ccer().write(|w| w.bits(0)); t.cr1().write(|w| w.bits(0));
                r.apb1rstr().modify(|v, w| w.bits(v.bits() | TIM5));
                r.apb1rstr().modify(|v, w| w.bits(v.bits() & !TIM5));
                r.apb1enr().modify(|v, w| w.bits(v.bits() & !TIM5));
            }
            r.bdcr().modify(|v, w| w.bits(v.bits() & !1));
        }
        let start = DWT::cycle_count();
        while r.bdcr().read().bits() & 2 != 0 {
            if DWT::cycle_count().wrapping_sub(start) >= 8_400_000 { cleanup = 2; break; }
        }
        unsafe {
            p.cr().modify(|v, w| w.bits((v.bits() & !(1 << 8)) | (original_pwr & (1 << 8))));
            r.apb1enr().modify(|v, w| w.bits((v.bits() & !PWREN) | (before[4] & PWREN)));
        }
        asm::dsb(); asm::isb();
        if clocks() != before { cleanup = 3; }
    }
    snapshot(24, clocks());
    finish(result.err().unwrap_or(0), cleanup)
}
