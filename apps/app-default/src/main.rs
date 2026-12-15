#![no_std]
#![no_main]

const _: () = assert!(!cortexos_core::FIXTURES_ENABLED, "kernel fixtures forbidden in firmware");
const _: () = assert!(!cortexos_isolation::FIXTURES_ENABLED, "isolation fixtures forbidden in firmware");
const _: () = assert!(!cortexos_services::FIXTURES_ENABLED, "service fixtures forbidden in firmware");

#[cfg(context_native_irq)]
compile_error!("native IRQ stimulus must never be enabled in product firmware");
use cortex_m_rt::entry;
use panic_halt as _;

#[used]
#[unsafe(no_mangle)]
#[unsafe(link_section = ".cortexos.identity")]
static CORTEXOS_FIRMWARE_IDENTITY: [u8; 32] =
    *include_bytes!(concat!(env!("OUT_DIR"), "/firmware_identity.bin"));

use cortexos_bsp as bsp;
use cortexos_bsp::platform;
use cortexos_core::timer;
#[path = "../../shared/kernel.rs"]
pub mod kernel;
#[path = "../../shared/log.rs"]
pub mod log;
#[path = "../../shared/monitor.rs"]
pub mod monitor;
#[path = "../../shared/task.rs"]
pub mod task;
use cortexos_core::{ipc, sync};
use cortexos_bsp::device;
mod app;
#[path = "../../app-protected-ref/src/app_protocol.rs"]
pub mod app_protocol;

#[repr(align(8))]
struct AlignedStack<const N: usize>([u32; N]);

const STACK_UART_RX_WORDS: usize = 512;
const STACK_APP_CMD_WORDS: usize = 768;
const STACK_UART_TX_WORDS: usize = 384;
#[cfg(any(feature = "f411", feature = "f303"))]
const STACK_HEALTH_WORDS: usize = 384;
#[cfg(feature = "f407")]
const STACK_HEALTH_WORDS: usize = 768;
static mut STACK_UART_RX: AlignedStack<STACK_UART_RX_WORDS> =
    AlignedStack([0; STACK_UART_RX_WORDS]);
static mut STACK_APP_CMD: AlignedStack<STACK_APP_CMD_WORDS> =
    AlignedStack([0; STACK_APP_CMD_WORDS]);
static mut STACK_UART_TX: AlignedStack<STACK_UART_TX_WORDS> =
    AlignedStack([0; STACK_UART_TX_WORDS]);
static mut STACK_HEALTH: AlignedStack<STACK_HEALTH_WORDS> = AlignedStack([0; STACK_HEALTH_WORDS]);

#[entry]
fn main() -> ! {
    let mut cp = cortex_m::Peripherals::take().unwrap();
    let board = bsp::current::BoardContext::take().expect("failed to initialize board");
    board.emit_boot_banner();

    let sysclk_hz = board.sysclk_hz();
    let tick = kernel::TickConfig::for_frequency(sysclk_hz, timer::systick::TICK_HZ)
        .expect("board clock cannot provide the configured tick frequency");
    kernel::configure_systick(&mut cp.SCB, &mut cp.SYST, tick)
        .expect("invalid pre-scheduler core configuration");

    log::init();
    cp.SYST.enable_interrupt();
    cp.SYST.enable_counter();

    kernel::init();
    kernel::set_reset_reason(board.reset_reason());


    let (rx_stack, cmd_stack, tx_stack, health_stack) = unsafe {
        let rx_ptr = core::ptr::addr_of_mut!(STACK_UART_RX.0) as *mut u32;
        let cmd_ptr = core::ptr::addr_of_mut!(STACK_APP_CMD.0) as *mut u32;
        let tx_ptr = core::ptr::addr_of_mut!(STACK_UART_TX.0) as *mut u32;
        let health_ptr = core::ptr::addr_of_mut!(STACK_HEALTH.0) as *mut u32;

        (
            core::slice::from_raw_parts_mut(rx_ptr, STACK_UART_RX_WORDS),
            core::slice::from_raw_parts_mut(cmd_ptr, STACK_APP_CMD_WORDS),
            core::slice::from_raw_parts_mut(tx_ptr, STACK_UART_TX_WORDS),
            core::slice::from_raw_parts_mut(health_ptr, STACK_HEALTH_WORDS),
        )
    };

    let [rx_pid, cmd_pid, tx_pid, health_pid] =
        app::register_default_app(app::DefaultAppStacks {
            rx: rx_stack,
            cmd: cmd_stack,
            tx: tx_stack,
            health: health_stack,
        })
        .expect("failed to register default app")
        .as_array();

    log::with_logger(|tx| {
        use core::fmt::Write;
        let _ = writeln!(
            tx,
            "app tasks created: rx={} cmd={} tx={} health={}, start_first_task()",
            rx_pid, cmd_pid, tx_pid, health_pid
        );
    });

    #[cfg(not(debug_assertions))]
    {
        // Start watchdog after app tasks are registered.
        assert!(kernel::enable_watchdog(1_500));
    }
    kernel::start()
}
