//! Finite register protocol for the explicit firmware-owned LSE measurement.
#![forbid(unsafe_code)]

pub const TIMER: u32 = 8;
pub const POWER: u32 = 1 << 28;
pub const DBP: u32 = 1 << 8;
pub const IRQ: u32 = 1 << 18;
pub const START_POLLS: u32 = 10_000;
pub const STOP_POLLS: u32 = 1_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reg {
    Enable, Reset, Sleep, Backup, Power, Freeze, Pending, Active, ClearPending,
    Cr1, Cr2, Smcr, Dier, Ccmr1, Ccmr2, Ccer, Psc, Arr, Remap, Egr, Sr, Cnt,
}

pub trait Io {
    fn read(&mut self, reg: Reg) -> u32;
    fn write(&mut self, reg: Reg, value: u32);
    fn delay(&mut self, cycles: u32);
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { InUse = 1, Readback, StartTimeout, StopTimeout, Changed }

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Owned {
    pub stage: u32,
    pub power_gate: u32,
    pub power_cr: u32,
    pub backup: u32,
}

pub const CONFIG: [(Reg, u32); 10] = [
    (Reg::Cr1, 1), (Reg::Cr2, 0), (Reg::Smcr, 0), (Reg::Dier, 0),
    (Reg::Ccmr1, 0x0101), (Reg::Ccmr2, 0x0d01), (Reg::Ccer, 0),
    (Reg::Psc, 0), (Reg::Arr, u32::MAX), (Reg::Remap, 0x80),
];

fn wait_backup(io: &mut impl Io, value: u32, polls: u32, delay: u32) -> bool {
    for _ in 0..polls {
        if io.read(Reg::Backup) == value { return true; }
        io.delay(delay);
    }
    false
}

pub fn prepare(io: &mut impl Io, owned: &mut Owned) -> Result<(), Error> {
    let enable = io.read(Reg::Enable);
    let backup = io.read(Reg::Backup);
    if owned.stage != 0 || enable & TIMER != 0 || io.read(Reg::Reset) & TIMER != 0
        || io.read(Reg::Sleep) & TIMER == 0 || !matches!(backup, 0 | 3)
        || io.read(Reg::Freeze) & 0x1809 != 0
        || (io.read(Reg::Pending) | io.read(Reg::Active)) & IRQ != 0
    { return Err(Error::InUse); }
    owned.power_gate = enable & POWER;
    owned.backup = backup;
    owned.stage = 1;
    io.write(Reg::Enable, enable | POWER);
    if io.read(Reg::Enable) != enable | POWER { return Err(Error::Readback); }
    owned.power_cr = io.read(Reg::Power);
    owned.stage = 2;
    io.write(Reg::Power, owned.power_cr | DBP);
    if io.read(Reg::Power) != owned.power_cr | DBP { return Err(Error::Readback); }
    if io.read(Reg::Backup) != backup { return Err(Error::Changed); }
    // A ready crystal with no RTC selection/bypass is borrowed across resets.
    // Never restart or disable a reference that was already running.
    if backup == 0 { io.write(Reg::Backup, 1); }
    // These are bounded polling budgets, not calibrated time assertions.
    if !wait_backup(io, 3, START_POLLS, 84_000) { return Err(Error::StartTimeout); }
    owned.stage = 3;
    io.write(Reg::Enable, enable | POWER | TIMER);
    if io.read(Reg::Enable) != enable | POWER | TIMER { return Err(Error::Readback); }
    let reset = io.read(Reg::Reset);
    io.write(Reg::Reset, reset | TIMER);
    io.write(Reg::Reset, reset & !TIMER);
    io.write(Reg::Cr1, 0);
    for (reg, value) in CONFIG {
        if reg != Reg::Cr1 { io.write(reg, value); }
    }
    io.write(Reg::Egr, 1);
    io.write(Reg::Sr, 0);
    io.write(Reg::Cnt, 0);
    io.write(Reg::Cr1, 1);
    validate(io, owned)
}

/// Ready and stopped configurations both have the capture channel disabled.
pub fn validate(io: &mut impl Io, owned: &Owned) -> Result<(), Error> {
    if owned.stage != 3 || !matches!(owned.backup, 0 | 3)
        || io.read(Reg::Enable) & (POWER | TIMER) != POWER | TIMER
        || io.read(Reg::Reset) & TIMER != 0 || io.read(Reg::Sleep) & TIMER == 0
        || io.read(Reg::Backup) != 3 || io.read(Reg::Power) != owned.power_cr | DBP
        || io.read(Reg::Freeze) & 0x1809 != 0
    { return Err(Error::Changed); }
    for (reg, value) in CONFIG {
        if io.read(reg) != value { return Err(Error::Readback); }
    }
    Ok(())
}

pub fn arm(io: &mut impl Io, owned: &Owned) -> Result<(), Error> {
    validate(io, owned)?;
    if io.read(Reg::Sr) & !1 != 0 || (io.read(Reg::Pending) | io.read(Reg::Active)) & IRQ != 0 {
        return Err(Error::Changed);
    }
    io.write(Reg::Dier, 16);
    if io.read(Reg::Dier) != 16 { return Err(Error::Readback); }
    io.write(Reg::Ccer, 4096);
    if io.read(Reg::Ccer) != 4096 { return Err(Error::Readback); }
    Ok(())
}

/// No backup-domain reset. Restore only the clock and write-access bits owned here.
pub fn release(io: &mut impl Io, owned: &mut Owned) -> Result<(), Error> {
    if owned.stage == 0 { return Ok(()); }
    if owned.stage > 3 || !matches!(owned.backup, 0 | 3)
        || io.read(Reg::Enable) & POWER == 0 { return Err(Error::Changed); }
    if owned.stage == 3 {
        if io.read(Reg::Enable) & TIMER == 0 { return Err(Error::Changed); }
        io.write(Reg::Dier, 0);
        io.write(Reg::Ccer, 0);
        if io.read(Reg::Dier) != 0 || io.read(Reg::Ccer) != 0 { return Err(Error::Readback); }
        io.write(Reg::Sr, 0);
        io.write(Reg::ClearPending, IRQ);
        if (io.read(Reg::Pending) | io.read(Reg::Active)) & IRQ != 0 { return Err(Error::Changed); }
        io.write(Reg::Cr1, 0);
        let reset = io.read(Reg::Reset);
        if reset & TIMER != 0 { return Err(Error::Changed); }
        io.write(Reg::Reset, reset | TIMER);
        io.write(Reg::Reset, reset);
        let enable = io.read(Reg::Enable);
        io.write(Reg::Enable, enable & !TIMER);
        if io.read(Reg::Enable) != enable & !TIMER { return Err(Error::Readback); }
    }
    if owned.stage >= 2 {
        let backup = io.read(Reg::Backup);
        if backup & !3 != 0 || (owned.backup == 3 && backup != 3)
            || io.read(Reg::Power) & !DBP != owned.power_cr & !DBP { return Err(Error::Changed); }
        if owned.backup == 0 {
            io.write(Reg::Backup, 0);
            // RM0383: LSERDY clears six LSE periods after LSEON is cleared.
            if !wait_backup(io, 0, STOP_POLLS, 84) { return Err(Error::StopTimeout); }
        }
        io.write(Reg::Power, owned.power_cr);
        if io.read(Reg::Power) != owned.power_cr { return Err(Error::Readback); }
    }
    let enable = io.read(Reg::Enable);
    io.write(Reg::Enable, (enable & !POWER) | owned.power_gate);
    if io.read(Reg::Enable) != (enable & !POWER) | owned.power_gate { return Err(Error::Readback); }
    owned.stage = 4;
    Ok(())
}
