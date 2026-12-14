//! Armv7-M MPU hardware backend. No caller-supplied register values are accepted.
use core::mem::MaybeUninit;
use core::sync::atomic::{AtomicU8, Ordering};
use cortexos_types::{
    domain::{CreateError, Domain, MemoryTopology, Region, TaskPrivilege},
    fault::Registers,
    mpu_region::{self, Access},
    policy::IsolationPolicy,
};

const UNINITIALIZED: u8 = 0;
const INITIALIZING: u8 = 1;
const AVAILABLE: u8 = 2;
static STATE: AtomicU8 = AtomicU8::new(UNINITIALIZED);
static mut TOPOLOGY: MaybeUninit<Installed> = MaybeUninit::uninit();

struct Installed {
    map: MemoryTopology,
    flash: Words,
    // None only on a three-slot MPU. Otherwise always overwrite slot 3.
    device: Option<Words>,
}

#[derive(Clone, Copy)]
struct Words {
    rbar: u32,
    rasr: u32,
}

impl Words {
    // RBAR.VALID selects the slot without a separate RNR write.
    const fn new(slot: u32, base: u32, rasr: u32) -> Self {
        Self {
            rbar: base | (1 << 4) | slot,
            rasr,
        }
    }

    fn encode(slot: u32, region: Region, access: Access) -> Self {
        let (base, rasr) = mpu_region::encode(region.start as u32, region.size as u32, access)
            .expect("validated MPU region");
        Self::new(slot, base, rasr)
    }

    unsafe fn install(self) {
        unsafe {
            write(12, self.rbar);
            write(16, self.rasr);
        }
    }
}

// Bases are already aligned RBAR addresses. Pre-encode all possible arena
// attributes in flash rather than duplicating descriptors in every TCB.
const ARENA_RASR: [u32; 32] = {
    let mut table = [0; 32];
    let mut i = 5;
    while i < table.len() {
        table[i] = mpu_region::encode(0, 1 << i, Access::ReadWrite).unwrap().1;
        i += 1;
    }
    table
};
const GUARD_RASR: u32 = mpu_region::encode(0, Domain::GUARD_BYTES as u32, Access::NoAccess)
    .unwrap()
    .1;
const DEVICE_OFF: Words = Words::new(3, 0, 0);

#[inline]
fn domain_words(domain: Domain) -> (Words, Words) {
    let arena = domain.arena;
    let guard = domain.guard();
    // Keep geometry checks even for privileged standalone benchmark calls.
    assert!(arena.valid() && guard.valid());
    (
        Words::new(
            1,
            arena.start as u32,
            ARENA_RASR[arena.size.trailing_zeros() as usize],
        ),
        Words::new(2, guard.start as u32, GUARD_RASR),
    )
}

unsafe fn write(offset: usize, value: u32) {
    unsafe { ((0xE000_ED90 + offset) as *mut u32).write_volatile(value) }
}

pub fn available() -> bool {
    STATE.load(Ordering::Acquire) == AVAILABLE
}

#[inline]
fn installed() -> Option<&'static Installed> {
    if !available() {
        return None;
    }
    // Acquire observes the one-time publication. No writer can claim it again.
    Some(unsafe { (*(&raw const TOPOLOGY)).assume_init_ref() })
}

pub fn topology() -> Option<MemoryTopology> {
    installed().map(|state| state.map)
}

pub fn flash() -> Region {
    installed().expect("MPU not initialized").map.flash
}

pub fn user_ram() -> Region {
    installed().expect("MPU not initialized").map.user_ram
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
        let map = &installed().ok_or(CreateError::UnsupportedProtection)?.map;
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
    // MPU_TYPE.DREGION is needed only during privileged initialization.
    let regions = unsafe { ((0xE000_ED90 as *const u32).read_volatile() >> 8) & 255 };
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
    let state = Installed {
        map: topology,
        flash: Words::encode(0, topology.flash, Access::ReadExecute),
        device: (regions > 3).then(|| {
            topology.extra_ro_device.map_or(DEVICE_OFF, |dev| {
                Words::encode(3, dev, Access::PrivRwUnprivRoDevice)
            })
        }),
    };
    unsafe {
        #[cfg(target_abi = "eabihf")]
        {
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
        // Enable MemManage. Leave DMA and other bus masters outside this contract.
        let shcsr = 0xE000_ED24 as *mut u32;
        shcsr.write_volatile(shcsr.read_volatile() | 1 << 16);
    }
    // Retire bootloader state once. Slot 0 is immutable; slots above 3
    // remain disabled for the lifetime of this topology.
    crate::critical::free(|_| unsafe {
        cortex_m::asm::dsb();
        write(4, 0);
        for index in 0..regions {
            write(8, index);
            write(16, 0);
        }
        state.flash.install();
        enable(TaskPrivilege::Trusted);
    });
    // Exclusive initialization, before any reader can see AVAILABLE.
    unsafe { (&raw mut TOPOLOGY).write(MaybeUninit::new(state)) };
    STATE.store(AVAILABLE, Ordering::Release);
    Ok(())
}

pub fn activate(privilege: TaskPrivilege) {
    install(privilege, installed().expect("MPU not initialized").device);
}

#[cfg(feature = "mpu-bench")]
pub fn activate_production_3region(privilege: TaskPrivilege) {
    let state = installed().expect("MPU not initialized");
    install(privilege, state.device.map(|_| DEVICE_OFF));
}

#[inline(never)]
fn install(privilege: TaskPrivilege, device: Option<Words>) {
    let (arena, guard, device) = match privilege {
        TaskPrivilege::Trusted => (
            Words::new(1, 0, 0),
            Words::new(2, 0, 0),
            device.map(|_| DEVICE_OFF),
        ),
        TaskPrivilege::Protected(domain) => {
            let (arena, guard) = domain_words(domain);
            (arena, guard, device)
        }
    };
    // The priority-zero capture ISR uses only private atomics/peripheral I/O;
    // it cannot observe MPU policy or execute unprivileged code mid-install.
    crate::critical::free(|_| unsafe {
        cortex_m::asm::dsb();
        write(4, 0);
        arena.install();
        guard.install();
        if let Some(device) = device {
            device.install();
        }
        enable(privilege);
    });
}

#[inline(always)]
unsafe fn enable(privilege: TaskPrivilege) {
    unsafe {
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
    }
}
