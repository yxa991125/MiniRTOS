#![forbid(unsafe_code)]

#[cfg(feature = "mpu-reference")]
pub const SVC_PRIORITY: u8 = 0x10;
#[cfg(not(feature = "mpu-reference"))]
pub const SVC_PRIORITY: u8 = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockStart {
    Unchanged,
    StartConfigured,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartError {
    WrongContext,
    InterruptsMasked,
    InvalidPriorities,
    InvalidIrqConfiguration,
    InterruptAlreadyEnabled,
    InvalidInterruptState,
    ClockAlreadyRunning,
    ClockChanged,
    InvalidReload,
    InvalidFrequency,
    AlreadyPrepared,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TickConfig {
    reload: u32,
}

impl TickConfig {
    pub fn from_cycles(cycles: u32) -> Result<Self, StartError> {
        if !(2..=0x100_0000).contains(&cycles) {
            return Err(StartError::InvalidReload);
        }
        Ok(Self { reload: cycles - 1 })
    }

    pub fn for_frequency(core_hz: u32, tick_hz: u32) -> Result<Self, StartError> {
        if tick_hz == 0 || core_hz % tick_hz != 0 {
            return Err(StartError::InvalidFrequency);
        }
        Self::from_cycles(core_hz / tick_hz)
    }

    pub fn reload(self) -> u32 {
        self.reload
    }
}

#[derive(Clone, Copy)]
pub struct Snapshot {
    pub exception: u32,
    pub control: u32,
    pub primask: u32,
    pub faultmask: u32,
    pub basepri: u32,
    pub priority_group: u8,
    pub svc_priority: u8,
    pub systick_priority: u8,
    pub pendsv_priority: u8,
    pub systick_control: u32,
    pub systick_reload: u32,
}

#[derive(Clone, Copy)]
pub struct PreparedConfig {
    reload: u32,
    priorities: [u8; 4],
    mask: u8,
    clock: ClockStart,
    source: u8,
}

impl PreparedConfig {
    pub fn capture(s: Snapshot, clock: ClockStart) -> Result<Self, StartError> {
        let mask = validate(s, clock)?;
        Ok(Self {
            reload: s.systick_reload,
            priorities: [s.priority_group, s.svc_priority, s.systick_priority, s.pendsv_priority],
            mask, clock, source: (s.systick_control & 4) as u8,
        })
    }

    pub fn mask(self) -> u8 { self.mask }
    pub fn clock(self) -> ClockStart { self.clock }

    pub fn validate_commit(self, s: Snapshot) -> Result<(), StartError> {
        if s.exception != 0 || s.control & 3 != 0 { return Err(StartError::WrongContext); }
        if s.primask != 0 || s.faultmask != 0 || s.basepri != self.mask as u32 {
            return Err(StartError::InterruptsMasked);
        }
        if [s.priority_group, s.svc_priority, s.systick_priority, s.pendsv_priority] != self.priorities {
            return Err(StartError::InvalidPriorities);
        }
        if self.clock == ClockStart::StartConfigured {
            if s.systick_control & 3 != 0 { return Err(StartError::ClockAlreadyRunning); }
            if s.systick_reload != self.reload || s.systick_control & 4 != self.source as u32 {
                return Err(StartError::ClockChanged);
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IrqPriority {
    pub number: u16,
    pub priority: u8,
}

#[derive(Clone, Copy, Debug)]
pub struct InterruptPolicy {
    pub implemented_bits: u8,
    pub irqs: &'static [IrqPriority],
}

#[derive(Clone, Copy)]
pub struct InterruptState {
    pub priority_group: u8,
    pub svc_priority: u8,
    pub systick_priority: u8,
    pub pendsv_priority: u8,
    pub fault_priorities: [u8; 3],
    pub debug_priority: u8,
    pub shcsr: u32,
    pub ccr: u32,
    pub demcr: u32,
}

impl InterruptPolicy {
    pub fn validate(self, count: u16, state: InterruptState) -> Result<(), StartError> {
        validate_irq_list(self.implemented_bits, count, self.irqs)?;
        let implemented = (0xFFu16 << (8 - self.implemented_bits)) as u8;
        if SVC_PRIORITY & !implemented != 0 || state.priority_group != 0 || state.svc_priority != SVC_PRIORITY
            || state.systick_priority != (0xFE & implemented)
            || state.pendsv_priority != implemented
            || state.fault_priorities != [0; 3] || state.debug_priority != 0
        {
            return Err(StartError::InvalidPriorities);
        }
        if state.shcsr & (7 << 16) != 7 << 16
            || state.ccr & ((1 << 9) | 3) != 1 << 9
            || state.demcr & (15 << 16) != 0
        {
            return Err(StartError::InvalidInterruptState);
        }
        Ok(())
    }

    pub fn validate_bank(self, count: u16, bank: u16, enabled: u32, active: u32) -> Result<(), StartError> {
        validate_irq_list(self.implemented_bits, count, self.irqs)?;
        if bank >= count.div_ceil(32) {
            return Err(StartError::InvalidIrqConfiguration);
        }
        let mut expected = 0;
        for irq in self.irqs {
            if irq.number / 32 == bank {
                expected |= 1 << (irq.number % 32);
            }
        }
        if enabled != expected || active != 0 {
            return Err(StartError::InvalidInterruptState);
        }
        Ok(())
    }
}

fn validate_boot_context(s: Snapshot) -> Result<(), StartError> {
    if s.exception != 0 || s.control & 3 != 0 {
        return Err(StartError::WrongContext);
    }
    if s.primask != 0 || s.faultmask != 0 || s.basepri != 0 {
        return Err(StartError::InterruptsMasked);
    }
    Ok(())
}

pub fn validate_irqs(
    s: Snapshot,
    implemented_bits: u8,
    irq_count: u16,
    irqs: &[IrqPriority],
) -> Result<(), StartError> {
    validate_boot_context(s)?;
    // The protected board policy uses only preemption priorities, no subpriority.
    if s.priority_group != 0 {
        return Err(StartError::InvalidPriorities);
    }
    validate_irq_list(implemented_bits, irq_count, irqs)
}

fn validate_irq_list(implemented_bits: u8, irq_count: u16, irqs: &[IrqPriority]) -> Result<(), StartError> {
    if !(3..=8).contains(&implemented_bits) || irq_count == 0 || irq_count > 496 {
        return Err(StartError::InvalidIrqConfiguration);
    }
    let unimplemented = ((1u16 << (8 - implemented_bits)) - 1) as u8;
    for (index, irq) in irqs.iter().enumerate() {
        if irq.number >= irq_count || irq.priority & unimplemented != 0
            || irqs[..index].iter().any(|previous| previous.number == irq.number)
        {
            return Err(StartError::InvalidIrqConfiguration);
        }
    }
    Ok(())
}

pub fn validate_configuration(mut s: Snapshot, tick: TickConfig) -> Result<(), StartError> {
    s.svc_priority = SVC_PRIORITY;
    s.systick_priority = 0xFE;
    s.pendsv_priority = 0xFF;
    s.systick_reload = tick.reload;
    validate(s, ClockStart::StartConfigured).map(|_| ())
}

pub fn validate(s: Snapshot, clock: ClockStart) -> Result<u8, StartError> {
    validate_boot_context(s)?;
    if s.priority_group > 7 {
        return Err(StartError::InvalidPriorities);
    }
    let group_mask = (0xFFu16 << (s.priority_group + 1)) as u8;
    let mask = (s.systick_priority & group_mask).min(s.pendsv_priority & group_mask);
    if mask == 0 || (s.svc_priority & group_mask) >= mask {
        return Err(StartError::InvalidPriorities);
    }
    if clock == ClockStart::StartConfigured {
        if s.systick_control & 3 != 0 {
            return Err(StartError::ClockAlreadyRunning);
        }
        if s.systick_reload == 0 || s.systick_reload > 0xFF_FFFF {
            return Err(StartError::InvalidReload);
        }
    }
    Ok(mask)
}

pub const fn svc_has_kernel_exclusion(phase:u8,exception:u32,group:u8,priority:u8,kernel_mask:u8)->bool {
    phase==3 && exception==11 && group==0 && kernel_mask==0x10 && priority==kernel_mask
}
