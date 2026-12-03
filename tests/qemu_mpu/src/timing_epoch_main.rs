#![no_std]
#![no_main]
#![allow(dead_code)]
use core::sync::atomic::{AtomicU32, Ordering};
use cortex_m_rt::{entry, exception};
use cortex_m_semihosting::{debug, hprintln};
#[path = "../../../src/arch/cortex_m/timing_epoch.rs"]
mod epoch;
use epoch::{Clock, Counters, Endpoint, Error, QUANTUM};

static READER: Clock = Clock::new();
static WRITER: Clock = Clock::new();
static WRAP: Clock = Clock::new();
static BAD: Clock = Clock::new();
static RAW: AtomicU32 = AtomicU32::new(0);
static MODE: AtomicU32 = AtomicU32::new(0);
static TICKS: AtomicU32 = AtomicU32::new(0);
static SVCS: AtomicU32 = AtomicU32::new(0);
static OBSERVED: AtomicU32 = AtomicU32::new(0);
static STALE: AtomicU32 = AtomicU32::new(0);
fn exception_number() -> u32 {
    let n;
    unsafe { core::arch::asm!("mrs {0}, ipsr", out(reg) n, options(nostack, nomem, preserves_flags)); }
    n
}
fn pend_tick() {
    cortex_m::peripheral::SCB::set_pendst();
    cortex_m::asm::dsb(); cortex_m::asm::isb();
}
struct TestIo;
impl Counters for TestIo {
    fn micros(&self) -> u32 {
        if MODE.load(Ordering::Relaxed) == 1 && exception_number() == 0 {
            pend_tick();
        } else if MODE.load(Ordering::Relaxed) == 2 && exception_number() == 15 {
            MODE.store(0, Ordering::Relaxed);
            unsafe { core::arch::asm!("svc 1"); }
        }
        RAW.load(Ordering::Relaxed)
    }
    fn cycles(&self) -> u32 { 84 } // Explicit test I/O, not DWT or target microseconds.
}
#[exception]
fn SysTick() {
    let mode = MODE.load(Ordering::Relaxed);
    match mode {
        1 => {
            MODE.store(0, Ordering::Relaxed);
            RAW.store(QUANTUM+2, Ordering::Relaxed);
            READER.checkpoint(&TestIo).unwrap();
        }
        2 => {
            RAW.store(QUANTUM+4, Ordering::Relaxed);
            WRITER.checkpoint(&TestIo).unwrap();
        }
        3 => {
            MODE.store(0, Ordering::Relaxed);
            RAW.store(3, Ordering::Relaxed);
            WRAP.checkpoint(&TestIo).unwrap();
        }
        4 => {
            MODE.store(0, Ordering::Relaxed);
            RAW.store(QUANTUM, Ordering::Relaxed);
            assert_eq!(BAD.checkpoint(&TestIo), Err(Error::Gap));
            STALE.store(1, Ordering::Relaxed);
        }
        _ => panic!("unexpected SysTick"),
    }
    TICKS.store(TICKS.load(Ordering::Relaxed)+1, Ordering::Relaxed);
}
#[exception]
fn SVCall() {
    assert_eq!(exception_number(), 11);
    assert_eq!(SCB_ACTIVE_SYSTICK(), true);
    let observed = WRITER.capture(&TestIo, Endpoint::End).unwrap().micros;
    OBSERVED.store(observed as u32, Ordering::Relaxed);
    SVCS.store(SVCS.load(Ordering::Relaxed)+1, Ordering::Relaxed);
}
#[allow(non_snake_case)]
fn SCB_ACTIVE_SYSTICK() -> bool {
    unsafe { (*cortex_m::peripheral::SCB::PTR).shcsr.read() & (1 << 11) != 0 }
}
#[entry]
fn main() -> ! {
    let mut cp = cortex_m::Peripherals::take().unwrap();
    unsafe {
        cp.SCB.set_priority(cortex_m::peripheral::scb::SystemHandler::SVCall, 0);
        cp.SCB.set_priority(cortex_m::peripheral::scb::SystemHandler::SysTick, 0x80);
    }
    READER.initialize(|| QUANTUM-10).unwrap();
    WRITER.initialize(|| QUANTUM-10).unwrap();
    WRAP.initialize(|| u32::MAX-5).unwrap();
    BAD.initialize(|| 0).unwrap();
    RAW.store(QUANTUM-9, Ordering::Relaxed);
    MODE.store(1, Ordering::Relaxed);
    let reader = READER.capture(&TestIo, Endpoint::End).unwrap().micros;
    assert_eq!(reader, u64::from(QUANTUM+2));
    MODE.store(2, Ordering::Relaxed); pend_tick();
    assert_eq!(OBSERVED.load(Ordering::Relaxed), QUANTUM+4);
    MODE.store(3, Ordering::Relaxed); pend_tick();
    let wrapped = WRAP.capture(&TestIo, Endpoint::End).unwrap().micros;
    assert_eq!(wrapped, (1u64<<32)+3);
    MODE.store(4, Ordering::Relaxed); pend_tick();
    assert_eq!(BAD.capture(&TestIo, Endpoint::End), Err(Error::Failed));
    assert_eq!(TICKS.load(Ordering::Relaxed), 4);
    assert_eq!(SVCS.load(Ordering::Relaxed), 1);
    assert_eq!(STALE.load(Ordering::Relaxed), 1);
    hprintln!("TIMING_EPOCH_RESULT ticks=4 svc=1 reader={} writer={} wrapped={} stale=true source=trusted-test-io target_timing=false valid=true",
        reader, OBSERVED.load(Ordering::Relaxed), wrapped);
    hprintln!("PASS MPU case=timing-epoch result=0");
    debug::exit(debug::EXIT_SUCCESS);
    loop { cortex_m::asm::wfi(); }
}
#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    hprintln!("panic: {}", info);
    debug::exit(debug::EXIT_FAILURE);
    loop { cortex_m::asm::wfi(); }
}
