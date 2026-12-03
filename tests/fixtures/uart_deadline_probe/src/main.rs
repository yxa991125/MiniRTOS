#![no_std]
#![no_main]
#![allow(dead_code, unexpected_cfgs)]
use core::{
    cell::UnsafeCell,
    sync::atomic::{AtomicU32, Ordering},
};
use cortex_m_rt::entry;
mod contract;
mod output;
use contract::{Case, Kind, WAIT_TICKS, WORDS};
include!(concat!(env!("OUT_DIR"), "/selection.rs"));
#[path = "../../../../src/bsp/f411_interrupt_policy.rs"]
mod board_policy;
#[path = "../../../../src/bsp/mod.rs"]
mod bsp;
#[path = "../../../../src/device/mod.rs"]
mod device;
#[path = "../../../../src/driver/mod.rs"]
mod driver;
#[path = "../../../../src/ipc/mod.rs"]
mod ipc;
#[path = "../../../../src/kernel.rs"]
mod kernel;
#[path = "../../../../src/log.rs"]
mod log;
#[path = "../../../../src/mem/mod.rs"]
mod mem;
#[path = "../../../../src/monitor.rs"]
mod monitor;
#[path = "../../../../src/platform/mod.rs"]
mod platform;
#[path = "../../../../src/sync/mod.rs"]
mod sync;
#[path = "../../../../src/task/mod.rs"]
mod task;
#[path = "../../../../src/timer/mod.rs"]
mod timer;
use platform::uart::UartRole;
use task::{
    diagnostics::{TraceEvent, TraceEventKind},
    domain::{Domain, F411_DOMAINS, reached},
    protection as gate, scheduler,
    service_policy::{Handle, ObjectKind, Operation, PolicyBuilder},
    syscall_abi,
    wait::Wait,
};

const DOMAIN: Domain = F411_DOMAINS[1];
const APP: Handle = Handle::from_raw(0xC001_0301);
const CLOCK: Handle = Handle::from_raw(0xC001_0700);
const UNKNOWN: u32 = u32::MAX;
const UART: usize = 0x4000_4400;
#[repr(C, align(8))]
pub struct BlockerStack([u32; 512]);
#[unsafe(no_mangle)]
pub static mut UART_DEADLINE_BLOCKER_STACK: BlockerStack = BlockerStack([0; 512]);
static PREPARED: AtomicU32 = AtomicU32::new(UNKNOWN);
static FRAME: AtomicU32 = AtomicU32::new(0);
static REGISTERED: AtomicU32 = AtomicU32::new(UNKNOWN);
static DEADLINE: AtomicU32 = AtomicU32::new(UNKNOWN);
static EVENT: AtomicU32 = AtomicU32::new(UNKNOWN);
static RELEASE: AtomicU32 = AtomicU32::new(UNKNOWN);

#[repr(C)]
struct State {
    hardware_ready: AtomicU32,
    returned: AtomicU32,
    status: AtomicU32,
    value: AtomicU32,
    recovered: AtomicU32,
    control: AtomicU32,
    psp: AtomicU32,
    data: UnsafeCell<[u8; 512]>,
}
impl kernel::StaticTask for State {
    const ENTRY: fn(&'static mut Self) -> ! = actor;
}
#[repr(C)]
pub struct Store {
    status: AtomicU32,
    words: [AtomicU32; WORDS],
}
#[unsafe(no_mangle)]
pub static UART_DEADLINE_RESULT: Store = Store {
    status: AtomicU32::new(0),
    words: [const { AtomicU32::new(0) }; WORDS],
};
#[repr(C)]
pub struct Descriptor {
    header: [u32; 8],
    domain: [u32; 5],
    actor: fn(&'static mut State) -> !,
    blocker: fn(usize) -> !,
    proof: &'static Store,
    fault: &'static task::fault::Store,
    state: u32,
    reserved: [u32; 14],
}
#[used]
#[unsafe(no_mangle)]
pub static UART_DEADLINE_SPEC: Descriptor = Descriptor {
    header: [0x4358_5544, 1, VARIANT, WORDS as u32, WAIT_TICKS, 1, 2, 0],
    domain: [
        DOMAIN.arena.start as u32,
        DOMAIN.arena.size as u32,
        DOMAIN.stack.start as u32,
        DOMAIN.stack.size as u32,
        DOMAIN.permissions,
    ],
    actor,
    blocker,
    proof: &UART_DEADLINE_RESULT,
    fault: &task::fault::RECORD,
    state: DOMAIN.arena.start as u32 + 8,
    reserved: [0; 14],
};
const _: () = assert!(core::mem::size_of::<Descriptor>() == 128);
const _: () = assert!(core::mem::size_of::<State>() == 540);
#[used]
#[unsafe(no_mangle)]
#[unsafe(link_section = ".cortexos.identity")]
static CORTEXOS_FIRMWARE_IDENTITY: [u8; 32] =
    *include_bytes!(concat!(env!("OUT_DIR"), "/firmware_identity.bin"));

fn case() -> Case {
    contract::decode(VARIANT).unwrap()
}
fn state() -> &'static State {
    unsafe { &*((DOMAIN.arena.start + 8) as *const State) }
}
fn read(address: usize) -> u32 {
    unsafe { (address as *const u32).read_volatile() }
}
fn write(address: usize, value: u32) {
    unsafe {
        (address as *mut u32).write_volatile(value);
    }
}
fn put(index: usize, value: u32) {
    UART_DEADLINE_RESULT.words[index].store(value, Ordering::Release);
}
fn get(index: usize) -> u32 {
    UART_DEADLINE_RESULT.words[index].load(Ordering::Acquire)
}
struct FaultSink {
    remaining: u32,
}
impl FaultSink {
    fn new() -> Self {
        Self {
            remaining: log::FAULT_POLL_BUDGET,
        }
    }
}
impl output::Sink for FaultSink {
    fn write(&mut self, bytes: &[u8]) -> bool {
        if platform::uart::fault_write_bytes(bytes, &mut self.remaining) {
            true
        } else {
            self.remaining = 0;
            false
        }
    }
}
fn ipsr() -> u32 {
    let value;
    unsafe {
        core::arch::asm!("mrs {0}, ipsr", out(reg) value, options(nostack));
    }
    value
}
fn irq_mask() {
    write(0xE000_E180, 1 << 6);
    write(0xE000_E184, 1 << 6);
    cortex_m::asm::dsb();
    cortex_m::asm::isb();
}
fn irq_open() {
    write(0xE000_E100, 1 << 6);
    write(0xE000_E104, 1 << 6);
    cortex_m::asm::dsb();
    cortex_m::asm::isb();
}

#[entry]
fn main() -> ! {
    let mut cpu = cortex_m::Peripherals::take().unwrap();
    let board = bsp::current::BoardContext::take().unwrap();
    board.emit_boot_banner();
    kernel::configure_systick(
        &mut cpu.SCB,
        &mut cpu.SYST,
        kernel::TickConfig::for_frequency(board.sysclk_hz(), kernel::TICK_HZ).unwrap(),
    )
    .unwrap();
    log::init();
    kernel::init();
    kernel::set_reset_reason(board.reset_reason());
    kernel::init_protection().unwrap();
    let mut policy = PolicyBuilder::<{ task::service_policy::MAX_SERVICE_OBJECTS }, 8>::new();
    policy.define(0, ObjectKind::Clock).unwrap();
    policy.define(1, ObjectKind::Uart).unwrap();
    for operation in [Operation::ClockNow, Operation::ClockSleep] {
        policy.grant(1, CLOCK, operation).unwrap();
    }
    for operation in [
        Operation::UartRead,
        Operation::UartWrite,
        Operation::UartWaitRx,
        Operation::UartWaitTx,
        Operation::UartStats,
    ] {
        policy.grant(1, APP, operation).unwrap();
    }
    let image = unsafe { kernel::BootImage::zeroed_static::<State>(DOMAIN, 1).unwrap() };
    gate::create_boot_system_with_devices(
        &[image],
        &[1],
        policy.finish(),
        &[],
        &[],
        &[gate::UartSpec {
            slot: 1,
            port: gate::UartPort::App,
        }],
    )
    .unwrap();
    // The one-shot trusted entry owns this backing before scheduling starts.
    let stack = unsafe {
        core::slice::from_raw_parts_mut(
            core::ptr::addr_of_mut!(UART_DEADLINE_BLOCKER_STACK).cast::<u32>(),
            512,
        )
    };
    assert_eq!(
        scheduler::create_task_spec(kernel::TaskSpec::trusted(blocker, 0, stack, 0)),
        Ok(2)
    );
    // Cached state diagnostics require a completed stack sample before SVC runs.
    scheduler::prime_stack_samples();
    scheduler::set_trace_hook(Some(trace));
    assert!(!monitor::watchdog_enabled());
    kernel::start_prepared(
        kernel::prepare_start_with_interrupts(&board_policy::REFERENCE_POLICY).unwrap(),
    )
}

fn blocker(_: usize) -> ! {
    loop {
        scheduler::block_current(None);
        while RELEASE.load(Ordering::Acquire) == UNKNOWN
            || !reached(timer::systick::now(), RELEASE.load(Ordering::Acquire))
        {
            cortex_m::asm::wfi();
        }
    }
}
fn actor(s: &'static mut State) -> ! {
    assert!(kernel::is_unprivileged_thread());
    let control;
    let psp;
    unsafe {
        core::arch::asm!("mrs {0}, control", "mov {1}, sp", out(reg) control, out(reg) psp, options(nostack));
    }
    s.control.store(control, Ordering::Release);
    s.psp.store(psp, Ordering::Release);
    let begin = gate::clock_now(CLOCK).unwrap();
    if case().tx() {
        let bytes = unsafe { &mut *s.data.get() };
        bytes.fill(0x5A);
        assert_eq!(gate::uart_write(APP, bytes, Wait::Poll), Ok(512));
        assert_eq!(gate::uart_write(APP, bytes, Wait::Poll), Ok(512));
    } else {
        while s.hardware_ready.load(Ordering::Acquire) == 0 {
            assert!(gate::clock_now(CLOCK).unwrap().wrapping_sub(begin) < contract::PREPARE_LIMIT);
            gate::clock_sleep(CLOCK, 1).unwrap();
        }
        unsafe {
            (*s.data.get())[0] = 0xCC;
        }
    }
    s.hardware_ready.store(2, Ordering::Release);
    let result = match case().kind() {
        Kind::Read => gate::uart_read(
            APP,
            unsafe { &mut (&mut *s.data.get())[..1] },
            Wait::For(WAIT_TICKS),
        ),
        Kind::Write => gate::uart_write(APP, b"EDGE", Wait::For(WAIT_TICKS)),
        Kind::RxReady => gate::uart_wait_rx(APP, Wait::For(WAIT_TICKS)).map(|_| 0),
        Kind::TxReady => gate::uart_wait_tx(APP, 4, Wait::For(WAIT_TICKS)).map(|_| 0),
    };
    let (status, value) = match result {
        Ok(value) => (0, value as u32),
        Err(error) => (error.code as u32, error.detail),
    };
    assert_eq!((status, value), (case().status(), case().value()));
    s.status.store(status, Ordering::Release);
    s.value.store(value, Ordering::Release);
    let now = gate::clock_now(CLOCK).unwrap();
    if case().tx() {
        while gate::uart_stats(APP).unwrap().tx_pending != 0 {
            assert!(gate::clock_now(CLOCK).unwrap().wrapping_sub(now) < contract::DRAIN_LIMIT);
            gate::clock_sleep(CLOCK, 1).unwrap();
        }
    } else {
        if case().kind() != Kind::Read || !case().success() {
            assert_eq!(unsafe { (*s.data.get())[0] }, 0xCC);
            assert_eq!(
                gate::uart_read(APP, unsafe { &mut (&mut *s.data.get())[..1] }, Wait::Poll),
                Ok(1)
            );
            s.recovered.store(1, Ordering::Release);
        }
        assert_eq!(unsafe { (*s.data.get())[0] }, contract::INPUT);
    }
    s.returned.store(1, Ordering::Release);
    loop {
        gate::clock_sleep(CLOCK, 1).unwrap();
    }
}

unsafe extern "C" {
    fn __real___cortexos_syscall(sp: *mut u32, exc: u32);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn __wrap___cortexos_syscall(sp: *mut u32, exc: u32) {
    assert_eq!(ipsr(), 11);
    assert_eq!(exc, 0xFFFF_FFFD);
    assert_eq!(scheduler::current_pid(), Some(1));
    assert!(DOMAIN.stack_contains(sp as usize, 32) && sp as usize & 7 == 0);
    let operation = syscall_abi::operation(unsafe { sp.read_volatile() }).unwrap() as u32;
    if PREPARED.load(Ordering::Acquire) == UNKNOWN {
        assert_eq!(operation, 1);
        irq_mask();
        assert_eq!(
            platform::uart::kernel::stats(UartRole::AppUart).tx_pending,
            0
        );
        PREPARED.store(timer::systick::now(), Ordering::Release);
        assert!(output::armed(
            &mut FaultSink::new(),
            VARIANT,
            contract::operation(case()),
            if case().tx() {
                0
            } else {
                contract::INPUT as u32
            }
        ));
    }
    let target = FRAME.load(Ordering::Acquire) == 0
        && state().hardware_ready.load(Ordering::Acquire) == 2
        && operation == contract::operation(case());
    if target {
        let stats = platform::uart::kernel::stats(UartRole::AppUart);
        assert_eq!(
            (stats.rx_pending, stats.tx_pending),
            (0, if case().tx() { 1024 } else { 0 })
        );
        assert_eq!(read(0xE000_E100) & (1 << 6), 0);
        assert_eq!(read(0xE000_E104) & (1 << 6), 0);
        let now = timer::systick::now();
        let deadline = now.wrapping_add(WAIT_TICKS);
        put(10, UNKNOWN);
        REGISTERED.store(now, Ordering::Release);
        DEADLINE.store(deadline, Ordering::Release);
        RELEASE.store(deadline.wrapping_add(5), Ordering::Release);
        FRAME.store(sp as u32, Ordering::Release);
    }
    unsafe {
        __real___cortexos_syscall(sp, exc);
    }
    if target {
        assert_eq!(gate::probe_wait_snapshot().1, 1);
        assert!(matches!(
            scheduler::task_diagnostics_cached(1).unwrap().state,
            task::tcb::TaskState::Blocked
        ));
        assert!(scheduler::unblock(2));
    }
    if state().returned.load(Ordering::Acquire) == 1 {
        finish();
    }
}

fn trace(event: TraceEvent) {
    if FRAME.load(Ordering::Acquire) == 0 {
        return;
    }
    if event.kind == TraceEventKind::TaskUnblock && event.pid == 1 {
        assert_eq!(
            UART_DEADLINE_RESULT.words[11].fetch_add(1, Ordering::AcqRel),
            0
        );
        put(9, event.tick);
        put(17, ipsr());
        let frame = FRAME.load(Ordering::Acquire) as *const u32;
        assert!(DOMAIN.stack_contains(frame as usize, 32));
        assert_eq!(
            (unsafe { frame.read_volatile() }, unsafe {
                frame.add(1).read_volatile()
            }),
            (case().status(), case().value())
        );
    }
    if event.kind == TraceEventKind::ContextSwitch && event.pid == 1 {
        let _ = UART_DEADLINE_RESULT.words[10].compare_exchange(
            UNKNOWN,
            event.tick,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }
}
mod reference_fixture {
    pub fn probe_fast_irq_in_svc() {}
}
mod uart_fixture {
    pub fn on_tick(now: u32) {
        use super::*;
        if PREPARED.load(Ordering::Acquire) == UNKNOWN {
            return;
        }
        assert!(
            now.wrapping_sub(PREPARED.load(Ordering::Acquire))
                <= contract::PREPARE_LIMIT + WAIT_TICKS + contract::DRAIN_LIMIT + 100
        );
        if !case().tx() && read(UART) & (1 << 5) != 0 {
            assert_eq!(read(UART) & 15, 0);
            let _ =
                state()
                    .hardware_ready
                    .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire);
        }
        let deadline = DEADLINE.load(Ordering::Acquire);
        if FRAME.load(Ordering::Acquire) != 0 && now == case().event(deadline) {
            assert_eq!(EVENT.swap(now, Ordering::AcqRel), UNKNOWN);
            if !case().tx() {
                assert_ne!(read(UART) & (1 << 5), 0);
            } else {
                assert_ne!(read(UART) & (1 << 7), 0);
            }
            irq_open();
        }
    }
}

fn finish() -> ! {
    assert_eq!(
        EVENT.load(Ordering::Acquire),
        case().event(DEADLINE.load(Ordering::Acquire))
    );
    assert_eq!(get(11), 1);
    let before = gate::probe_wait_snapshot();
    kernel::uart_irq(UartRole::AppUart);
    kernel::uart_irq(UartRole::AppUart);
    assert_eq!(before, gate::probe_wait_snapshot());
    let (stats, pending) = before;
    let io = platform::uart::kernel::stats(UartRole::AppUart);
    assert_eq!(
        (
            stats.started,
            stats.granted,
            stats.timed_out,
            stats.failed,
            stats.cancelled,
            pending
        ),
        (
            1,
            u32::from(case().success()),
            u32::from(!case().success()),
            0,
            0,
            0
        )
    );
    assert_eq!((io.rx_pending, io.tx_pending), (0, 0));
    assert_eq!(
        (io.rx_bytes, io.tx_bytes),
        (u32::from(!case().tx()), contract::expected_wire(case()))
    );
    assert_eq!(
        io.rx_errors | io.tx_errors | io.rx_overflows | io.tx_overflows,
        0
    );
    assert_eq!(
        get(9),
        if case().success() {
            DEADLINE.load(Ordering::Acquire).wrapping_sub(1)
        } else {
            DEADLINE.load(Ordering::Acquire)
        }
    );
    assert!(reached(get(10), RELEASE.load(Ordering::Acquire)));
    assert_eq!(state().control.load(Ordering::Acquire), 3);
    assert!(task::fault::RECORD.snapshot().is_none() && !monitor::watchdog_enabled());
    cortex_m::interrupt::disable();
    irq_mask();
    write(0xE000_E010, 0);
    for (index, value) in [
        (0, 0x4358_5552),
        (1, 1),
        (2, VARIANT),
        (3, contract::operation(case())),
        (4, case().edge() as u32),
        (5, WAIT_TICKS),
        (6, REGISTERED.load(Ordering::Acquire)),
        (7, DEADLINE.load(Ordering::Acquire)),
        (8, EVENT.load(Ordering::Acquire)),
        (12, state().status.load(Ordering::Acquire)),
        (13, state().value.load(Ordering::Acquire)),
        (14, FRAME.load(Ordering::Acquire)),
        (15, state().control.load(Ordering::Acquire)),
        (16, state().psp.load(Ordering::Acquire)),
        (18, stats.started),
        (19, stats.granted),
        (20, stats.timed_out),
        (21, stats.failed),
        (22, stats.cancelled),
        (23, pending as u32),
        (24, io.rx_bytes),
        (25, io.tx_bytes),
        (26, io.rx_pending as u32),
        (27, io.tx_pending as u32),
        (28, read(UART)),
        (29, read(UART + 12)),
        (30, read(0xE000_E100)),
        (31, read(0xE000_E104)),
        (32, read(0xE000_ED28)),
        (33, read(0xE000_ED2C)),
        (34, state().recovered.load(Ordering::Acquire)),
    ] {
        put(index, value);
    }
    assert_eq!(UART_DEADLINE_RESULT.status.swap(1, Ordering::AcqRel), 0);
    UART_DEADLINE_RESULT.status.store(2, Ordering::Release);
    assert!(output::result(
        &mut FaultSink::new(),
        &[
            VARIANT,
            get(12),
            get(13),
            get(6),
            get(7),
            get(8),
            get(9),
            get(10),
            get(25),
            get(24)
        ]
    ));
    loop {
        cortex_m::asm::nop();
    }
}
#[panic_handler]
fn panic(info: &core::panic::PanicInfo<'_>) -> ! {
    if gate::is_unprivileged_thread() {
        unsafe {
            core::arch::asm!("udf #0", options(noreturn));
        }
    }
    cortex_m::interrupt::disable();
    irq_mask();
    write(0xE000_E010, 0);
    put(63, info.location().map_or(0, |v| v.line()));
    UART_DEADLINE_RESULT.status.store(3, Ordering::Release);
    let _ = output::failure(&mut FaultSink::new(), get(63));
    loop {
        cortex_m::asm::nop();
    }
}
