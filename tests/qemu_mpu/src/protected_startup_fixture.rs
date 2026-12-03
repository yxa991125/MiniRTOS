//! Real production startup/runtime with fixed QEMU board I/O and trusted observers.
use crate::{kernel, task::{context::startup, diagnostics::{ResetReason, TraceEvent, TraceEventKind},
    domain::F411_DOMAINS, protection as gate, scheduler}, uart_io::UartRole};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use cortex_m_semihosting::hprintln;
#[path = "../../../src/bsp/f411_interrupt_policy.rs"]
mod f411_policy;
#[path = "../../../src/bsp/f411_boot_banner.rs"]
mod boot_banner;
#[path = "startup_case.rs"]
mod startup_case;
use startup_case::Case;

// QEMU retains all eight priority bits. Keep the production core configuration
// untouched and describe this actual model, rather than silently emulating F411.
static POLICY: kernel::InterruptPolicy = kernel::InterruptPolicy {
    implemented_bits: 8, irqs: f411_policy::POLICY.irqs,
};
static SELECTED: AtomicU32 = AtomicU32::new(u32::MAX);
static STAGE: AtomicU32 = AtomicU32::new(0);
static TRACED: AtomicU32 = AtomicU32::new(0);
static PID_WORD: AtomicU32 = AtomicU32::new(0);
static REJECTED: AtomicU32 = AtomicU32::new(0);
static FIRST_ENTRY: AtomicU32 = AtomicU32::new(0);
static FIRST_SWITCH: AtomicU32 = AtomicU32::new(u32::MAX);
static TICK_SEEN: AtomicBool = AtomicBool::new(false);
static PANIC_ACTIVE: AtomicBool = AtomicBool::new(false);
static LATE_STATE: [AtomicU32; 11] = [const { AtomicU32::new(0) }; 11];
const SENTINEL: u32 = 0xB007_C0DE;
const PENDING: u32 = (1 << 28) | (1 << 26);
fn selected() -> Case { Case::from_index(SELECTED.load(Ordering::Acquire) as u8).unwrap() }
pub fn capacity_limit() -> Option<crate::capacity_program::Limit> {
    match selected() {
        Case::CapacityLines | Case::CapacityReplyTimeout | Case::CapacityAckTimeout => Some(crate::capacity_program::Limit::Lines),
        Case::CapacityBytes => Some(crate::capacity_program::Limit::Bytes),
        _ => None,
    }
}
pub fn delay_reply() -> bool { selected() == Case::CapacityReplyTimeout }
pub fn delay_ack() -> bool { selected() == Case::CapacityAckTimeout }
pub fn defer_fair_sender() -> bool { selected() == Case::FairSenderDeferred }
pub fn joint_load() -> bool { selected() == Case::JointLoad }
pub fn baseline_ack_timeout()->bool {selected()==Case::BaselineAckTimeout}
pub fn bridge_control() -> bool { selected() == Case::BridgeControl }
pub fn slow_tx() -> bool { selected() == Case::SlowTx }
pub fn output_fairness() -> bool { matches!(selected(), Case::OutputFairness | Case::FairSenderDeferred) }
fn step(before: u32, after: u32) {
    assert_eq!(STAGE.compare_exchange(before, after, Ordering::AcqRel, Ordering::Acquire), Ok(before));
}
fn read(address: usize) -> u32 { unsafe { (address as *const u32).read_volatile() } }
fn basepri() -> u32 {
    let value: u32;
    unsafe { core::arch::asm!("mrs {0}, basepri",out(reg) value,options(nostack)); }
    value
}
fn task_count() -> usize {
    let mut ids = [usize::MAX; 8];
    scheduler::list_tasks(&mut ids)
}
fn late_state() -> [u32; 11] {
    let faultmask: u32;
    unsafe { core::arch::asm!("mrs {0}, faultmask", out(reg) faultmask, options(nostack)); }
    // Exclude PRIMASK (our observer owns a critical section), CURRENT/COUNTFLAG
    // (a running injected counter changes them), and read-only active exception bits.
    [basepri(), faultmask, read(0xE000_E010) & 7, read(0xE000_E014),
        read(0xE000_ED0C) & 0x700, read(0xE000_ED1C), read(0xE000_ED20),
        read(0xE000_E100), read(0xE000_E104), read(0xE000_ED04) & PENDING,
        read(0xE000_E204)]
}
fn inject_late(case: Case) {
    unsafe {
        match case {
            Case::LatePrimask => cortex_m::interrupt::disable(),
            Case::LateFaultmask => core::arch::asm!("cpsid f", options(nostack)),
            Case::LateBasepri => core::arch::asm!("msr basepri, {0}", in(reg) 0x80u32, options(nostack)),
            Case::LateSvc => (0xE000_ED1F as *mut u8).write_volatile(0x80),
            Case::LateCounter => (0xE000_E010 as *mut u32).write_volatile(5),
            Case::LateInterrupt => (0xE000_E010 as *mut u32).write_volatile(6),
            Case::LateReload => (0xE000_E014 as *mut u32).write_volatile(159_998),
            Case::LateSource => (0xE000_E010 as *mut u32).write_volatile(0),
            Case::LateIrq => (0xE000_E104 as *mut u32).write_volatile(1),
            _ => panic!("not a late selector"),
        }
    }
    cortex_m::asm::dsb();
    cortex_m::asm::isb();
}
fn late_error(case: Case) -> kernel::StartError {
    use kernel::StartError as Error;
    match case {
        Case::LatePrimask | Case::LateFaultmask | Case::LateBasepri => Error::InterruptsMasked,
        Case::LateSvc => Error::InvalidPriorities,
        Case::LateCounter | Case::LateInterrupt => Error::ClockAlreadyRunning,
        Case::LateReload | Case::LateSource => Error::ClockChanged,
        Case::LateIrq => Error::InvalidInterruptState,
        _ => panic!("not a late selector"),
    }
}
fn arenas(paint: bool) {
    for domain in F411_DOMAINS {
        for word in 0..domain.arena.size / 4 {
            let address = (domain.arena.start as *mut u32).wrapping_add(word);
            unsafe {
                if paint { address.write_volatile(SENTINEL); }
                else { assert_eq!(address.read_volatile(), SENTINEL); }
            }
        }
    }
}
fn argument() -> Case {
    let mut buffer = [0xA5; 64];
    let mut block = [buffer.as_mut_ptr() as usize, buffer.len()];
    let result = unsafe { cortex_m_semihosting::syscall1(
        cortex_m_semihosting::nr::GET_CMDLINE, block.as_mut_ptr() as usize) };
    assert_eq!(result, 0, "semihosting selector unavailable");
    assert_eq!(block[0], buffer.as_mut_ptr() as usize);
    assert!(block[1] < buffer.len() && buffer[block[1]] == 0);
    Case::parse(&buffer[..block[1]]).expect("invalid startup selector")
}
pub fn run() -> ! {
    assert!(!cfg!(feature = "mpu-probe"));
    hprintln!("STARTUP_AUTH probe_compiled=false");
    let case = argument();
    SELECTED.store(case as u32, Ordering::Release);
    assert_eq!(matches!(case,Case::JointLoad|Case::BaselineAckTimeout),cfg!(feature="joint-load"),"wrong startup fixture family");
    arenas(true);
    crate::command_worker_fixture::initialize_boot_guard();
    if case == Case::CoreTaken {
        core::mem::forget(cortex_m::Peripherals::take().unwrap());
    }
    step(0, 1);
    crate::protected_startup::run()
}

pub struct BoardContext;
impl BoardContext {
    #[cfg(feature="timing-hooks")]
    pub fn init_timing(&mut self,_:&mut cortex_m::peripheral::DCB,_:&mut cortex_m::peripheral::DWT) {
        crate::timing_fixture::initialize();
    }
    pub fn take() -> Option<Self> {
        step(1, 2);
        assert_eq!(task_count(), 0);
        assert!(!gate::available());
        assert_eq!(read(0xE000_E104), 0);
        let address = (0xE000_E400usize + 37) as *mut u8;
        unsafe {
            let saved = address.read_volatile();
            address.write_volatile(0xFF);
            cortex_m::asm::dsb();
            assert_eq!(address.read_volatile(), 0xFF, "QEMU eight-bit IRQ policy unsupported");
            address.write_volatile(saved);
        }
        startup::configure_irqs(POLICY.implemented_bits, POLICY.irqs).unwrap();
        unsafe { (0xE000_E104 as *mut u32).write_volatile((1 << 5) | (1 << 6)); }
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
        if selected() == Case::MissingUart { crate::uart_io::set_ready(UartRole::AppUart, false); }
        if selected() == Case::MissingLed { crate::health_io::set_controls_ready(false, true); }
        Some(Self)
    }
    pub fn emit_boot_banner(&self) {
        step(2, 3);
        let banner = boot_banner::render("software", boot_banner::Snapshot {
            msp: cortex_m::register::msp::read(), psp: cortex_m::register::psp::read(),
            vtor: read(0xE000_ED08), pendsv: 0x0800_4321, systick: 0x0800_ABCD,
            cpu_hz: 160_000_000,
        }).unwrap();
        assert!(banner.as_bytes().starts_with(b"boot ok (F411)\nreset=software\nMSP=0x2001"));
        assert!(banner.as_bytes().ends_with(b"VEC PendSV=0x08004321 SysTick=0x0800abcd\ncpu=160000000Hz\n"));
        hprintln!("STARTUP_TARGET priority_bits=8 product_bits=4 test_io=true timing=logical");
    }
    pub fn sysclk_hz(&self) -> u32 {
        step(3, 4);
        if selected() == Case::BadClock { 0 } else { 160_000_000 }
    }
    pub fn reset_reason(&self) -> ResetReason { step(6, 7); ResetReason::Software }
    pub fn interrupt_policy(&self) -> &'static kernel::InterruptPolicy {
        step(8, 9);
        if selected() == Case::BadPolicy { &f411_policy::POLICY } else { &POLICY }
    }
}
pub fn core_configured() {
    step(4, 5);
    assert_eq!(read(0xE000_E010) & 7, 4);
    assert_eq!(read(0xE000_E014), 159_999);
    assert_eq!((read(0xE000_ED20) >> 16) & 0xFFFF, 0xFEFF);
    assert_eq!(task_count(), 0);
}
pub fn kernel_initialized() {
    step(5, 6);
    assert_eq!(task_count(), 1);
    assert_eq!(crate::monitor::reset_reason(), ResetReason::Unknown);
    assert!(!gate::available());
    scheduler::set_trace_hook(Some(trace));
}
pub fn reset_installed() {
    step(7, 8);
    assert_eq!(crate::monitor::reset_reason(), ResetReason::Software);
}
pub fn protection_initialized(ok: bool) {
    step(9, 10);
    assert!(ok && gate::available());
    assert!(read(0xE000_ED90) >> 8 & 255 >= 3);
    assert_ne!(read(0xE000_ED94) & 1, 0);
}
pub fn prepared(result: &Result<kernel::PreparedStart, kernel::StartError>) {
    step(10, 11);
    if selected() == Case::BadPolicy {
        assert!(matches!(result, Err(kernel::StartError::InvalidPriorities)));
        REJECTED.store(1, Ordering::Release);
    } else { assert!(result.is_ok()); }
}
// Only record a few scalars in the active register frame. Heavy observations
// run in before_start, after the real register/commit stack has returned.
pub fn created<const N: usize>(result: &Result<[usize; N], gate::BootError>) {
    step(11, 12);
    match result {
        Ok(ids) => {
            assert_eq!(N, 5);
            PID_WORD.store(ids[0] as u32 | (ids[1] as u32) << 3 | (ids[2] as u32) << 6
                | (ids[3] as u32) << 9 | (ids[4] as u32) << 12, Ordering::Release);
        }
        Err(error) => {
            assert!(matches!(selected(), Case::MissingUart | Case::MissingLed));
            assert_eq!(*error, gate::BootError::Services(gate::InstallError::InvalidResource));
            REJECTED.store(2, Ordering::Release);
        }
    }
}
pub fn before_start(prepared: &kernel::PreparedStart) {
    step(12, 13);
    assert!(selected().failure_stage().is_none() || selected().is_late());
    prepared.check_interrupts().unwrap();
    prepared.check_commit().unwrap();
    let word = PID_WORD.load(Ordering::Acquire);
    let pids = core::array::from_fn(|i| ((word >> (i * 3)) & 7) as usize);
    assert_eq!(pids, [1, 2, 3, 4, 5]);
    let ids = crate::protected_app_config::TaskIds::new(pids).unwrap();
    crate::command_worker_fixture::observe_registered(ids);
    assert_eq!(TRACED.load(Ordering::Acquire), ids.members());
    assert_eq!(task_count(), 6);
    assert!(gate::probe_services_installed());
    #[cfg(feature="timing-hooks")]
    assert!(gate::timing_sender_accept());
    assert_eq!(crate::uart_io::claimed_mask(), 3);
    assert!(crate::monitor::watchdog_enabled());
    assert_eq!(crate::health_io::watchdog_start_attempts(), 1);
    assert_eq!(crate::health_io::app_stats().3, 1);
    assert_eq!(crate::timer::systick::now(), 0);
    assert_eq!(read(0xE000_E010) & 7, 4);
    crate::task::image::assert_production_bindings(ids);
    FIRST_ENTRY.store(first_entry(), Ordering::Release);
    assert!(crate::command_worker_fixture::boot_guard_intact());
    if selected() == Case::Pending || selected().is_late() {
        unsafe { (0xE000_ED04 as *mut u32).write_volatile(PENDING); }
        cortex_m::asm::dsb();
        cortex_m::asm::isb();
        prepared.check_interrupts().unwrap();
        assert_eq!(read(0xE000_ED04) & PENDING, PENDING);
        assert_eq!(scheduler::trace_counters().context_switches, 0);
        assert_eq!(crate::timer::systick::now(), 0);
        if selected().is_late() {
            step(13, 14);
            inject_late(selected());
            for (target, value) in LATE_STATE.iter().zip(late_state()) { target.store(value, Ordering::Release); }
            let incoming = cortex_m::register::primask::read().is_active();
            assert_eq!(prepared.check_commit(), Err(late_error(selected())));
            assert_eq!(cortex_m::register::primask::read().is_active(), incoming);
            for (saved, value) in LATE_STATE.iter().zip(late_state()) { assert_eq!(saved.load(Ordering::Acquire), value); }
            hprintln!("STARTUP_LATE_INJECT index={} tick=0 switches=0 pending=true", selected() as u8);
        } else { hprintln!("STARTUP_PENDING_ARMED tick=0 switches=0 preserved=true"); }
    } else { crate::task::image::assert_headers_unchanged(); }
}
#[inline(never)]
fn first_entry() -> u32 { crate::protected_boot::images().unwrap()[0].trampoline as usize as u32 }
fn trace(event: TraceEvent) {
    #[cfg(feature = "joint-load")]
    crate::baseline_ack_fixture::trace(event);
    #[cfg(not(any(feature="joint-load",feature="timing-hooks")))]
    crate::rpc_timing::trace(event);
    #[cfg(not(any(feature="joint-load",feature="timing-hooks")))]
    crate::slow_tx_fixture::trace(event);
    #[cfg(feature="joint-load")]
    crate::joint_load_fixture::trace(event);
    if event.kind == TraceEventKind::TaskCreate {
        assert!((1..=5).contains(&event.pid));
        TRACED.fetch_or(1 << event.pid, Ordering::AcqRel);
    }
    if selected() == Case::Pending && event.kind == TraceEventKind::ContextSwitch
        && FIRST_SWITCH.load(Ordering::Acquire) == u32::MAX {
        assert!(startup::completed());
        assert_eq!(basepri(), 0);
        assert_eq!(scheduler::trace_counters().pendsv_requests, 0);
        let sp = cortex_m::register::psp::read() as usize;
        assert_eq!(sp, F411_DOMAINS[1].stack.end().unwrap() - 32);
        assert_eq!(read(sp), F411_DOMAINS[1].arena.start as u32);
        assert_eq!(read(sp + 24) & !1, FIRST_ENTRY.load(Ordering::Acquire) & !1);
        crate::task::image::assert_headers_unchanged();
        FIRST_SWITCH.store(event.tick, Ordering::Release);
    }
}
pub fn on_tick() {
    #[cfg(feature = "joint-load")]
    crate::baseline_ack_fixture::on_tick(crate::timer::systick::now());
    crate::msp_fixture::observe(crate::timer::systick::now());
    if !TICK_SEEN.swap(true, Ordering::AcqRel) {
        assert_eq!(STAGE.load(Ordering::Acquire), 13);
        assert!(startup::completed());
        assert_eq!(basepri(), 0);
    }
}
pub fn success_receipt() -> bool {
    crate::msp_fixture::receipt();
    #[cfg(not(feature="timing-hooks"))]
    crate::rpc_timing::dump();
    let pending = selected() == Case::Pending;
    let valid = selected().failure_stage().is_none() && STAGE.load(Ordering::Acquire) == 13
        && TICK_SEEN.load(Ordering::Acquire) && startup::completed()
        && crate::task::image::bindings_verified() && basepri() == 0
        && (!pending || FIRST_SWITCH.load(Ordering::Acquire) != u32::MAX)
        && crate::monitor::reset_reason() == ResetReason::Software;
    hprintln!("PROTECTED_STARTUP_RESULT index={} name={} stage=13 tasks=5 members=62 live=6 priority_bits=8 pending={} completed={} valid={}",
        selected() as u8, selected().name(), pending, startup::completed(), valid);
    valid
}
pub fn on_panic(info: &core::panic::PanicInfo<'_>) -> ! {
    if PANIC_ACTIVE.swap(true, Ordering::AcqRel) { crate::finish(false); }
    #[cfg(not(feature="timing-hooks"))]
    crate::rpc_timing::dump();
    let case = Case::from_index(SELECTED.load(Ordering::Acquire) as u8);
    let stage = STAGE.load(Ordering::Acquire);
    let late = case.is_some_and(Case::is_late);
    let expected_file = info.location().is_some_and(|location| {
        if late { location.file().ends_with("cortex_m/startup.rs") || location.file().ends_with("cortex_m\\startup.rs") }
        else { location.file().ends_with("protected_startup.rs") }
    });
    if case.and_then(Case::failure_stage) != Some(stage) || !expected_file {
        hprintln!("FAIL unexpected startup stop stage={}: {}", stage, info);
        crate::finish(false);
    }
    cortex_m::interrupt::disable();
    let exception: u32;
    unsafe { core::arch::asm!("mrs {0}, ipsr",out(reg) exception,options(nostack)); }
    assert_eq!(exception, 0);
    assert_eq!(cortex_m::register::control::read().bits() & 3, 0);
    if late {
        scheduler::assert_startup_selected_not_armed();
        assert_eq!(task_count(), 6);
        assert!(gate::probe_services_installed());
        assert_eq!(TRACED.load(Ordering::Acquire), 62);
        assert_ne!(PID_WORD.load(Ordering::Acquire), 0);
        assert_eq!(gate::probe_wait_snapshot().1, 0);
        assert_eq!(crate::uart_io::claimed_mask(), 3);
        assert_eq!(crate::health_io::app_stats(), (0, 0, 0, 1, 0));
        assert_eq!(crate::health_io::watchdog_start_attempts(), 1);
        assert_eq!(crate::timer::systick::now(), 0);
        assert_eq!(scheduler::trace_counters().context_switches, 0);
        assert!(!TICK_SEEN.load(Ordering::Acquire) && !startup::completed());
        assert_eq!(read(0xE000_ED04) & PENDING, PENDING);
        for (saved, value) in LATE_STATE.iter().zip(late_state()) { assert_eq!(saved.load(Ordering::Acquire), value); }
        assert!(crate::command_worker_fixture::boot_guard_intact());
        crate::task::image::assert_headers_unchanged();
        hprintln!("APP_BOOT_IDENTITIES command=1 rx=2 tx=3 health=4 sender=5 members=62");
        let case = case.unwrap();
        hprintln!("PROTECTED_STARTUP_LATE_REJECT index={} name={} stage=14 live=6 selected=1 published=5 starts=1 feeds=0 tick=0 switches=0 pending=true unchanged=true valid=true", case as u8, case.name());
        hprintln!("PASS MPU case=protected-startup expected-late-rejection={}", case as u8);
        crate::finish(true);
    }
    assert_eq!(task_count(), if stage >= 6 { 1 } else { 0 });
    if stage >= 6 { scheduler::assert_startup_unpublished(); }
    assert!(!gate::probe_services_installed());
    assert_eq!(TRACED.load(Ordering::Acquire), 0);
    assert_eq!(PID_WORD.load(Ordering::Acquire), 0);
    assert_eq!(gate::probe_wait_snapshot().1, 0);
    assert_eq!(crate::uart_io::claimed_mask(), 0);
    assert_eq!(crate::health_io::app_stats(), (0, 0, 0, 0, 0));
    assert_eq!(crate::health_io::watchdog_start_attempts(), 0);
    assert_eq!(crate::timer::systick::now(), 0);
    assert_eq!(read(0xE000_E010) & 3, 0);
    assert!(!startup::completed());
    assert_eq!(basepri(), if stage == 12 { 0xFE } else { 0 });
    assert_eq!(REJECTED.load(Ordering::Acquire), if stage == 12 { 2 } else if stage == 11 { 1 } else { 0 });
    arenas(false);
    assert!(crate::command_worker_fixture::boot_guard_intact());
    let case = case.unwrap();
    hprintln!("PROTECTED_STARTUP_REJECT index={} name={} stage={} arena_words=14336 live={} claimed=0 starts=0 traces=0 waits=0 tick=0 valid=true",
        case as u8, case.name(), stage, task_count());
    hprintln!("PASS MPU case=protected-startup expected-rejection={}", case as u8);
    crate::finish(true)
}
