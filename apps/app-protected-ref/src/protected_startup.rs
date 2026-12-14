//! Trusted startup shared by protected applications.
use crate::reference_boot as boot;
use crate::{bsp::current::BoardContext, kernel, log};

pub(crate) fn initialize() -> &'static kernel::InterruptPolicy {
    initialize_with(|_, _| {})
}

// Keep peripheral/board temporaries out of the later image-publication frame.
#[inline(never)]
pub fn initialize_with(
    setup: impl FnOnce(&mut BoardContext, &mut cortex_m::Peripherals),
) -> &'static kernel::InterruptPolicy {
    let mut cp = cortex_m::Peripherals::take().expect("core peripherals already taken");
    let mut board = BoardContext::take().expect("failed to initialize board");
    board.emit_boot_banner();
    setup(&mut board, &mut cp);
    let tick = kernel::TickConfig::for_frequency(board.sysclk_hz(), kernel::TICK_HZ)
        .expect("board clock cannot provide the configured tick frequency");
    kernel::configure_systick(&mut cp.SCB, &mut cp.SYST, tick)
        .expect("invalid pre-scheduler core configuration");
    log::init();
    kernel::init();
    kernel::set_reset_reason(board.reset_reason());
    board.interrupt_policy()
}

#[inline(never)]
pub fn run() -> ! {
    launch(initialize(), || {
        boot::register().expect("failed to register protected default app");
    })
}

#[inline(always)]
pub fn launch(policy: &'static kernel::InterruptPolicy, register: impl FnOnce()) -> ! {
    kernel::init_protection().expect("hardware MPU required");
    let prepared = kernel::prepare_start_with_interrupts(policy)
        .expect("invalid protected first-task configuration");
    register();
    // Registration starts the health watchdog; do not format or wait here.
    kernel::start_prepared(prepared)
}
