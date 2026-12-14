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

#[cfg(not(any(feature = "bench", feature = "mpu")))]
mod app;
#[cfg(not(feature = "bench"))]
mod app_protocol;
#[cfg(feature = "mpu-reference")]
mod app_state;
#[cfg(feature = "bench")]
mod bench;
mod bsp;
#[cfg(feature = "mpu-reference")]
mod command_output;
#[cfg(feature = "mpu-reference")]
mod command_worker;
mod device;
#[cfg(feature = "mpu-reference")]
mod health_worker;
mod ipc;
mod kernel;
mod log;
mod mem;
mod monitor;
#[cfg(feature = "mpu-reference")]
mod output;
mod platform;
#[cfg(feature = "mpu-bench")]
mod protected_bench;
#[cfg(feature = "mpu-reference")]
mod protected_startup;
#[cfg(feature = "mpu-reference")]
mod reference_app;
#[cfg(feature = "mpu-reference")]
mod reference_app_config;
#[cfg(feature = "mpu-reference")]
mod reference_boot;
#[cfg(feature = "mpu-reference")]
mod rx_stats;
#[cfg(feature = "mpu-reference")]
mod rx_worker;
mod sync;
mod task;
mod timer;
#[cfg(feature = "mpu-reference")]
mod tx_worker;

#[cfg(not(feature = "mpu"))]
#[repr(align(8))]
struct AlignedStack<const N: usize>([u32; N]);

#[cfg(feature = "bench")]
const STACK_TASK1_WORDS: usize = 4096;
#[cfg(feature = "bench")]
const STACK_TASK2_WORDS: usize = 1024;

#[cfg(not(any(feature = "bench", feature = "mpu")))]
const STACK_UART_RX_WORDS: usize = 512;
#[cfg(not(any(feature = "bench", feature = "mpu")))]
const STACK_APP_CMD_WORDS: usize = 768;
#[cfg(not(any(feature = "bench", feature = "mpu")))]
const STACK_UART_TX_WORDS: usize = 384;
#[cfg(all(not(any(feature = "bench", feature = "mpu")), feature = "board-f411-nucleo"))]
const STACK_HEALTH_WORDS: usize = 384;
#[cfg(all(
    not(feature = "bench"),
    feature = "board-f407vet6-c63a"
))]
const STACK_HEALTH_WORDS: usize = 768;

#[cfg(feature = "bench")]
static mut STACK_TASK1: AlignedStack<STACK_TASK1_WORDS> = AlignedStack([0; STACK_TASK1_WORDS]);
#[cfg(feature = "bench")]
static mut STACK_TASK2: AlignedStack<STACK_TASK2_WORDS> = AlignedStack([0; STACK_TASK2_WORDS]);

#[cfg(not(any(feature = "bench", feature = "mpu")))]
static mut STACK_UART_RX: AlignedStack<STACK_UART_RX_WORDS> =
    AlignedStack([0; STACK_UART_RX_WORDS]);
#[cfg(not(any(feature = "bench", feature = "mpu")))]
static mut STACK_APP_CMD: AlignedStack<STACK_APP_CMD_WORDS> =
    AlignedStack([0; STACK_APP_CMD_WORDS]);
#[cfg(not(any(feature = "bench", feature = "mpu")))]
static mut STACK_UART_TX: AlignedStack<STACK_UART_TX_WORDS> =
    AlignedStack([0; STACK_UART_TX_WORDS]);
#[cfg(not(any(feature = "bench", feature = "mpu")))]
static mut STACK_HEALTH: AlignedStack<STACK_HEALTH_WORDS> = AlignedStack([0; STACK_HEALTH_WORDS]);

#[entry]
fn main() -> ! {
    #[cfg(feature = "mpu-reference")]
        protected_startup::run();

    #[cfg(not(feature = "mpu"))]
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

        #[cfg(not(feature = "bench"))]
        {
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

            #[cfg(all(not(debug_assertions), feature = "board-f411-nucleo"))]
            {
                // Start watchdog after app tasks are registered.
                let _ = kernel::enable_watchdog(1_500);
            }
        }
        kernel::start();
    }
}
