//! Supported F411 measurement clock configuration, not oscillator calibration.
#![forbid(unsafe_code)]

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Error {
    ClockSource = 1,
    Pll = 2,
    Frequency = 3,
    TimerPrescaler = 4,
    TimerReadback = 5,
    CounterStopped = 6,
    AlreadyStarted = 7,
    CoreCounter = 8,
    WrongContext = 9,
    ClockChanged = 10,
    CoreMissing = 11,
    CoreDisabled = 12,
    CoreStopped = 13,
    Epoch = 14,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clocks {
    pub cr: u32,
    pub pllcfgr: u32,
    pub cfgr: u32,
    pub dckcfgr: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    pub cpu_hz: u32,
    pub timer_hz: u32,
    pub prescaler: u32,
}

pub fn plan(r: Clocks, expected_cpu_hz: u32) -> Result<Plan, Error> {
    // Only the normal board's HSI PLL and undivided AHB are supported. Do not
    // infer HSE frequency, accept a pending source switch, or guess TIMPRE=1.
    if r.cr & ((1 << 0) | (1 << 1) | (1 << 24) | (1 << 25))
        != (1 << 0) | (1 << 1) | (1 << 24) | (1 << 25)
        || r.pllcfgr & (1 << 22) != 0
        || r.cfgr & 15 != 10
        || r.cfgr & (15 << 4) != 0
        || r.dckcfgr & (1 << 24) != 0
    {
        return Err(Error::ClockSource);
    }
    let m = r.pllcfgr & 63;
    let n = (r.pllcfgr >> 6) & 511;
    let p = (((r.pllcfgr >> 16) & 3) + 1) * 2;
    if !(2..=63).contains(&m) || !(50..=432).contains(&n)
        || !(1_000_000 * m..=2_000_000 * m).contains(&16_000_000)
    {
        return Err(Error::Pll);
    }
    let numerator = 16_000_000u64 * n as u64;
    let divisor = (m * p) as u64;
    if numerator < 100_000_000u64 * m as u64
        || numerator > 432_000_000u64 * m as u64
        || numerator % divisor != 0
    {
        return Err(Error::Pll);
    }
    let cpu_hz = (numerator / divisor) as u32;
    if cpu_hz != expected_cpu_hz || cpu_hz != 84_000_000 {
        return Err(Error::Frequency);
    }
    let apb_div = match (r.cfgr >> 10) & 7 {
        0..=3 => 1,
        bits => 1 << (bits - 3),
    };
    if cpu_hz / apb_div > 50_000_000 { return Err(Error::Frequency); }
    let timer_hz = cpu_hz / apb_div * if apb_div == 1 { 1 } else { 2 };
    if timer_hz % 1_000_000 != 0 || timer_hz / 1_000_000 > 65_536 {
        return Err(Error::TimerPrescaler);
    }
    Ok(Plan { cpu_hz, timer_hz, prescaler: timer_hz / 1_000_000 - 1 })
}

#[derive(Clone, Copy, Default, Debug)]
pub struct TimerReadback {
    pub clock_enable: u32,
    pub sleep_enable: u32,
    pub reset: u32,
    pub cr1: u32,
    pub cr2: u32,
    pub smcr: u32,
    pub dier: u32,
    pub ccer: u32,
    pub prescaler: u32,
    pub auto_reload: u32,
}

pub fn validate_timer(p: Plan, r: TimerReadback) -> Result<(), Error> {
    if r.clock_enable & 1 == 0 || r.sleep_enable & 1 == 0 || r.reset & 1 != 0
        || r.cr1 != 1 || r.cr2 != 0 || r.smcr != 0 || r.dier != 0 || r.ccer != 0
        || r.prescaler != p.prescaler || r.auto_reload != u32::MAX
    {
        Err(Error::TimerReadback)
    } else { Ok(()) }
}

/// Startup progress only: bounded reads, not frequency or WFI calibration.
pub fn wait_for_progress(mut read: impl FnMut() -> u32, budget: u32) -> Result<u32, Error> {
    let before = read();
    for _ in 0..budget {
        let delta = read().wrapping_sub(before);
        if delta != 0 { return Ok(delta); }
    }
    Err(Error::CounterStopped)
}
