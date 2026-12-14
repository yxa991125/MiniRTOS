//! Armv7-M MPU hardware backend. No caller-supplied register values are accepted.
use core::sync::atomic::{AtomicBool, Ordering};
use cortexos_types::{
    domain::{CreateError, Region, TaskPrivilege},
    fault::Registers,
    mpu_region::{self, Access},
    policy::IsolationPolicy,
};

static AVAILABLE: AtomicBool = AtomicBool::new(false);
pub const FLASH: Region = Region {
    start: 0x0800_0000,
    size: 512 * 1024,
};
pub const USER_RAM: Region = Region {
    start: 0x2001_0000,
    size: 56 * 1024,
};

unsafe fn read(offset: usize) -> u32 {
    unsafe { ((0xE000_ED90 + offset) as *const u32).read_volatile() }
}
unsafe fn write(offset: usize, value: u32) {
    unsafe { ((0xE000_ED90 + offset) as *mut u32).write_volatile(value) }
}

pub fn available() -> bool {
    AVAILABLE.load(Ordering::Acquire)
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
        unsafe { core::arch::asm!("mrs {0}, ipsr", out(reg) exception, options(nostack)); }
        exception == 0 && cortex_m::register::control::read().npriv().is_unprivileged()
    }
}

#[inline]
pub fn validate_privilege(privilege: TaskPrivilege) -> Result<(), CreateError> {
    if let TaskPrivilege::Protected(domain) = privilege {
        if !available() || (domain.allows_fpu() && !cfg!(target_abi = "eabihf")) {
            return Err(CreateError::UnsupportedProtection);
        }
        if !domain.valid() || !USER_RAM.contains(domain.arena.start, domain.arena.size) {
            return Err(CreateError::InvalidMemory);
        }
    }
    Ok(())
}

pub fn fault_registers() -> Registers {
    let exception: u32;
    unsafe { core::arch::asm!("mrs {0}, ipsr", out(reg) exception, options(nostack)); }
    let read = |address: usize| unsafe { (address as *const u32).read_volatile() };
    Registers {
        exception,
        control: cortex_m::register::control::read().bits(),
        msp: cortex_m::register::msp::read(),
        psp: cortex_m::register::psp::read(),
        cfsr: read(0xE000_ED28), hfsr: read(0xE000_ED2C),
        mmfar: read(0xE000_ED34), bfar: read(0xE000_ED38),
    }
}

pub fn init() -> Result<(), CreateError> {
    if cortex_m::register::control::read()
        .npriv()
        .is_unprivileged()
    {
        return Err(CreateError::PermissionDenied);
    }
    let regions = unsafe { (read(0) >> 8) & 255 };
    if regions < 3 {
        return Err(CreateError::UnsupportedProtection);
    }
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
    AVAILABLE.store(true, Ordering::Release);
    unsafe {
        // Enable MemManage. Leave DMA and other bus masters outside this contract.
        let shcsr = 0xE000_ED24 as *mut u32;
        shcsr.write_volatile(shcsr.read_volatile() | 1 << 16);
    }
    activate(TaskPrivilege::Trusted);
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
    assert!(available(), "MPU not initialized");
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
        region(0, FLASH, Access::ReadExecute);
        if let TaskPrivilege::Protected(domain) = privilege {
            region(1, domain.arena, Access::ReadWrite);
            region(2, domain.guard(), Access::NoAccess);
            #[cfg(feature = "mpu-bench")]
            region(
                3,
                Region { start: 0x4000_0000, size: 1024 },
                Access::PrivRwUnprivRoDevice,
            );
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

#[cfg(feature = "mpu-bench")]
pub fn activate_production_3region(privilege: TaskPrivilege) {
    assert!(available(), "MPU not initialized");
    crate::critical::free(|_| unsafe {
        cortex_m::asm::dsb();
        write(4, 0);
        for index in 0..((read(0) >> 8) & 255) {
            write(8, index);
            write(16, 0);
        }
        region(0, FLASH, Access::ReadExecute);
        if let TaskPrivilege::Protected(domain) = privilege {
            region(1, domain.arena, Access::ReadWrite);
            region(2, domain.guard(), Access::NoAccess);
        }
        write(4, 5);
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
