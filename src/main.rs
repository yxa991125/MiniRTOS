#![no_std]
#![no_main] #[cfg(context_native_irq)] compile_error!("native IRQ stimulus must never be enabled in product firmware");
#[cfg(cortexos_timing_fixture)]
compile_error!("test timing I/O must never be enabled in product firmware");
#[cfg(any(feature="mpu-timing", feature="mpu-rx-latency"))]
const _: () = assert!(!cortexos_timing_runtime::TEST_IO, "test timing backend in product firmware");

#[cfg(all(feature = "mpu-timing", any(
    not(feature = "board-f411-nucleo"), feature = "mpu-probe", feature = "mpu-layout",
    feature = "bench", feature = "uart-probe"
)))]
compile_error!("mpu-timing requires the F411 protected APP without another firmware mode");

#[cfg(all(
    feature = "mpu",
    not(any(feature = "mpu-probe", feature = "mpu-layout")),
    not(feature = "board-f411-nucleo")
))]
compile_error!(
    "The experimental protected default APP currently requires board-f411-nucleo"
);
#[cfg(all(feature = "mpu-probe", not(feature = "board-f411-nucleo")))]
compile_error!("mpu-probe product layout is currently verified for F411 only");
#[cfg(all(feature = "mpu-probe", any(feature = "bench", feature = "uart-probe")))]
compile_error!("mpu-probe cannot be combined with bench or uart-probe");
#[cfg(all(feature = "mpu-layout", not(feature = "board-f411-nucleo")))]
compile_error!("mpu-layout is a F411 link-only audit configuration");
#[cfg(all(feature = "mpu-layout", any(feature = "mpu-probe", feature = "bench", feature = "uart-probe")))]
compile_error!("mpu-layout cannot be combined with a runnable firmware mode");

#[cfg(feature = "mpu-layout")]
mod layout_audit;

use cortex_m_rt::entry;
use panic_halt as _;

#[cfg(all(feature = "mpu-reference", any(
    not(feature = "board-f411-nucleo"), feature = "mpu-probe", feature = "mpu-layout",
    all(feature = "mpu-timing", not(feature = "mpu-reference-timing")), feature = "bench", feature = "uart-probe"
)))]
compile_error!("mpu-reference requires F411 without another firmware mode");
#[cfg(all(feature="mpu-reference-timing",feature="mpu-rx-latency"))]
compile_error!("reference timing and RX latency observers are separate firmware modes");
#[cfg(all(feature="mpu-lse-reference",not(feature="mpu-svc-envelope")))]
compile_error!("LSE reference requires the complete reference measurement configuration");

#[used]
#[unsafe(no_mangle)]
#[unsafe(link_section = ".cortexos.identity")]
static CORTEXOS_FIRMWARE_IDENTITY: [u8; 32] =
    *include_bytes!(concat!(env!("OUT_DIR"), "/firmware_identity.bin"));

#[cfg(all(
    not(feature = "bench"),
    not(feature = "uart-probe"),
    not(feature = "mpu-probe")
))]
#[cfg(not(feature = "mpu-reference"))]
mod app;
#[cfg(all(
    not(feature = "bench"),
    not(feature = "uart-probe"),
    not(feature = "mpu-probe")
))]
mod app_protocol;
#[cfg(feature = "mpu-probe")]
#[path = "app_protocol.rs"]
mod app_protocol;
#[cfg(all(not(feature = "bench"), not(feature = "uart-probe")))]
mod app_state;
#[cfg(feature = "mpu-lse-prepared")]
mod timing_window_witness;
#[cfg(all(feature = "bench", not(feature = "uart-probe")))]
mod bench;
#[cfg(not(feature = "uart-probe"))]
mod bsp;
#[cfg(all(not(feature = "bench"), not(feature = "uart-probe")))]
mod cnc_engine;
#[cfg(all(not(feature = "bench"), not(feature = "uart-probe")))]
mod cnc_gcode;
#[cfg(all(not(feature = "bench"), not(feature = "uart-probe")))]
mod cnc_rpc;
#[cfg(all(not(feature = "bench"), not(feature = "uart-probe")))]
mod output;
#[cfg(all(not(feature = "bench"), not(feature = "uart-probe")))]
mod rx_stats;
#[cfg(all(feature = "mpu", not(feature = "bench"), not(feature = "uart-probe")))]
mod health_worker;
#[cfg(all(feature = "mpu", not(feature = "bench"), not(feature = "uart-probe")))]
mod tx_worker;
#[cfg(all(feature = "mpu", not(feature = "bench"), not(feature = "uart-probe")))]
mod sender_worker;
#[cfg(all(feature = "mpu", not(feature = "bench"), not(feature = "uart-probe")))]
mod rx_worker;
#[cfg(all(feature = "mpu", not(feature = "bench"), not(feature = "uart-probe")))]
mod command_worker;
#[cfg(all(feature = "mpu", not(feature = "bench"), not(feature = "uart-probe")))]
mod command_output;
#[cfg(all(feature = "mpu", not(feature = "bench"), not(feature = "uart-probe")))]
mod protected_app_config;
#[cfg(not(feature = "mpu-reference"))]
#[cfg(all(feature = "mpu", not(feature = "bench"), not(feature = "uart-probe")))]
mod protected_app;
#[cfg(not(feature = "mpu-reference"))]
#[cfg(all(feature = "mpu", not(feature = "bench"), not(feature = "uart-probe")))]
mod protected_boot;
#[cfg(feature = "mpu-reference")]
mod reference_app_config;
#[cfg(feature = "mpu-reference")]
mod reference_app;
#[cfg(feature = "mpu-reference")]
mod reference_boot;
#[cfg(feature = "mpu-bench")]
mod protected_bench;
#[cfg(feature = "mpu-queue-cost")]
mod queue_cost_fixture;
#[cfg(all(feature = "mpu", not(feature = "bench"), not(feature = "uart-probe")))]
mod protected_startup;
#[cfg(all(not(feature = "bench"), not(feature = "uart-probe")))]
mod cnc_output;
#[cfg(all(
    not(feature = "bench"),
    not(feature = "uart-probe"),
    not(feature = "mpu-probe")
))]
#[cfg(not(feature = "mpu-reference"))]
mod cnc_sender;
#[cfg(all(not(feature = "bench"), not(feature = "uart-probe")))]
mod cnc_state;
#[cfg(not(feature = "uart-probe"))]
mod device;
#[cfg(not(feature = "uart-probe"))]
mod driver;
#[cfg(not(feature = "uart-probe"))]
mod ipc;
#[cfg(not(feature = "uart-probe"))]
mod kernel;
#[cfg(not(feature = "uart-probe"))]
mod monitor;
#[cfg(not(feature = "uart-probe"))]
mod log;
#[cfg(not(feature = "uart-probe"))]
mod mem;
#[cfg(not(feature = "uart-probe"))]
mod platform;
#[cfg(not(feature = "uart-probe"))]
mod sync;
#[cfg(not(feature = "uart-probe"))]
mod task;
#[cfg(not(feature = "uart-probe"))]
mod timer;
#[cfg(feature = "uart-probe")]
mod uart_probe;

#[cfg(all(feature = "bench", feature = "uart-probe"))]
compile_error!("features `bench` and `uart-probe` cannot be enabled together");

#[repr(align(8))]
struct AlignedStack<const N: usize>([u32; N]);

#[cfg(feature = "bench")]
const STACK_TASK1_WORDS: usize = 4096;
#[cfg(feature = "bench")]
const STACK_TASK2_WORDS: usize = 1024;

#[cfg(all(not(feature = "bench"), not(feature = "uart-probe"), board_f103))]
const STACK_UART_RX_WORDS: usize = 256;
#[cfg(all(not(feature = "bench"), not(feature = "uart-probe"), not(board_f103)))]
const STACK_UART_RX_WORDS: usize = 512;
#[cfg(all(
    not(feature = "bench"),
    not(feature = "uart-probe"),
    feature = "board-f103rct6-generic"
))]
const STACK_APP_CMD_WORDS: usize = 1024;
#[cfg(all(
    not(feature = "bench"),
    not(feature = "uart-probe"),
    feature = "board-f103c8-bluepill"
))]
const STACK_APP_CMD_WORDS: usize = 512;
#[cfg(all(not(feature = "bench"), not(feature = "uart-probe"), not(board_f103)))]
const STACK_APP_CMD_WORDS: usize = 768;
#[cfg(all(not(feature = "bench"), not(feature = "uart-probe"), board_f103))]
const STACK_UART_TX_WORDS: usize = 256;
#[cfg(all(not(feature = "bench"), not(feature = "uart-probe"), not(board_f103)))]
const STACK_UART_TX_WORDS: usize = 384;
#[cfg(all(
    not(feature = "bench"),
    not(feature = "uart-probe"),
    feature = "board-f103rct6-generic"
))]
const STACK_HEALTH_WORDS: usize = 512;
#[cfg(all(
    not(feature = "bench"),
    not(feature = "uart-probe"),
    feature = "board-f103c8-bluepill"
))]
const STACK_HEALTH_WORDS: usize = 256;
#[cfg(all(
    not(feature = "bench"),
    not(feature = "uart-probe"),
    feature = "board-f303vct6-generic"
))]
const STACK_HEALTH_WORDS: usize = 512;
#[cfg(all(
    not(feature = "bench"),
    not(feature = "uart-probe"),
    not(board_f103),
    not(feature = "board-f303vct6-generic"),
    not(feature = "board-f407vet6-c63a")
))]
const STACK_HEALTH_WORDS: usize = 384;
#[cfg(all(
    not(feature = "bench"),
    not(feature = "uart-probe"),
    feature = "board-f407vet6-c63a"
))]
const STACK_HEALTH_WORDS: usize = 768;
#[cfg(all(not(feature = "bench"), not(feature = "uart-probe")))]
#[cfg(feature = "board-f103rct6-generic")]
const STACK_CNC_SENDER_WORDS: usize = 1024;
#[cfg(all(not(feature = "bench"), not(feature = "uart-probe")))]
#[cfg(feature = "board-f103c8-bluepill")]
const STACK_CNC_SENDER_WORDS: usize = 8;
#[cfg(all(not(feature = "bench"), not(feature = "uart-probe")))]
#[cfg(not(board_f103))]
const STACK_CNC_SENDER_WORDS: usize = 768;

#[cfg(feature = "bench")]
static mut STACK_TASK1: AlignedStack<STACK_TASK1_WORDS> = AlignedStack([0; STACK_TASK1_WORDS]);
#[cfg(feature = "bench")]
static mut STACK_TASK2: AlignedStack<STACK_TASK2_WORDS> = AlignedStack([0; STACK_TASK2_WORDS]);

#[cfg(all(not(feature = "bench"), not(feature = "uart-probe")))]
static mut STACK_UART_RX: AlignedStack<STACK_UART_RX_WORDS> =
    AlignedStack([0; STACK_UART_RX_WORDS]);
#[cfg(all(not(feature = "bench"), not(feature = "uart-probe")))]
static mut STACK_APP_CMD: AlignedStack<STACK_APP_CMD_WORDS> =
    AlignedStack([0; STACK_APP_CMD_WORDS]);
#[cfg(all(not(feature = "bench"), not(feature = "uart-probe")))]
static mut STACK_UART_TX: AlignedStack<STACK_UART_TX_WORDS> =
    AlignedStack([0; STACK_UART_TX_WORDS]);
#[cfg(all(not(feature = "bench"), not(feature = "uart-probe")))]
static mut STACK_HEALTH: AlignedStack<STACK_HEALTH_WORDS> = AlignedStack([0; STACK_HEALTH_WORDS]);
#[cfg(all(not(feature = "bench"), not(feature = "uart-probe")))]
static mut STACK_CNC_SENDER: AlignedStack<STACK_CNC_SENDER_WORDS> =
    AlignedStack([0; STACK_CNC_SENDER_WORDS]);

#[entry]
fn main() -> ! {
    #[cfg(all(feature = "mpu-layout", not(feature = "mpu-entry-layout")))]
    {
        layout_audit::halt();
    }
    #[cfg(feature = "uart-probe")]
    {
        return uart_probe::run();
    }

    #[cfg(all(feature = "mpu-probe", not(feature = "mpu-layout")))]
    {
        let policy = protected_startup::initialize();
        task::probe::reject_before_protection_init();
        kernel::init_protection().expect("hardware MPU required");
        let prepared = kernel::prepare_start_with_interrupts(policy)
            .expect("invalid protected first-task configuration");
        task::probe::register();
        kernel::start_prepared(prepared);
    }

    #[cfg(all(
        feature = "mpu",
        not(any(feature = "mpu-probe", feature = "bench", feature = "uart-probe")),
        any(not(feature = "mpu-layout"), feature = "mpu-entry-layout")
    ))]
    {
        // Entry-layout retains the same body, but quarantines Reset before the CRT.
        protected_startup::run();
    }

    #[cfg(not(any(feature = "mpu", feature = "uart-probe", feature = "mpu-layout")))]
    {
        let mut cp = cortex_m::Peripherals::take().unwrap();
        let board = bsp::current::BoardContext::take().expect("failed to initialize board");
        board.emit_boot_banner();

        let sysclk_hz = board.sysclk_hz();
        let tick = kernel::TickConfig::for_frequency(sysclk_hz, timer::systick::TICK_HZ)
            .expect("board clock cannot provide the configured tick frequency");
        kernel::configure_systick(&mut cp.SCB, &mut cp.SYST, tick)
            .expect("invalid pre-scheduler core configuration");

        log::init();
        #[cfg(not(feature = "mpu"))]
        {
            cp.SYST.enable_interrupt();
            cp.SYST.enable_counter();
        }

        kernel::init();
        kernel::set_reset_reason(board.reset_reason());

        #[cfg(feature = "bench")]
        {
            let mut board = board;
            board.init_bench(&mut cp.DCB, &mut cp.DWT);
        }

        #[cfg(feature = "bench")]
        {
            let (stack1, stack2): (&'static mut [u32], &'static mut [u32]) = unsafe {
                let stack1_ptr = core::ptr::addr_of_mut!(STACK_TASK1.0) as *mut u32;
                let stack2_ptr = core::ptr::addr_of_mut!(STACK_TASK2.0) as *mut u32;
                (
                    core::slice::from_raw_parts_mut(stack1_ptr, STACK_TASK1_WORDS),
                    core::slice::from_raw_parts_mut(stack2_ptr, STACK_TASK2_WORDS),
                )
            };

            let task_a_pid =
                kernel::create_task(kernel::TaskSpec::trusted(bench::task_a, 0, stack1, 1))
                    .expect("failed to create bench::task_a");
            let task_b_pid =
                kernel::create_task(kernel::TaskSpec::trusted(bench::task_b, 0, stack2, 1))
                    .expect("failed to create bench::task_b");
            bench::register_boot_tasks(task_a_pid, task_b_pid);
            log::with_logger(|tx| {
                use core::fmt::Write;
                let _ = writeln!(
                    tx,
                    "bench tasks created: task_a={} task_b={}, start_first_task()",
                    task_a_pid, task_b_pid
                );
            });
        }

        #[cfg(all(
            not(feature = "bench"),
            not(feature = "uart-probe"),
            not(feature = "mpu-probe")
        ))]
        {
            let (rx_stack, cmd_stack, tx_stack, health_stack, sender_stack) = unsafe {
                let rx_ptr = core::ptr::addr_of_mut!(STACK_UART_RX.0) as *mut u32;
                let cmd_ptr = core::ptr::addr_of_mut!(STACK_APP_CMD.0) as *mut u32;
                let tx_ptr = core::ptr::addr_of_mut!(STACK_UART_TX.0) as *mut u32;
                let health_ptr = core::ptr::addr_of_mut!(STACK_HEALTH.0) as *mut u32;
                let sender_ptr = core::ptr::addr_of_mut!(STACK_CNC_SENDER.0) as *mut u32;

                (
                    core::slice::from_raw_parts_mut(rx_ptr, STACK_UART_RX_WORDS),
                    core::slice::from_raw_parts_mut(cmd_ptr, STACK_APP_CMD_WORDS),
                    core::slice::from_raw_parts_mut(tx_ptr, STACK_UART_TX_WORDS),
                    core::slice::from_raw_parts_mut(health_ptr, STACK_HEALTH_WORDS),
                    core::slice::from_raw_parts_mut(sender_ptr, STACK_CNC_SENDER_WORDS),
                )
            };

            let [rx_pid, cmd_pid, tx_pid, health_pid, sender_pid] =
                app::register_default_app(app::DefaultAppStacks {
                    rx: rx_stack,
                    cmd: cmd_stack,
                    tx: tx_stack,
                    health: health_stack,
                    sender: sender_stack,
                })
                .expect("failed to register default app")
                .as_array();

            log::with_logger(|tx| {
                use core::fmt::Write;
                let _ = writeln!(
                    tx,
                    "app tasks created: rx={} cmd={} tx={} health={} sender={}, start_first_task()",
                    rx_pid, cmd_pid, tx_pid, health_pid, sender_pid
                );
            });

            #[cfg(all(not(debug_assertions), feature = "board-f411-nucleo"))]
            {
                // Start watchdog after app tasks are registered.
                let _ = kernel::enable_watchdog(1_500);
            }
        }
        #[cfg(not(feature = "mpu-probe"))]
        kernel::start();
    }
}
