//! Real MPU/SVC/SysTick functional replay. Synthetic observer values are not cycles.
use core::sync::atomic::{AtomicU32, Ordering};
use cortex_m_semihosting::hprintln;
use crate::{queue_cost_fixture as fixture, task::{domain::TaskPrivilege, scheduler}};
static SEEN: AtomicU32 = AtomicU32::new(0);

pub fn run() -> ! {
    let mut bytes = [0; 64];
    let mut args = [bytes.as_mut_ptr() as usize, bytes.len()];
    assert_eq!(unsafe { cortex_m_semihosting::syscall1(
        cortex_m_semihosting::nr::GET_CMDLINE, args.as_mut_ptr() as usize) }, 0);
    assert!(args[1] < bytes.len());
    let text = core::str::from_utf8(&bytes[..args[1]]).unwrap();
    let mut words = text.split_ascii_whitespace();
    assert_eq!(words.next(), Some("queue-cost"));
    let id: u32 = words.next().unwrap().parse().unwrap();
    assert!(words.next().is_none());
    assert!(fixture::model::Case::decode(id).is_some());
    fixture::CORTEXOS_QUEUE_COST.selection.store(id, Ordering::Release);
    hprintln!("QUEUE_COST_START case={} samples=8 mpu=true trace_hook=false target_timing=false", id);
    crate::protected_startup::run()
}

pub unsafe fn dispatch(sp: *mut u32, exc: u32) {
    let Some(TaskPrivilege::Protected(d)) = scheduler::current_privilege() else { panic!("trusted caller"); };
    assert_eq!(exc, 0xffff_fffd); assert!(d.stack_contains(sp as usize, 32));
    assert!(cortex_m::register::control::read().npriv().is_unprivileged());
    assert!(!scheduler::has_trace_hook());
    let pid = scheduler::current_pid().unwrap();
    SEEN.fetch_or(1 << pid, Ordering::Relaxed);
    let mask = cortex_m::register::basepri::read();
    let pending = unsafe { (0xE000_ED04 as *const u32).read_volatile() } & (1 << 28);
    unsafe { crate::__real___cortexos_syscall(sp, exc); }
    assert_eq!(cortex_m::register::basepri::read(), mask);
    assert_eq!(unsafe { (0xE000_ED04 as *const u32).read_volatile() } & pending, pending);
}

pub fn on_tick(now: u32) {
    if let Some((svc, masks, ready, failed)) = cortexos_timing_runtime::frozen() {
        panic!("queue fixture window froze at tick {}: failed={} svc_flags={} ready_flags={} mask_flags={:?}",
            now, failed, svc.faults().flags(), ready.faults().flags(),
            masks.map(|b| b.faults().flags()));
    }
    if now < 4000 { return; }
    fixture::verify_complete();
    assert_eq!(SEEN.load(Ordering::Acquire).count_ones(), 5);
    for i in 0..8 {
        let r = fixture::record(i);
        hprintln!("QUEUE_COST_CALL case={} sequence={} payload={} wait_kind={} wait_ticks={} occupied={} receivers={} senders={} due={} expired={} pumps={} status={} outcome={} returned={} phase={} valid={}",
            r.case, r.sequence, r.payload, r.wait_kind, r.wait_ticks, r.occupied,
            r.receivers, r.senders, r.due, r.expired, r.pumps, r.status, r.outcome,
            fixture::returned(i), r.phase, r.valid);
    }
    hprintln!("QUEUE_COST_RESULT case={} samples=8 roles=5 real_waits=true deferred={} source=test-io target_timing=false valid=true",
        fixture::case().id, fixture::CORTEXOS_QUEUE_COST.deferred.load(Ordering::Acquire));
    hprintln!("PASS MPU case=queue-cost functional=true");
    crate::finish(true)
}
