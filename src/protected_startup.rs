//! Trusted protected-APP startup. The normal firmware selection remains gated.
use crate::{bsp::current::BoardContext, kernel, log};
#[cfg(not(feature = "mpu-reference"))]
use crate::protected_boot;
#[cfg(all(feature = "mpu-reference", not(feature = "mpu-queue-cost"), not(feature = "mpu-bench")))]
use crate::reference_boot as protected_boot;
#[cfg(feature = "mpu-queue-cost")]
use crate::queue_cost_fixture as protected_boot;
#[cfg(feature = "mpu-bench")]
use crate::protected_bench as protected_boot;

// Keep peripheral/board temporaries out of the later image-publication frame.
#[inline(never)]
pub(crate) fn initialize() -> &'static kernel::InterruptPolicy {
    let mut cp = cortex_m::Peripherals::take().expect("core peripherals already taken");
    #[allow(unused_mut)]
    let mut board = BoardContext::take().expect("failed to initialize board");
    board.emit_boot_banner();
    #[cfg(feature = "mpu-timing")]
    board.init_timing(&mut cp.DCB, &mut cp.DWT);
    #[cfg(feature = "mpu-bench")]
    board.init_mpu_bench(&mut cp.DCB, &mut cp.DWT);
    #[cfg(feature = "mpu-rx-latency")]
    cortexos_timing_runtime::rx_latency::initialize(&mut cp.DCB, &mut cp.DWT, board.sysclk_hz());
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
pub(crate) fn run() -> ! {
    let policy = initialize();
    kernel::init_protection().expect("hardware MPU required");
    let prepared = kernel::prepare_start_with_interrupts(policy)
        .expect("invalid protected first-task configuration");
    #[cfg(feature = "mpu-lse-prepared")]
    kernel::timing_capture_start();
    #[cfg(feature="mpu-timing")]
    kernel::timing_begin();
    protected_boot::register().expect("failed to register protected default app");
    // Registration starts the health watchdog; do not format or wait here.
    kernel::start_prepared(prepared)
}
