//! Real timer orchestration with serialized host critical sections, not IRQ timing.
#![allow(dead_code)]
extern crate self as cortex_m;

use std::cell::Cell;
use std::sync::{Mutex as HostMutex, atomic::{AtomicU32, Ordering}};

thread_local! { static CRITICAL_DEPTH: Cell<usize> = const { Cell::new(0) }; }
static TEST_LOCK: HostMutex<()> = HostMutex::new(());
static EVENTS: HostMutex<Vec<usize>> = HostMutex::new(Vec::new());
static NOW: AtomicU32 = AtomicU32::new(0);
static CRITICAL_ENTRIES: AtomicU32 = AtomicU32::new(0);

pub mod interrupt {
    use std::marker::PhantomData;
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    pub struct CriticalSection(PhantomData<*mut ()>);
    pub struct Mutex<T>(T);
    // Opaque, non-Send tokens exist only while the global host lock is held.
    unsafe impl<T: Send> Sync for Mutex<T> {}
    impl<T> Mutex<T> {
        pub const fn new(value: T) -> Self { Self(value) }
        pub fn borrow<'cs>(&'cs self, _: &'cs CriticalSection) -> &'cs T { &self.0 }
    }
    pub fn free<R>(f: impl FnOnce(&CriticalSection) -> R) -> R {
        let _guard = LOCK.lock().unwrap();
        crate::CRITICAL_ENTRIES.fetch_add(1, crate::Ordering::Relaxed);
        crate::CRITICAL_DEPTH.with(|depth| { assert_eq!(depth.get(), 0); depth.set(1); });
        struct Exit;
        impl Drop for Exit {
            fn drop(&mut self) { crate::CRITICAL_DEPTH.with(|depth| depth.set(0)); }
        }
        let _exit = Exit;
        f(&CriticalSection(PhantomData))
    }
}
mod task {
    pub mod critical { pub use crate::interrupt::free; }
}
mod timer {
    pub mod systick {
        pub fn now() -> u32 { crate::NOW.load(crate::Ordering::Relaxed) }
        pub fn ms_to_ticks(ms: u32) -> u32 { ms }
    }
    pub mod soft_timer { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../crates/cortexos-core/src/timer/soft_timer.rs")); }
}
use timer::soft_timer as timers;

fn reset(now: u32) {
    NOW.store(now, Ordering::Relaxed);
    EVENTS.lock().unwrap().clear();
    timers::init();
}
fn record(value: usize) {
    CRITICAL_DEPTH.with(|depth| assert_eq!(depth.get(), 0, "callback executed inside critical section"));
    EVENTS.lock().unwrap().push(value);
}
fn events() -> Vec<usize> { EVENTS.lock().unwrap().clone() }

#[test]
fn empty_dispatch_and_cancelled_timer_never_call_back() {
    let _test = TEST_LOCK.lock().unwrap();
    reset(100);
    for _ in 0..100 { timers::dispatch(); }
    let id = timers::start_oneshot(10, record, 7).unwrap();
    assert!(timers::cancel(id));
    assert!(!timers::cancel(id));
    assert!(!timers::cancel(timers::MAX_TIMERS));
    timers::on_tick(110);
    timers::dispatch();
    assert!(events().is_empty());
}

#[test]
fn empty_dispatch_does_not_enter_the_heavy_critical_path() {
    let _test = TEST_LOCK.lock().unwrap();
    reset(0);
    let before = CRITICAL_ENTRIES.load(Ordering::Relaxed);
    for _ in 0..100 { timers::dispatch(); }
    assert_eq!(CRITICAL_ENTRIES.load(Ordering::Relaxed), before);
    assert!(timers::start_oneshot(0, record, 5).is_some());
    timers::on_tick(0);
    timers::dispatch();
    assert_eq!(events(), [5]);
    let after = CRITICAL_ENTRIES.load(Ordering::Relaxed);
    timers::dispatch();
    assert_eq!(CRITICAL_ENTRIES.load(Ordering::Relaxed), after);
}

#[test]
fn oneshots_keep_fifo_order_and_deadline_boundary() {
    let _test = TEST_LOCK.lock().unwrap();
    reset(100);
    for value in [30, 10, 20] { assert!(timers::start_oneshot(10, record, value).is_some()); }
    timers::on_tick(109);
    timers::dispatch();
    assert!(events().is_empty());
    timers::on_tick(110);
    timers::dispatch();
    assert_eq!(events(), [30, 10, 20]);
    timers::on_tick(110);
    timers::dispatch();
    assert_eq!(events(), [30, 10, 20]);
}

#[test]
fn full_pending_queue_retains_expired_timers_for_later_retry() {
    let _test = TEST_LOCK.lock().unwrap();
    reset(0);
    for value in 0..timers::MAX_TIMERS { assert!(timers::start_oneshot(1, record, value).is_some()); }
    assert!(timers::start_oneshot(1, record, usize::MAX).is_none());
    timers::on_tick(1);
    NOW.store(1, Ordering::Relaxed);
    for value in timers::MAX_TIMERS..2*timers::MAX_TIMERS {
        assert!(timers::start_oneshot(1, record, value).is_some());
    }
    timers::on_tick(2);
    timers::dispatch();
    assert_eq!(events(), (0..timers::MAX_PENDING).collect::<Vec<_>>());
    timers::on_tick(2);
    timers::dispatch();
    assert_eq!(events(), (0..2*timers::MAX_TIMERS).collect::<Vec<_>>());
    timers::on_tick(2);
    timers::dispatch();
    assert_eq!(events().len(), 2*timers::MAX_TIMERS);
}

#[test]
fn periodic_wrap_and_cancellation_preserve_existing_semantics() {
    let _test = TEST_LOCK.lock().unwrap();
    reset(u32::MAX-4);
    assert!(timers::start_periodic(0, record, 99).is_none());
    let id = timers::start_periodic(10, record, 42).unwrap();
    timers::on_tick(4);
    timers::dispatch();
    assert!(events().is_empty());
    timers::on_tick(5);
    timers::dispatch();
    timers::on_tick(15);
    timers::on_tick(15);
    timers::dispatch();
    assert_eq!(events(), [42, 42]);
    assert!(timers::cancel(id));
    timers::on_tick(25);
    timers::dispatch();
    assert_eq!(events(), [42, 42]);
}

fn reenter(value: usize) {
    record(value);
    assert!(timers::start_oneshot(0, record, value+1).is_some());
    timers::on_tick(0);
    timers::dispatch();
}
#[test]
fn callbacks_can_reenter_without_a_retained_borrow_or_mask() {
    let _test = TEST_LOCK.lock().unwrap();
    reset(0);
    assert!(timers::start_oneshot(0, reenter, 70).is_some());
    timers::on_tick(0);
    timers::dispatch();
    assert_eq!(events(), [70, 71]);
}

fn panic_callback(value: usize) { record(value); panic!("timer-test-panic"); }
#[test]
fn callback_unwind_does_not_lose_the_next_queued_item() {
    let _test = TEST_LOCK.lock().unwrap();
    reset(0);
    assert!(timers::start_oneshot(0, panic_callback, 80).is_some());
    assert!(timers::start_oneshot(0, record, 81).is_some());
    timers::on_tick(0);
    assert!(std::panic::catch_unwind(timers::dispatch).is_err());
    timers::dispatch();
    assert_eq!(events(), [80, 81]);
}

#[test]
fn cancellation_after_enqueue_does_not_retract_an_existing_callback() {
    let _test = TEST_LOCK.lock().unwrap();
    reset(0);
    let id = timers::start_oneshot(0, record, 90).unwrap();
    timers::on_tick(0);
    assert!(!timers::cancel(id));
    timers::dispatch();
    assert_eq!(events(), [90]);
}

#[test]
fn trusted_initialization_clears_both_pending_and_registered_timers() {
    let _test = TEST_LOCK.lock().unwrap();
    reset(0);
    assert!(timers::start_oneshot(0, record, 100).is_some());
    assert!(timers::start_oneshot(10, record, 101).is_some());
    timers::on_tick(0);
    timers::init();
    timers::dispatch();
    timers::on_tick(10);
    timers::dispatch();
    assert!(events().is_empty());
}
