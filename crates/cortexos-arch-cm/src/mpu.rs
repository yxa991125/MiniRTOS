//! Armv7-M MPU hardware backend. No caller-supplied register values are accepted.
use core::mem::MaybeUninit;
use core::sync::atomic::{AtomicU8, Ordering};
use cortexos_types::{
    domain::{CreateError, MemoryTopology, Region, TaskPrivilege},
    fault::Registers,
    mpu_region::{self, Access},
    policy::IsolationPolicy,
};

const UNINITIALIZED: u8 = 0;
const INITIALIZING: u8 = 1;
const AVAILABLE: u8 = 2;
static STATE: AtomicU8 = AtomicU8::new(UNINITIALIZED);
static mut TOPOLOGY: MaybeUninit<MemoryTopology> = MaybeUninit::uninit();

unsafe fn read(offset: usize) -> u32 {
    unsafe { ((0xE000_ED90 + offset) as *const u32).read_volatile() }
}
unsafe fn write(offset: usize, value: u32) {
    unsafe { ((0xE000_ED90 + offset) as *mut u32).write_volatile(value) }
}

pub fn available() -> bool {
    STATE.load(Ordering::Acquire) == AVAILABLE
}

#[inline]
fn installed() -> Option<&'static MemoryTopology> {
    if !available() {
        return None;
    }
    // Acquire observes the one-time publication. No writer can claim it again.
    Some(unsafe { (*(&raw const TOPOLOGY)).assume_init_ref() })
}

pub fn topology() -> Option<MemoryTopology> {
    installed().copied()
}

pub fn flash() -> Region {
    installed().expect("MPU not initialized").flash
}

pub fn user_ram() -> Region {
    installed().expect("MPU not initialized").user_ram
}

pub struct StaticMpuPolicy;

impl IsolationPolicy for StaticMpuPolicy {
    const HARDWARE_ISOLATION: bool = true;

    #[inline(always)]
    fn validate_privilege(privilege: TaskPrivilege) -> Result<(), CreateError> {
        validate_privilege(privilege)
    }

    #[inline(always)]
    fn activate(privilege: TaskPrivilege) {
        activate(privilege);
    }

    #[inline(always)]
    fn is_unprivileged_thread() -> bool {
        let exception: u32;
        unsafe {
            core::arch::asm!("mrs {0}, ipsr", out(reg) exception, options(nostack));
        }
        exception == 0
            && cortex_m::register::control::read()
                .npriv()
                .is_unprivileged()
    }
}

#[inline]
pub fn validate_privilege(privilege: TaskPrivilege) -> Result<(), CreateError> {
    if let TaskPrivilege::Protected(domain) = privilege {
        let map = installed().ok_or(CreateError::UnsupportedProtection)?;
        if domain.allows_fpu() && !cfg!(target_abi = "eabihf") {
            return Err(CreateError::UnsupportedProtection);
        }
        if !domain.valid() || !map.user_ram.contains(domain.arena.start, domain.arena.size) {
            return Err(CreateError::InvalidMemory);
        }
    }
    Ok(())
}

pub fn fault_registers() -> Registers {
    let exception: u32;
    unsafe {
        core::arch::asm!("mrs {0}, ipsr", out(reg) exception, options(nostack));
    }
    let read = |address: usize| unsafe { (address as *const u32).read_volatile() };
    Registers {
        exception,
        control: cortex_m::register::control::read().bits(),
        msp: cortex_m::register::msp::read(),
        psp: cortex_m::register::psp::read(),
        cfsr: read(0xE000_ED28),
        hfsr: read(0xE000_ED2C),
        mmfar: read(0xE000_ED34),
        bfar: read(0xE000_ED38),
    }
}

pub fn init(topology: MemoryTopology) -> Result<(), CreateError> {
    if cortex_m::register::control::read()
        .npriv()
        .is_unprivileged()
    {
        return Err(CreateError::PermissionDenied);
    }
    if !topology.valid() {
        return Err(CreateError::InvalidMemory);
    }
    let regions = unsafe { (read(0) >> 8) & 255 };
    if regions < 3 + u32::from(topology.extra_ro_device.is_some()) {
        return Err(CreateError::UnsupportedProtection);
    }
    STATE
        .compare_exchange(
            UNINITIALIZED,
            INITIALIZING,
            Ordering::Relaxed,
            Ordering::Relaxed,
        )
        .map_err(|_| CreateError::PermissionDenied)?;
    // Exclusive initialization, before any reader can see AVAILABLE.
    unsafe { (&raw mut TOPOLOGY).write(MaybeUninit::new(topology)) };
    #[cfg(target_abi = "eabihf")]
    unsafe {
        let cpacr = 0xE000_ED88 as *mut u32;
        cpacr.write_volatile(cpacr.read_volatile() | (0xF << 20));
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
        // Eager FP stacking: a later MPU installation must not invalidate a
        // deferred hardware write to the outgoing task's floating-point frame.
        let fpccr = 0xE000_EF34 as *mut u32;
        fpccr.write_volatile((fpccr.read_volatile() | (1 << 31)) & !(1 << 30));
        (0xE000_EF3C as *mut u32).write_volatile(0); // Fixed FPDSCR defaults.
    }
    unsafe {
        // Enable MemManage. Leave DMA and other bus masters outside this contract.
        let shcsr = 0xE000_ED24 as *mut u32;
        shcsr.write_volatile(shcsr.read_volatile() | 1 << 16);
    }
    install(TaskPrivilege::Trusted, topology.flash, None);
    STATE.store(AVAILABLE, Ordering::Release);
    Ok(())
}

unsafe fn region(index: u32, memory: Region, access: Access) {
    let (base, attributes) = mpu_region::encode(
        memory.start.try_into().unwrap(),
        memory.size.try_into().unwrap(),
        access,
    )
    .unwrap();
    unsafe {
        write(8, index);
        write(12, base);
        write(16, attributes);
    }
}

pub fn activate(privilege: TaskPrivilege) {
    let map = installed().expect("MPU not initialized");
    install(privilege, map.flash, map.extra_ro_device);
}

#[cfg(feature = "mpu-bench")]
pub fn activate_production_3region(privilege: TaskPrivilege) {
    install(privilege, flash(), None);
}

fn install(privilege: TaskPrivilege, flash: Region, extra_ro_device: Option<Region>) {
    // The priority-zero capture ISR uses only private atomics/peripheral I/O;
    // it cannot observe MPU policy or execute unprivileged code mid-install.
    crate::critical::free(|_| unsafe {
        cortex_m::asm::dsb();
        write(4, 0);
        for index in 0..((read(0) >> 8) & 255) {
            write(8, index);
            write(16, 0);
        }
        // Normal non-cacheable memory. Flash is shared RO+X, data RW+XN.
        region(0, flash, Access::ReadExecute);
        if let TaskPrivilege::Protected(domain) = privilege {
            region(1, domain.arena, Access::ReadWrite);
            region(2, domain.guard(), Access::NoAccess);
            if let Some(dev) = extra_ro_device {
                region(3, dev, Access::PrivRwUnprivRoDevice);
            }
        }
        write(4, 5); // ENABLE | PRIVDEFENA; background access is privileged only.
        #[cfg(target_abi = "eabihf")]
        {
            let access = match privilege {
                TaskPrivilege::Protected(domain) if !domain.allows_fpu() => 0x5,
                _ => 0xF,
            };
            let cpacr = 0xE000_ED88 as *mut u32;
            cpacr.write_volatile((cpacr.read_volatile() & !(0xF << 20)) | (access << 20));
        }
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
    });
}
