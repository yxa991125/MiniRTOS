//! Trusted startup shared by protected applications.
use crate::reference_boot as boot;
use crate::{bsp::current::BoardContext, kernel, log};
use cortexos_types::domain::MemoryTopology;

pub type Startup = (&'static kernel::InterruptPolicy, MemoryTopology);

pub(crate) fn initialize() -> Startup {
    initialize_with(|board, _| board.memory_topology())
}

// Keep peripheral/board temporaries out of the later image-publication frame.
#[inline(never)]
pub fn initialize_with(
    setup: impl FnOnce(&mut BoardContext, &mut cortex_m::Peripherals) -> MemoryTopology,
) -> Startup {
    let mut cp = cortex_m::Peripherals::take().expect("core peripherals already taken");
    let mut board = BoardContext::take().expect("failed to initialize board");
    board.emit_boot_banner();
    let topology = setup(&mut board, &mut cp);
    // The optional device is a board capability, not linker-managed memory.
    let memory = MemoryTopology {
        extra_ro_device: None,
        ..topology
    };
    assert!(
        memory == kernel::linked_topology(),
        "board/linker memory mismatch"
    );
    let tick = kernel::TickConfig::for_frequency(board.sysclk_hz(), kernel::TICK_HZ)
        .expect("board clock cannot provide the configured tick frequency");
    kernel::configure_systick(&mut cp.SCB, &mut cp.SYST, tick)
        .expect("invalid pre-scheduler core configuration");
    log::init();
    kernel::init();
    kernel::set_reset_reason(board.reset_reason());
    (board.interrupt_policy(), topology)
}

#[inline(never)]
pub fn run() -> ! {
    launch(initialize(), || {
        boot::register().expect("failed to register protected default app");
    })
}

// Called with the validated image plan, before publication starts the watchdog.
#[cfg(feature = "p4-mpu-audit")]
#[inline(never)]
pub(crate) fn audit<const N: usize>(pids: &[usize; N], images: &[kernel::BootImage; N]) {
    use core::fmt::{self, Write};
    use kernel::TaskPrivilege;

    struct BootUart;
    impl Write for BootUart {
        fn write_str(&mut self, text: &str) -> fmt::Result {
            crate::bsp::uart::boot_write_bytes(text.as_bytes());
            Ok(())
        }
    }

    for (&pid, image) in pids.iter().zip(images) {
        let domain = image.domain();
        let arena = domain.arena;
        let guard = domain.guard();
        kernel::activate(TaskPrivilege::Protected(domain));
        for rnr in 0..8u32 {
            // Privileged boot owns the MPU selector until the scheduler starts.
            let (ctrl, rbar, rasr) = unsafe {
                let ctrl = (0xE000_ED94 as *const u32).read_volatile();
                (0xE000_ED98 as *mut u32).write_volatile(rnr);
                let rbar = (0xE000_ED9C as *const u32).read_volatile();
                let rasr = (0xE000_EDA0 as *const u32).read_volatile();
                (ctrl, rbar, rasr)
            };
            write!(BootUart,
                "mpu_audit: pid={pid} arena={:#x}:{:#x} guard={:#x}:{:#x} ctrl={ctrl:#x} rnr={rnr} rbar={rbar:#x} rasr={rasr:#x}\r\n",
                arena.start, arena.size, guard.start, guard.size,
            ).expect("MPU audit UART");
        }
    }
    kernel::activate(TaskPrivilege::Trusted);
}

#[inline(always)]
pub fn launch((policy, topology): Startup, register: impl FnOnce()) -> ! {
    kernel::init_protection(topology).expect("hardware MPU required");
    let prepared = kernel::prepare_start_with_interrupts(policy)
        .expect("invalid protected first-task configuration");
    register();
    // Registration starts the health watchdog; do not format or wait here.
    kernel::start_prepared(prepared)
}
