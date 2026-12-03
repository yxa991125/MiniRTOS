//! Armv7-M first-task handoff. No runtime callback or task-side entry point.
#[path = "startup_config.rs"]
mod config;
pub(crate) use config::{ClockStart, InterruptPolicy, IrqPriority, StartError, TickConfig};
use core::marker::PhantomData;
use core::sync::atomic::{AtomicBool, AtomicU8, Ordering};

// 0: idle, 1: prepared, 2: committed to first SVC, 3: validated first SVC.
static PHASE: AtomicU8 = AtomicU8::new(0);
static START_CLOCK: AtomicBool = AtomicBool::new(false);
static BOOT_MASK: AtomicU8 = AtomicU8::new(0);

#[must_use]
pub(crate) struct Prepared {
    config: config::PreparedConfig,
    interrupt_policy: Option<&'static InterruptPolicy>,
    boot_thread: PhantomData<*mut ()>,
}

fn context() -> (u32, u32) {
    let (exception, control): (u32, u32);
    unsafe {
        core::arch::asm!("mrs {0}, ipsr", "mrs {1}, control", out(reg) exception, out(reg) control, options(nostack));
    }
    (exception, control)
}
fn basepri() -> u32 {
    let value: u32;
    unsafe {
        core::arch::asm!("mrs {0}, basepri", out(reg) value, options(nostack));
    }
    value
}
unsafe fn read(address: usize) -> u32 {
    unsafe { (address as *const u32).read_volatile() }
}
fn set_mask(mask: u8) {
    unsafe {
        core::arch::asm!("msr basepri, {0}", in(reg) mask as u32, options(nostack));
    }
    cortex_m::asm::dsb();
    cortex_m::asm::isb();
}

fn snapshot(clock: ClockStart) -> Result<config::Snapshot, StartError> {
    let (exception, control) = context();
    // Check context before touching privileged registers or kernel state.
    if exception != 0 || control & 3 != 0 {
        return Err(StartError::WrongContext);
    }
    if PHASE.load(Ordering::Acquire) != 0 {
        return Err(StartError::AlreadyPrepared);
    }
    Ok(read_state(exception, control, clock))
}

// Caller has already established privileged Thread/MSP context.
fn read_state(exception: u32, control: u32, clock: ClockStart) -> config::Snapshot {
    let (primask, faultmask): (u32, u32);
    unsafe {
        core::arch::asm!("mrs {0}, primask", "mrs {1}, faultmask", out(reg) primask, out(reg) faultmask, options(nostack));
    }
    let (systick_control, systick_reload) = if clock == ClockStart::StartConfigured {
        unsafe { (read(0xE000_E010), read(0xE000_E014)) }
    } else {
        (0, 0)
    };
    unsafe {
        config::Snapshot {
            exception,
            control,
            primask,
            faultmask,
            basepri: basepri(),
            priority_group: ((read(0xE000_ED0C) >> 8) & 7) as u8,
            svc_priority: (0xE000_ED1F as *const u8).read_volatile(),
            systick_priority: (0xE000_ED23 as *const u8).read_volatile(),
            pendsv_priority: (0xE000_ED22 as *const u8).read_volatile(),
            systick_control,
            systick_reload,
        }
    }
}

/// Trusted boot only; all listed IRQs must still be disabled and inactive.
pub(crate) fn configure_irqs(
    implemented_bits: u8,
    irqs: &[IrqPriority],
) -> Result<(), StartError> {
    let s = snapshot(ClockStart::Unchanged)?;
    let count = unsafe { ((read(0xE000_E004) & 15) + 1) * 32 }.min(496) as u16;
    config::validate_irqs(s, implemented_bits, count, irqs)?;
    cortex_m::interrupt::free(|_| {
        for irq in irqs {
            let offset = (irq.number as usize / 32) * 4;
            let bit = 1 << (irq.number % 32);
            if unsafe { (read(0xE000_E100 + offset) | read(0xE000_E300 + offset)) & bit } != 0 {
                return Err(StartError::InterruptAlreadyEnabled);
            }
        }
        for irq in irqs {
            unsafe { (0xE000_E400 as *mut u8).add(irq.number as usize).write_volatile(irq.priority) };
        }
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
        // A wrong hardware/PAC contract is fatal, not a recoverable partial install.
        for irq in irqs {
            assert_eq!(unsafe { (0xE000_E400 as *const u8).add(irq.number as usize).read_volatile() }, irq.priority);
        }
        Ok(())
    })
}

/// Trusted pre-scheduler configuration. All recoverable checks precede writes.
pub(crate) fn configure_systick(
    scb: &mut cortex_m::peripheral::SCB,
    syst: &mut cortex_m::peripheral::SYST,
    tick: TickConfig,
) -> Result<(), StartError> {
    let s = snapshot(ClockStart::StartConfigured)?;
    config::validate_configuration(s, tick)?;
    unsafe {
        use cortex_m::peripheral::scb::SystemHandler;
        scb.set_priority(SystemHandler::SVCall, config::SVC_PRIORITY);
        scb.set_priority(SystemHandler::PendSV, 0xFF);
        scb.set_priority(SystemHandler::SysTick, 0xFE);
        let shcsr = 0xE000_ED24 as *mut u32;
        shcsr.write_volatile(shcsr.read_volatile() | (7 << 16));
    }
    syst.set_clock_source(cortex_m::peripheral::syst::SystClkSource::Core);
    syst.set_reload(tick.reload());
    syst.clear_current();
    cortex_m::asm::dsb();
    cortex_m::asm::isb();
    // No counter/interrupt enable or ICSR write: first SVC owns the clock handoff.
    Ok(())
}

pub(crate) fn prepare(clock: ClockStart) -> Result<Prepared, StartError> {
    prepare_checked(clock, None)
}

pub(crate) fn prepare_with_interrupts(policy: &'static InterruptPolicy) -> Result<Prepared, StartError> {
    prepare_checked(ClockStart::StartConfigured, Some(policy))
}

fn check_interrupt_policy(policy: InterruptPolicy) -> Result<(), StartError> {
    let count = unsafe { ((read(0xE000_E004) & 15) + 1) * 32 }.min(496) as u16;
    let state = unsafe {
        config::InterruptState {
            priority_group: ((read(0xE000_ED0C) >> 8) & 7) as u8,
            svc_priority: (0xE000_ED1F as *const u8).read_volatile(),
            systick_priority: (0xE000_ED23 as *const u8).read_volatile(),
            pendsv_priority: (0xE000_ED22 as *const u8).read_volatile(),
            fault_priorities: [
                (0xE000_ED18 as *const u8).read_volatile(),
                (0xE000_ED19 as *const u8).read_volatile(),
                (0xE000_ED1A as *const u8).read_volatile(),
            ],
            debug_priority: (0xE000_ED20 as *const u8).read_volatile(),
            shcsr: read(0xE000_ED24),
            ccr: read(0xE000_ED14),
            demcr: read(0xE000_EDFC),
        }
    };
    policy.validate(count, state)?;
    for bank in 0..count.div_ceil(32) {
        let offset = bank as usize * 4;
        policy.validate_bank(count, bank, unsafe { read(0xE000_E100 + offset) }, unsafe { read(0xE000_E300 + offset) })?;
    }
    for irq in policy.irqs {
        if unsafe { (0xE000_E400 as *const u8).add(irq.number as usize).read_volatile() } != irq.priority {
            return Err(StartError::InvalidPriorities);
        }
    }
    Ok(())
}

fn prepare_checked(clock: ClockStart, interrupt_policy: Option<&'static InterruptPolicy>) -> Result<Prepared, StartError> {
    let s = snapshot(clock)?;
    let config = config::PreparedConfig::capture(s, clock)?;
    cortex_m::interrupt::free(|_| {
        if let Some(policy) = interrupt_policy { check_interrupt_policy(*policy)?; }
        PHASE
            .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| StartError::AlreadyPrepared)?;
        set_mask(config.mask());
        Ok::<(), StartError>(())
    })?;
    Ok(Prepared {
        config,
        interrupt_policy,
        boot_thread: PhantomData,
    })
}

impl Prepared {
    pub(crate) fn check_interrupts(&self) -> Result<(), StartError> {
        let Some(policy) = self.interrupt_policy else { return Ok(()) };
        let (exception, control) = context();
        if exception != 0 || control & 3 != 0 { return Err(StartError::WrongContext); }
        if PHASE.load(Ordering::Acquire) != 1 { return Err(StartError::AlreadyPrepared); }
        // Also allow a caller-owned PRIMASK critical section for this read-only check.
        let faultmask: u32;
        unsafe { core::arch::asm!("mrs {0}, faultmask", out(reg) faultmask, options(nostack)); }
        if faultmask != 0 || basepri() != self.config.mask() as u32 { return Err(StartError::InterruptsMasked); }
        cortex_m::interrupt::free(|_| check_interrupt_policy(*policy))
    }

    fn commit_context(&self) -> Result<(u32, u32, u32), StartError> {
        let (exception, control) = context();
        if exception != 0 || control & 3 != 0 { return Err(StartError::WrongContext); }
        let primask: u32;
        unsafe { core::arch::asm!("mrs {0}, primask", out(reg) primask, options(nostack)); }
        Ok((exception, control, primask))
    }

    fn validate_commit(&self, context: (u32, u32, u32)) -> Result<(), StartError> {
        if PHASE.load(Ordering::Acquire) != 1 { return Err(StartError::AlreadyPrepared); }
        let mut s = read_state(context.0, context.1, self.config.clock());
        // Validate the caller's mask, not the PRIMASK imposed by our own check.
        s.primask = context.2;
        self.config.validate_commit(s)?;
        if let Some(policy) = self.interrupt_policy { check_interrupt_policy(*policy)?; }
        Ok(())
    }

    /// Read-only final-start preflight, unlike check_interrupts this requires SVC unmasked.
    pub(crate) fn check_commit(&self) -> Result<(), StartError> {
        let context = self.commit_context()?;
        cortex_m::interrupt::free(|_| self.validate_commit(context))
    }

    pub(crate) fn arm(self) {
        let context = self.commit_context().expect("invalid startup commit context");
        cortex_m::interrupt::free(|_| {
            self.validate_commit(context).expect("startup state changed after preparation");
            BOOT_MASK.store(self.config.mask(), Ordering::Relaxed);
            START_CLOCK.store(self.config.clock() == ClockStart::StartConfigured, Ordering::Relaxed);
            PHASE.store(2, Ordering::Release);
        });
        core::mem::forget(self);
    }
}
impl Drop for Prepared {
    fn drop(&mut self) {
        assert_eq!(context().0, 0);
        assert_eq!(context().1 & 3, 0);
        assert_eq!(basepri(), self.config.mask() as u32);
        // An aborted boot cannot unmask PendSV onto an uninitialized PSP.
        assert_eq!(unsafe { read(0xE000_ED04) } & (1 << 28), 0);
        assert_eq!(PHASE.swap(0, Ordering::AcqRel), 1);
        set_mask(0);
    }
}

// Called only after the scheduler's one-shot bootstrap validation. SysTick and
// PendSV remain masked until boot.S has installed the initial PSP/CONTROL.
pub(crate) fn on_bootstrap_svc() {
    assert_eq!(context().0, 11);
    assert_eq!(basepri(), BOOT_MASK.load(Ordering::Acquire) as u32);
    assert_eq!(PHASE.swap(3, Ordering::AcqRel), 2);
    if START_CLOCK.swap(false, Ordering::AcqRel) {
        unsafe {
            (0xE000_E018 as *mut u32).write_volatile(0);
            let source = read(0xE000_E010) & 4;
            (0xE000_E010 as *mut u32).write_volatile(source | 3);
        }
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
    }
}

pub(crate) fn completed() -> bool {
    PHASE.load(Ordering::Acquire) == 3
}

#[cfg(feature="mpu-svc-envelope")]
pub(crate) fn svc_kernel_exclusion()->bool {
    let (exception,_)=context();
    if exception!=11 {return false}
    let phase=PHASE.load(Ordering::Acquire);
    if phase!=3 {return false}
    let (group,priority)=unsafe {
        (((read(0xE000_ED0C)>>8)&7) as u8,(0xE000_ED1F as *const u8).read_volatile())
    };
    config::svc_has_kernel_exclusion(phase,exception,group,priority,config::SVC_PRIORITY)
}
