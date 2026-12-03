#![no_std]
#![no_main]
#![allow(dead_code)]

use core::sync::atomic::{AtomicU32, Ordering};
use cortex_m_rt::entry;
use cortex_m_semihosting::{debug, hprintln};

mod task {
    #[path = "../../../../src/task/critical.rs"] pub(crate) mod critical;
    pub mod domain {
        include!("../../../src/task/domain.rs");
    }
    pub mod tcb {
        include!("../../../src/task/tcb.rs");
    }
    pub mod diagnostics {
        include!("../../../src/task/diagnostics.rs");
    }
    pub mod scheduler {
        include!("../../../src/task/scheduler.rs");
        pub mod validation {
            include!("validation.rs");
        }
    }
    pub mod context {
        include!("../../../src/task/context.rs");
    }
}

mod timer {
    pub mod systick {
        include!("../../../src/timer/systick.rs");
    }
    pub mod soft_timer {
        include!("../../../src/timer/soft_timer.rs");
    }
}

mod sync {
    pub mod semaphore { include!("../../../src/sync/semaphore.rs"); }
    pub mod mutex { include!("../../../src/sync/mutex.rs"); }
    pub mod event { include!("../../../src/sync/event.rs"); }
}
mod trusted_sync;

// Only logging is replaced; the tested scheduler and exception paths are original.
mod log {
    pub fn emergency_log_line(msg: &str) {
        cortex_m_semihosting::hprintln!("{}", msg);
    }
    pub fn emergency_write_fmt(args: core::fmt::Arguments<'_>) {
        cortex_m_semihosting::hprint!("{}", args);
    }
    pub fn emergency_write_str(msg: &str) {
        cortex_m_semihosting::hprint!("{}", msg);
    }
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo<'_>) -> ! {
    hprintln!("FAIL panic: {}", info);
    finish(false)
}

fn finish(success: bool) -> ! {
    debug::exit(if success {
        debug::EXIT_SUCCESS
    } else {
        debug::EXIT_FAILURE
    });
    loop {
        cortex_m::asm::bkpt();
    }
}

#[repr(align(8))]
struct Stack([u32; 1024]);
static mut LIVE_HIGH_STACK: Stack = Stack([0; 1024]);
static mut LIVE_LOW_STACK: Stack = Stack([0; 1024]);
static LOW_PROGRESS: AtomicU32 = AtomicU32::new(0);
static TIMER_COUNT: AtomicU32 = AtomicU32::new(0);
static TIMER_LOG: [AtomicU32; 32] = [const { AtomicU32::new(0) }; 32];

fn timer_callback(arg: usize) {
    assert!(cortex_m::register::primask::read().is_active());
    let index = TIMER_COUNT.fetch_add(1, Ordering::Relaxed) as usize;
    assert!(index < TIMER_LOG.len());
    TIMER_LOG[index].store(arg as u32, Ordering::Relaxed);
}

fn timer_reenter(arg: usize) {
    timer_callback(arg);
    timer::soft_timer::start_oneshot(0, timer_callback, arg+1).unwrap();
    timer::soft_timer::on_tick(timer::systick::now());
    timer::soft_timer::dispatch();
}

fn validate_timer_queue() {
    use timer::soft_timer as timers;
    // Primask::Active means configurable exceptions are enabled (PRIMASK=0).
    assert!(cortex_m::register::primask::read().is_active());
    timers::init();
    let now = timer::systick::now();
    for value in 1..=16 { timers::start_oneshot(1, timer_callback, value).unwrap(); }
    assert!(timers::start_oneshot(1, timer_callback, 99).is_none());
    timers::on_tick(now.wrapping_add(1));
    for value in 17..=32 { timers::start_oneshot(2, timer_callback, value).unwrap(); }
    timers::on_tick(now.wrapping_add(2));
    timers::dispatch();
    assert_eq!(TIMER_COUNT.load(Ordering::Relaxed),16);
    timers::on_tick(now.wrapping_add(2));
    timers::dispatch();
    assert_eq!(TIMER_COUNT.load(Ordering::Relaxed),32);
    for (index,value) in TIMER_LOG.iter().enumerate() {
        assert_eq!(value.load(Ordering::Relaxed),index as u32+1);
    }
    TIMER_COUNT.store(0,Ordering::Relaxed);
    timers::start_oneshot(0,timer_reenter,100).unwrap();
    timers::on_tick(now);
    timers::dispatch();
    assert_eq!(TIMER_COUNT.load(Ordering::Relaxed),2);
    assert_eq!(TIMER_LOG[0].load(Ordering::Relaxed),100);
    assert_eq!(TIMER_LOG[1].load(Ordering::Relaxed),101);
    timers::dispatch();
    assert_eq!(TIMER_COUNT.load(Ordering::Relaxed),2);
    timers::init();
    TIMER_COUNT.store(0, Ordering::Relaxed);
    assert!(cortex_m::register::primask::read().is_active());
    hprintln!("PASS soft-timer-queue fifo=32 reentrant=2");
}

fn live_high(arg: usize) -> ! {
    assert_eq!(arg, 10);
    let token = core::hint::black_box(arg as u32 ^ 0x1234_5678);
    let start = timer::systick::now();
    let mut cp = unsafe { cortex_m::Peripherals::steal() };
    timer::soft_timer::start_oneshot(2, timer_callback, 200).unwrap();
    cp.SYST.enable_interrupt();
    cp.SYST.enable_counter();
    task::scheduler::sleep_ms(3);
    assert_eq!(core::hint::black_box(token), 10 ^ 0x1234_5678);
    assert_eq!(task::scheduler::current_pid(), Some(1));
    assert!(timer::systick::now().wrapping_sub(start) >= 3);
    assert!(LOW_PROGRESS.load(Ordering::Relaxed) > 0);
    assert_eq!(TIMER_COUNT.load(Ordering::Relaxed), 1);
    assert_eq!(TIMER_LOG[0].load(Ordering::Relaxed), 200);
    hprintln!("PASS live-soft-timer systick=1 thread-callback=1");
    let before = LOW_PROGRESS.load(Ordering::Relaxed);
    task::scheduler::sleep_ms(2);
    assert!(LOW_PROGRESS.load(Ordering::Relaxed) > before);
    cp.SYST.disable_counter();
    cp.SYST.disable_interrupt();
    let trace = task::scheduler::trace_counters();
    assert!(trace.context_switches >= 4);
    assert_eq!(trace.timeout_expirations, 2);
    hprintln!(
        "PASS live-svc-systick-pendsv args=10/20 resumed=2 switches={}",
        trace.context_switches
    );
    trusted_sync::run();
    cortex_m::interrupt::disable();
    hprintln!(
        "SUMMARY mode={} deterministic={} live=1 contract_gaps={}",
        if cfg!(feature = "contract") {
            "contract"
        } else {
            "characterize"
        },
        task::scheduler::validation::DETERMINISTIC_CASES,
        task::scheduler::validation::gap_count()
    );
    finish(!cfg!(feature = "contract") || task::scheduler::validation::gap_count() == 0)
}

fn live_low(arg: usize) -> ! {
    assert_eq!(arg, 20);
    loop {
        LOW_PROGRESS.fetch_add(1, Ordering::Relaxed);
        trusted_sync::low_step();
        timer::soft_timer::dispatch();
        // The trusted driver must keep polling when the later boundary tests
        // disable SysTick. It cannot depend on a future interrupt to leave WFI.
        cortex_m::asm::nop();
    }
}

#[entry]
fn main() -> ! {
    hprintln!("CortexOS scheduler validation: netduinoplus2");
    cortex_m::interrupt::free(|_| task::scheduler::validation::run());
    let mut cp = cortex_m::Peripherals::take().unwrap();
    unsafe {
        cp.SCB
            .set_priority(cortex_m::peripheral::scb::SystemHandler::PendSV, 0xFF);
        cp.SCB
            .set_priority(cortex_m::peripheral::scb::SystemHandler::SysTick, 0xFE);
    }
    cp.SYST
        .set_clock_source(cortex_m::peripheral::syst::SystClkSource::Core);
    // A generous virtual tick interval keeps debug instrumentation out of the
    // sleep-to-PendSV window. This test asserts tick ordering, not milliseconds.
    cp.SYST.set_reload(1_600_000 - 1);
    cp.SYST.clear_current();
    task::scheduler::init();
    timer::soft_timer::init();
    validate_timer_queue();
    // Each static stack is handed to exactly one live task, once.
    let (high, low) = unsafe {
        (
            &mut *core::ptr::addr_of_mut!(LIVE_HIGH_STACK.0),
            &mut *core::ptr::addr_of_mut!(LIVE_LOW_STACK.0),
        )
    };
    assert_eq!(
        task::scheduler::create_task(live_high, 10, high, 0),
        Some(1)
    );
    assert_eq!(task::scheduler::create_task(live_low, 20, low, 1), Some(2));
    task::scheduler::start_first_task()
}
