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
mod bench;

#[repr(align(8))]
struct AlignedStack<const N: usize>([u32; N]);

const STACK_TASK1_WORDS: usize = 4096;
const STACK_TASK2_WORDS: usize = 1024;
static mut STACK_TASK1: AlignedStack<STACK_TASK1_WORDS> = AlignedStack([0; STACK_TASK1_WORDS]);
static mut STACK_TASK2: AlignedStack<STACK_TASK2_WORDS> = AlignedStack([0; STACK_TASK2_WORDS]);

#[entry]
fn main() -> ! {
    let mut cp = cortex_m::Peripherals::take().unwrap();
    let mut board = bsp::current::BoardContext::take().expect("failed to initialize board");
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

    bench::init(&mut board, &mut cp.DCB, &mut cp.DWT);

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
    kernel::start()
}
