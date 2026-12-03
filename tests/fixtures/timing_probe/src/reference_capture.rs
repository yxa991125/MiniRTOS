//! Trusted, synchronous acquisition. Not selected by any existing fixture case.
use cortex_m::{asm, peripheral::DWT};
use stm32f4xx_hal::pac;
use super::reference_contract::{self as contract, Clocks, Context, Error, Observation, Sample, Timer};

fn clocks() -> Clocks {
    // RCC ownership is restricted by preflight; no clock tree source is changed.
    let r = unsafe { &*pac::RCC::ptr() };
    Clocks { cr: r.cr().read().bits(), pllcfgr: r.pllcfgr().read().bits(),
        cfgr: r.cfgr().read().bits(), dckcfgr: r.dckcfgr().read().bits(),
        apb2enr: r.apb2enr().read().bits(), apb2rstr: r.apb2rstr().read().bits(),
        bdcr: r.bdcr().read().bits() }
}

fn context() -> Context {
    let (ipsr, control, primask, basepri, faultmask);
    unsafe {
        core::arch::asm!("mrs {0}, IPSR", "mrs {1}, CONTROL", "mrs {2}, PRIMASK",
            "mrs {3}, BASEPRI", "mrs {4}, FAULTMASK", out(reg) ipsr, out(reg) control,
            out(reg) primask, out(reg) basepri, out(reg) faultmask,
            options(nomem, nostack, preserves_flags));
    }
    Context { ipsr, control, primask, basepri, faultmask,
        systick: unsafe { (*cortex_m::peripheral::SYST::PTR).csr.read() },
        dwt: unsafe { (*DWT::PTR).ctrl.read() },
        demcr: unsafe { (*cortex_m::peripheral::DCB::PTR).demcr.read() },
        debug_apb2: unsafe { (0xE004_200C as *const u32).read_volatile() },
        nvic_enabled: (0..8).fold(0, |mask, bank| mask | unsafe {
            (0xE000_E100 as *const u32).add(bank).read_volatile()
        }) }
}

fn timer(t: &pac::TIM11) -> Timer {
    Timer { cr1: t.cr1().read().bits(), dier: t.dier().read().bits(),
        ccmr1: t.ccmr1_input().read().bits(), ccer: t.ccer().read().bits(),
        psc: t.psc().read().bits(), arr: t.arr().read().bits(), remap: t.or().read().bits() }
}

fn tim2() -> u32 { unsafe { (*pac::TIM2::ptr()).cnt().read().bits() } }

fn tim2_ready() -> bool {
    let t = unsafe { &*pac::TIM2::ptr() };
    let r = unsafe { &*pac::RCC::ptr() };
    r.apb1enr().read().bits() & 1 != 0 && r.apb1rstr().read().bits() & 1 == 0
        && t.cr1().read().bits() == 1 && t.psc().read().bits() == 83
        && t.arr().read().bits() == u32::MAX && t.cr2().read().bits() == 0
        && t.smcr().read().bits() == 0 && t.dier().read().bits() == 0
        && t.ccer().read().bits() == 0
}

fn hse_ready(expected: bool) -> bool {
    let r = unsafe { &*pac::RCC::ptr() };
    (0..contract::MAX_POLLS).any(|_| (r.cr().read().bits() & (1 << 17) != 0) == expected)
}

fn restore(t: &pac::TIM11, before: Clocks, acquired: bool) -> Result<Clocks, Error> {
    if !contract::owns_clock_fields(before, clocks()) { return Err(Error::Restore); }
    let r = unsafe { &*pac::RCC::ptr() };
    // Only fields acquired from their inactive state may be changed back.
    unsafe {
        if acquired {
            t.ccer().write(|w| w.bits(0));
            t.cr1().write(|w| w.bits(0));
            r.apb2rstr().modify(|v, w| w.bits(v.bits() | contract::TIM11_BIT));
            r.apb2rstr().modify(|v, w| w.bits(v.bits() & !contract::TIM11_BIT));
            r.apb2enr().modify(|v, w| w.bits(v.bits() & !contract::TIM11_BIT));
        }
        r.cr().modify(|v, w| w.bits(v.bits() & !(1 << 16)));
    }
    if !hse_ready(false) { return Err(Error::Restore); }
    unsafe {
        r.cfgr().modify(|v, w| w.bits(v.bits() & !contract::RTCPRE_BITS));
        r.cr().modify(|v, w| w.bits(v.bits() & !(1 << 18)));
    }
    asm::dsb(); asm::isb();
    let after = clocks();
    if after != before { return Err(Error::Restore); }
    Ok(after)
}

/// Consumes an otherwise unused TIM11. Must run before enabling SysTick or
/// opening any production measurement window. TIM2/DWT may be initialized,
/// but no accepted timing sample may span the temporary RCC changes. No IRQ,
/// DMA, pin, HSI trim, PLL source or backup-domain state is written.
pub fn run(t: pac::TIM11, samples: &mut [Sample; contract::COUNT]) -> Observation {
    let before = clocks();
    let mut output = Observation { before, during: before, after: before,
        context: context(), phase: 1, ..Observation::default() };
    samples.fill(Sample::default());
    if let Err(error) = contract::preflight(output.context, before) {
        output.error = error as u32; return output;
    }
    if !tim2_ready() { output.error = Error::Readback as u32; return output; }
    let r = unsafe { &*pac::RCC::ptr() };
    let mut acquired = false;
    let mut started = false;
    let result = (|| {
        output.phase = 2;
        unsafe {
            r.cr().modify(|v, w| w.bits(v.bits() | (1 << 18)));
            r.cfgr().modify(|v, w| w.bits(v.bits() | contract::RTCPRE_BITS));
            r.cr().modify(|v, w| w.bits(v.bits() | (1 << 16)));
        }
        if !hse_ready(true) { return Err(Error::ReferenceMissing); }
        output.phase = 3;
        unsafe {
            r.apb2enr().modify(|v, w| w.bits(v.bits() | contract::TIM11_BIT));
            // The mandatory clock-enable readback precedes the first access.
            let _ = r.apb2enr().read().bits();
            acquired = true;
            r.apb2rstr().modify(|v, w| w.bits(v.bits() | contract::TIM11_BIT));
            r.apb2rstr().modify(|v, w| w.bits(v.bits() & !contract::TIM11_BIT));
            t.cr1().write(|w| w.bits(0)); t.dier().write(|w| w.bits(0));
            t.ccer().write(|w| w.bits(0)); t.psc().write(|w| w.bits(0));
            t.arr().write(|w| w.bits(u16::MAX as u32));
            t.ccmr1_input().write(|w| w.bits(13)); t.or().write(|w| w.bits(2));
            t.egr().write(|w| w.bits(1)); t.sr().write(|w| w.bits(0));
            t.cnt().write(|w| w.bits(0));
        }
        asm::dsb();
        output.window.cycles_start = DWT::cycle_count();
        output.window.timer_start = tim2();
        output.window.timer_start_cycles_after = DWT::cycle_count();
        unsafe {
            t.cr1().write(|w| w.bits(1));
            t.ccer().write(|w| w.bits(1));
        }
        started = true;
        output.timer = timer(&t);
        output.during = clocks();
        if !contract::armed(output.timer) || !contract::active(before, output.during) {
            return Err(Error::Readback);
        }
        output.phase = 4;
        for s in samples.iter_mut() {
            for polls in 1..=contract::MAX_POLLS {
                if DWT::cycle_count().wrapping_sub(output.window.cycles_start) > contract::MAX_WINDOW_CYCLES {
                    return Err(Error::CaptureTimeout);
                }
                let status = t.sr().read().bits();
                s.status_before = status; s.polls = polls;
                if status & contract::CC1OF != 0 { return Err(Error::InvalidCapture); }
                if status & contract::CC1IF != 0 {
                    s.cycles_before = DWT::cycle_count(); s.timer_before = tim2();
                    s.ccr = t.ccr1().read().bits();
                    s.timer_after = tim2(); s.cycles_after = DWT::cycle_count();
                    s.status_after = t.sr().read().bits();
                    output.completed += 1;
                    if s.status_after & contract::CC1OF != 0 { return Err(Error::InvalidCapture); }
                    break;
                }
                if polls == contract::MAX_POLLS { return Err(Error::CaptureTimeout); }
            }
        }
        unsafe { t.ccer().write(|w| w.bits(0)); t.cr1().write(|w| w.bits(0)); }
        asm::dsb();
        started = false;
        output.window.timer_stop_cycles_before = DWT::cycle_count();
        output.window.timer_stop = tim2();
        output.window.cycles_stop = DWT::cycle_count();
        output.phase = 5;
        if clocks() != output.during || !tim2_ready() { return Err(Error::Readback); }
        output.ratio = contract::validate(samples, output.window)?;
        Ok(())
    })();
    // Cleanup failure wins over a plausible sample; never certify unrestored state.
    if started {
        unsafe { t.ccer().write(|w| w.bits(0)); t.cr1().write(|w| w.bits(0)); }
        asm::dsb();
        output.window.timer_stop_cycles_before = DWT::cycle_count();
        output.window.timer_stop = tim2();
        output.window.cycles_stop = DWT::cycle_count();
    }
    if output.phase < 4 { output.during = clocks(); }
    if let Err(error) = result { output.error = error as u32; }
    if let Err(error) = restore(&t, before, acquired) { output.cleanup_error = error as u32; }
    output.after = clocks();
    if output.error == 0 && output.cleanup_error == 0 { output.phase = 6; }
    output
}
