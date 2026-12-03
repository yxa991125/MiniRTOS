//! Independent-reference acquisition checks, not an absolute calibration claim.
#![forbid(unsafe_code)]

#[path = "../../../../src/bsp/f411_timing_config.rs"]
mod timing_config;

pub const COUNT: usize = 16;
pub const REFERENCE_DIVISOR: u32 = 31;
pub const INPUT_DIVISOR: u32 = 8;
pub const MAX_POLLS: u32 = 100_000;
// TIM11 and the CPU share the undivided APB2 clock. A whole window shorter
// than one counter period rules out hidden multiple wraps, without assuming
// the HSI's physical frequency or accepting a nominal HSE frequency as truth.
pub const MAX_WINDOW_CYCLES: u32 = 60_000;
pub const HSE_BITS: u32 = 15 << 16;
pub const HSE_ACTIVE: u32 = 7 << 16;
pub const RTCPRE_BITS: u32 = 31 << 16;
pub const TIM11_BIT: u32 = 1 << 18;
pub const CC1IF: u32 = 1 << 1;
pub const CC1OF: u32 = 1 << 9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Error {
    Context = 1,
    Clock = 2,
    Busy = 3,
    Readback = 4,
    ReferenceMissing = 5,
    CaptureTimeout = 6,
    InvalidCapture = 7,
    Restore = 8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Clocks {
    pub cr: u32,
    pub pllcfgr: u32,
    pub cfgr: u32,
    pub dckcfgr: u32,
    pub apb2enr: u32,
    pub apb2rstr: u32,
    pub bdcr: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Context {
    pub ipsr: u32,
    pub control: u32,
    pub primask: u32,
    pub basepri: u32,
    pub faultmask: u32,
    pub systick: u32,
    pub dwt: u32,
    pub demcr: u32,
    pub debug_apb2: u32,
    pub nvic_enabled: u32,
}

pub fn preflight(c: Context, r: Clocks) -> Result<(), Error> {
    if c.ipsr != 0 || c.control != 0 || c.primask != 0 || c.basepri != 0
        || c.faultmask != 0 || c.systick & 3 != 0
        || c.dwt & ((1 << 25) | 1) != 1 || c.demcr & (1 << 24) == 0
        || c.debug_apb2 & TIM11_BIT != 0 || c.nvic_enabled != 0
    {
        return Err(Error::Context);
    }
    let plan = timing_config::plan(timing_config::Clocks {
        cr: r.cr, pllcfgr: r.pllcfgr, cfgr: r.cfgr, dckcfgr: r.dckcfgr,
    }, 84_000_000).map_err(|_| Error::Clock)?;
    if r.cfgr & (7 << 13) != 0 || plan.timer_hz != 84_000_000 {
        return Err(Error::Clock);
    }
    if r.cr & HSE_BITS != 0 || r.cfgr & RTCPRE_BITS != 0
        || r.apb2enr & TIM11_BIT != 0 || r.apb2rstr & TIM11_BIT != 0
        || r.bdcr & (3 << 8) != 0
    { return Err(Error::Busy); }
    Ok(())
}

pub fn active(before: Clocks, during: Clocks) -> bool {
    during == Clocks {
        cr: before.cr | HSE_ACTIVE,
        cfgr: before.cfgr | RTCPRE_BITS,
        apb2enr: before.apb2enr | TIM11_BIT,
        ..before
    }
}

/// Whether restoring our three fields would leave all foreign fields intact.
pub fn owns_clock_fields(before: Clocks, now: Clocks) -> bool {
    Clocks {
        cr: now.cr & !HSE_ACTIVE,
        cfgr: now.cfgr & !RTCPRE_BITS,
        apb2enr: now.apb2enr & !TIM11_BIT,
        ..now
    } == before
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Timer {
    pub cr1: u32,
    pub dier: u32,
    pub ccmr1: u32,
    pub ccer: u32,
    pub psc: u32,
    pub arr: u32,
    pub remap: u32,
}

pub fn armed(t: Timer) -> bool {
    t == Timer { cr1: 1, dier: 0, ccmr1: 13, ccer: 1,
        psc: 0, arr: u16::MAX as u32, remap: 2 }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sample {
    pub ccr: u32,
    pub status_before: u32,
    pub status_after: u32,
    pub polls: u32,
    pub cycles_before: u32,
    pub cycles_after: u32,
    pub timer_before: u32,
    pub timer_after: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Window {
    pub cycles_start: u32,
    pub timer_start_cycles_after: u32,
    pub timer_stop_cycles_before: u32,
    pub cycles_stop: u32,
    pub timer_start: u32,
    pub timer_stop: u32,
    pub counter_start: u16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ratio {
    pub counter_ticks: u32,
    pub reference_periods: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Observation {
    pub before: Clocks,
    pub during: Clocks,
    pub after: Clocks,
    pub context: Context,
    pub timer: Timer,
    pub window: Window,
    pub ratio: Ratio,
    pub completed: u32,
    pub phase: u32,
    pub error: u32,
    pub cleanup_error: u32,
}

pub fn successful(o: Observation, samples: &[Sample]) -> bool {
    o.phase == 6 && o.completed == COUNT as u32 && o.error == 0 && o.cleanup_error == 0
        && preflight(o.context, o.before).is_ok() && active(o.before, o.during)
        && o.after == o.before && armed(o.timer)
        && validate(samples, o.window) == Ok(o.ratio)
}

pub fn validate(samples: &[Sample], w: Window) -> Result<Ratio, Error> {
    let span = w.cycles_stop.wrapping_sub(w.cycles_start);
    if samples.len() != COUNT || span == 0 || span > MAX_WINDOW_CYCLES {
        return Err(Error::InvalidCapture);
    }
    let start_after = w.timer_start_cycles_after.wrapping_sub(w.cycles_start);
    let stop_before = w.timer_stop_cycles_before.wrapping_sub(w.cycles_start);
    let timer_span = w.timer_stop.wrapping_sub(w.timer_start);
    if start_after > stop_before || stop_before > span || timer_span == 0
        || timer_span < ((stop_before - start_after) / 84).saturating_sub(1)
        || timer_span > span.div_ceil(84) + 1
    { return Err(Error::InvalidCapture); }
    let mut previous_cycles = start_after;
    let mut previous_timer = 0;
    let mut previous_capture = 0;
    let mut first_capture = 0;
    for (index, s) in samples.iter().enumerate() {
        let before = s.cycles_before.wrapping_sub(w.cycles_start);
        let after = s.cycles_after.wrapping_sub(w.cycles_start);
        let capture = (s.ccr as u16).wrapping_sub(w.counter_start) as u32;
        let timer_before = s.timer_before.wrapping_sub(w.timer_start);
        let timer_after = s.timer_after.wrapping_sub(w.timer_start);
        let allowed_status = CC1IF | 1;
        if s.ccr > u16::MAX as u32 || s.polls == 0 || s.polls > MAX_POLLS
            || s.status_before & CC1IF == 0
            || (s.status_before | s.status_after) & !allowed_status != 0
            || before < previous_cycles || after < before || after > stop_before
            || timer_before < previous_timer || timer_after < timer_before || timer_after > timer_span
            || capture == 0 || capture > after
            || (index != 0 && capture <= previous_capture)
        { return Err(Error::InvalidCapture); }
        // TIM2 is already running at CPU/84. Zero is legal for a sub-us read
        // bracket; even its largest allowed delta is not a calibration result.
        let bracket = after - before;
        if s.timer_after.wrapping_sub(s.timer_before) > bracket.div_ceil(84) + 1 {
            return Err(Error::InvalidCapture);
        }
        if index == 0 { first_capture = capture; }
        previous_cycles = after;
        previous_timer = timer_after;
        previous_capture = capture;
    }
    Ok(Ratio {
        counter_ticks: previous_capture - first_capture,
        reference_periods: (COUNT as u32 - 1) * REFERENCE_DIVISOR * INPUT_DIVISOR,
    })
}
