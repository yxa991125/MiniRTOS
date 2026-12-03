//! Trusted argument injection into a real SVC frame, never a new grant or caller.
use crate::{health_io, kernel, reference_app_config::DOMAINS, reference_fixture,
    task::{protection as gate, scheduler, syscall_abi::{self as abi, Operation}}, uart_io};
use core::sync::atomic::{AtomicU32, Ordering};
use cortex_m::interrupt::free;
use cortex_m_semihosting::hprintln;
#[path = "reference_authorization_case.rs"]
mod plan;

static START: AtomicU32 = AtomicU32::new(u32::MAX);
static DONE: AtomicU32 = AtomicU32::new(0);
static RECOVERED: AtomicU32 = AtomicU32::new(0);
static COUNTS: [AtomicU32; 8] = [const { AtomicU32::new(0) }; 8];

unsafe extern "C" { fn __real___cortexos_syscall(sp: *mut u32, exc: u32); }

#[derive(Debug, PartialEq, Eq)]
struct Snapshot {
    wait: (crate::task::wait::WaitStats, usize),
    queues: [u32; 5],
    trace: crate::task::diagnostics::TraceCounters,
    devices: (u32, u32, u8, u32, u32),
    uart: [u32; 9],
    pending: u32,
}

fn snapshot() -> Snapshot {
    let uart = uart_io::app_stats();
    Snapshot { wait: gate::probe_wait_snapshot(), queues: gate::reference_queues(),
        trace: kernel::trace_counters(), devices: health_io::app_stats(),
        uart: [uart.rx_bytes, uart.tx_bytes, uart.rx_overflows, uart.tx_overflows,
            uart.rx_errors, uart.tx_errors, uart.tx_recovers, uart.rx_pending as u32, uart.tx_pending as u32],
        pending: unsafe { (0xE000_ED04 as *const u32).read_volatile() } & (1 << 28) }
}

pub fn active() -> bool { START.load(Ordering::Acquire) != u32::MAX }

pub fn start(now: u32) {
    assert_eq!(START.swap(now, Ordering::AcqRel), u32::MAX);
    for (index, value) in reference_fixture::authorization_progress().into_iter().flatten().enumerate() {
        COUNTS[index].store(value, Ordering::Release);
    }
    hprintln!("REFERENCE_AUTH_START roles=4 cases=5 baseline=true injection=trusted-request-registers prototype=false");
}

// The existing wrapper has already verified caller/frame/MPU and counted the
// original production operation. Denied injections do not count as worker calls.
pub fn exercise(sp: *mut u32, exc: u32) -> bool {
    if !active() || unsafe { sp.read_volatile() } != Operation::HeartbeatOwn.selector() { return false; }
    let pid = scheduler::current_pid().unwrap();
    let role = pid.checked_sub(1).unwrap();
    assert!(role < plan::ROLES);
    if DONE.load(Ordering::Acquire) & (1 << role) != 0 { return false; }
    assert_eq!(exc, 0xFFFF_FFFD);
    assert_eq!(scheduler::current_privilege(), Some(kernel::TaskPrivilege::Protected(DOMAINS[role])));
    assert!(DOMAINS[role].stack_contains(sp as usize, 32));
    let ipsr: u32;
    unsafe { core::arch::asm!("mrs {}, ipsr", out(reg) ipsr, options(nomem, nostack, preserves_flags)); }
    assert_eq!(ipsr, 11);
    scheduler::reference_frame_lookup(sp as usize, role);
    free(|_| {
        let saved: [u32; 8] = core::array::from_fn(|index| unsafe { sp.add(index).read_volatile() });
        for index in 0..plan::CASES {
            let case = plan::case(role, index).unwrap();
            let request = [abi::MAGIC | (abi::VERSION << 8) | case.operation, case.handle, 1, 0];
            for (word, value) in request.into_iter().enumerate() {
                unsafe { sp.add(word).write_volatile(value); }
            }
            let before = snapshot();
            unsafe { __real___cortexos_syscall(sp, exc); }
            assert_eq!(unsafe { sp.read_volatile() }, case.status);
            assert_eq!(unsafe { sp.add(1).read_volatile() }, 0);
            assert_eq!(unsafe { sp.add(2).read_volatile() }, 1);
            assert_eq!(unsafe { sp.add(3).read_volatile() }, 0);
            for (word, expected) in saved.iter().enumerate().skip(4) {
                assert_eq!(unsafe { sp.add(word).read_volatile() }, *expected);
            }
            assert_eq!(snapshot(), before, "denied operation changed observed kernel/device state");
            hprintln!("REFERENCE_AUTH_CASE role={} pid={} index={} operation={} handle={} status={} detail=0 unchanged=true frame_preserved=true valid=true",
                role, pid, index, case.operation, case.handle, case.status);
        }
        for (word, value) in saved.into_iter().enumerate() {
            unsafe { sp.add(word).write_volatile(value); }
        }
    });
    assert_eq!(DONE.fetch_or(1 << role, Ordering::AcqRel) & (1 << role), 0);
    true
}

pub fn returned(sp: *mut u32) {
    let pid = scheduler::current_pid().unwrap();
    let role = pid - 1;
    assert_eq!(unsafe { sp.read_volatile() }, 0);
    assert_eq!(RECOVERED.fetch_or(1 << role, Ordering::AcqRel) & (1 << role), 0);
    hprintln!("REFERENCE_AUTH_RETURN role={} pid={} operation=23 status=0 restored=true valid=true", role, pid);
}

pub fn on_tick(now: u32) {
    let elapsed = now.wrapping_sub(START.load(Ordering::Acquire));
    assert!(elapsed <= plan::DEADLINE, "reference authorization deadline");
    if elapsed < plan::RECOVERY_TICKS { return; }
    assert_eq!(DONE.load(Ordering::Acquire), 15);
    assert_eq!(RECOVERED.load(Ordering::Acquire), 15);
    let progress = reference_fixture::authorization_progress();
    if progress.iter().enumerate().any(|(role, values)| {
        values[0] < COUNTS[role * 2].load(Ordering::Acquire) + 2 ||
            values[1] <= COUNTS[role * 2 + 1].load(Ordering::Acquire)
    }) { return; }
    for (role, values) in progress.into_iter().enumerate() {
        for (kind, value) in values.into_iter().enumerate() {
            assert!(value > COUNTS[role * 2 + kind].load(Ordering::Acquire));
        }
        hprintln!("REFERENCE_AUTH_PROGRESS role={} heartbeat=true yielded=true valid=true", role);
    }
    hprintln!("REFERENCE_AUTH_RESULT roles=4 rejected=20 returned=4 progressed=4 elapsed={} valid=true", elapsed);
    hprintln!("PASS MPU case=reference-app result=0");
    crate::finish(true)
}
