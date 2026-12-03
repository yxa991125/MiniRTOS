//! Actual trusted synchronization APIs, using two live scheduler tasks.
use core::sync::atomic::{AtomicU32, Ordering};
use cortex_m_semihosting::hprintln;

use crate::{sync::{event::{Event, EventError}, mutex::{BlockingMutex, IrqMutex, MutexError},
                  semaphore::{Semaphore, SemaphoreError}}, task::{scheduler, tcb::TaskState}, timer::systick};

static SEM: Semaphore<1> = Semaphore::new(0, 1);
static EVENT: Event<1> = Event::new();
static LOCK: BlockingMutex<u32, 1> = BlockingMutex::new(0);
static IRQ_LOCK: IrqMutex<u32> = IrqMutex::new(0);
static PHASE: AtomicU32 = AtomicU32::new(0);

const SEM_GRANT: u32 = 1;
const SEM_LATE: u32 = 2;
const SEM_TIMEOUT: u32 = 3;
const EVENT_GRANT: u32 = 4;
const EVENT_LATE: u32 = 5;
const EVENT_TIMEOUT: u32 = 6;
const LOCK_TAKE: u32 = 7;
const LOCK_GRANT: u32 = 8;
const LOCK_LATE: u32 = 9;
const LOCK_TIMEOUT: u32 = 10;
const LOCK_CLEANUP: u32 = 11;

fn phase(value: u32) {
    assert_eq!(PHASE.swap(value, Ordering::SeqCst), 0);
}

pub fn needs_step() -> bool {
    PHASE.load(Ordering::Acquire) != 0
}

fn expire_high() {
    let before = scheduler::task_diagnostics(1).unwrap();
    assert!(matches!(before.state, TaskState::Sleeping | TaskState::Blocked));
    assert_eq!(before.wake_tick.wrapping_sub(systick::now()), 1);
    scheduler::tick_at(systick::on_tick());
    assert_eq!(scheduler::task_diagnostics(1).unwrap().state, TaskState::Ready);
    // A boosted owner and the expired waiter can have equal priority. The
    // trusted driver yields explicitly; it does not assert a new wake policy.
    scheduler::request_context_switch();
}

pub fn low_step() {
    let selected = PHASE.swap(0, Ordering::SeqCst);
    if selected == 0 { return; }
    assert_eq!(scheduler::current_pid(), Some(2));
    cortex_m::interrupt::free(|_| match selected {
        SEM_GRANT | SEM_LATE => {
            if selected == SEM_LATE { expire_high(); }
            assert!(SEM.release());
            assert_eq!(SEM.available(), 0);
        }
        SEM_TIMEOUT | EVENT_TIMEOUT => expire_high(),
        EVENT_GRANT | EVENT_LATE => {
            if selected == EVENT_LATE { expire_high(); }
            assert_eq!(EVENT.set(), 1);
            EVENT.clear();
        }
        LOCK_TAKE => {
            assert_eq!(LOCK.acquire(None), Ok(()));
            assert_eq!(LOCK.with_owner(|v| *v += 1), Ok(()));
            expire_high();
        }
        LOCK_GRANT | LOCK_LATE => {
            assert_eq!(scheduler::task_priority(2), Some(0));
            if selected == LOCK_LATE { expire_high(); }
            assert_eq!(LOCK.release(), Ok(()));
            assert_eq!(scheduler::task_priority(2), Some(1));
        }
        LOCK_TIMEOUT => {
            assert_eq!(scheduler::task_priority(2), Some(0));
            expire_high();
        }
        LOCK_CLEANUP => {
            assert_eq!(scheduler::task_priority(2), Some(1));
            assert_eq!(LOCK.release(), Ok(()));
            expire_high();
        }
        _ => panic!("unknown trusted synchronization phase"),
    });
}

fn low_owns_lock() {
    phase(LOCK_TAKE);
    scheduler::sleep_ms(1);
    assert_eq!(LOCK.with_owner(|v| *v), Err(MutexError::NotOwner));
    assert_eq!(scheduler::task_priority(2), Some(1));
}

fn passed(name: &str, completed: &mut usize) {
    assert!(!needs_step());
    assert_eq!(scheduler::current_pid(), Some(1));
    assert_eq!(scheduler::task_diagnostics(1).unwrap().state, TaskState::Running);
    *completed += 1;
    hprintln!("PASS trusted-sync {}", name);
}

pub fn run() {
    // Hardware SysTick is off. Blocking still uses real PendSV and thread stacks;
    // the trusted actor advances one production tick at an exact boundary.
    // The preceding live test covers SVC startup and actual SysTick delivery.
    assert!(cortex_m::register::primask::read().is_active());
    assert_eq!(scheduler::current_pid(), Some(1));
    let mut completed = 0;

    assert_eq!(SEM.max(), 1);
    assert!(!SEM.try_acquire());
    assert!(SEM.release());
    assert!(!SEM.release());
    assert!(SEM.try_acquire());
    assert_eq!(Semaphore::<0>::new(0, 1).acquire(Some(1)), Err(SemaphoreError::QueueFull));
    passed("semaphore-poll-capacity", &mut completed);

    phase(SEM_GRANT);
    assert_eq!(SEM.acquire(None), Ok(()));
    assert!(!SEM.try_acquire());
    passed("semaphore-blocked-grant", &mut completed);

    phase(SEM_LATE);
    assert_eq!(SEM.acquire(Some(1)), Ok(()));
    assert!(!SEM.try_acquire());
    passed("semaphore-expired-before-grant", &mut completed);

    phase(SEM_TIMEOUT);
    assert_eq!(SEM.acquire(Some(1)), Err(SemaphoreError::Timeout));
    assert!(SEM.release());
    assert!(SEM.try_acquire());
    assert!(!SEM.try_acquire());
    passed("semaphore-timeout-removes-waiter", &mut completed);

    assert!(!EVENT.try_wait());
    assert_eq!(EVENT.set(), 0);
    assert!(EVENT.is_set());
    assert_eq!(EVENT.wait(Some(1)), Ok(()));
    EVENT.clear();
    assert!(!EVENT.is_set());
    assert_eq!(Event::<0>::new().wait(Some(1)), Err(EventError::QueueFull));
    passed("event-manual-reset-capacity", &mut completed);

    phase(EVENT_GRANT);
    assert_eq!(EVENT.wait(None), Ok(()));
    assert!(!EVENT.is_set());
    passed("event-set-clear-before-resume", &mut completed);

    phase(EVENT_LATE);
    assert_eq!(EVENT.wait(Some(1)), Ok(()));
    assert!(!EVENT.is_set());
    passed("event-expired-before-set", &mut completed);

    phase(EVENT_TIMEOUT);
    assert_eq!(EVENT.wait(Some(1)), Err(EventError::Timeout));
    assert_eq!(EVENT.set(), 0);
    EVENT.clear();
    passed("event-timeout-removes-waiter", &mut completed);

    assert_eq!(LOCK.release(), Err(MutexError::NotOwner));
    assert_eq!(LOCK.acquire(None), Ok(()));
    assert_eq!(LOCK.acquire(Some(1)), Err(MutexError::WouldDeadlock));
    assert_eq!(LOCK.with_owner(|v| *v = 40), Ok(()));
    assert_eq!(LOCK.with_owner(|v| *v), Ok(40));
    assert_eq!(LOCK.release(), Ok(()));
    IRQ_LOCK.lock(|v| *v += 1);
    assert_eq!(IRQ_LOCK.lock(|v| *v), 1);
    passed("mutex-ownership-and-irq-lock", &mut completed);

    low_owns_lock();
    phase(LOCK_GRANT);
    assert_eq!(LOCK.acquire(None), Ok(()));
    assert_eq!(LOCK.with_owner(|v| *v), Ok(41));
    assert_eq!(LOCK.release(), Ok(()));
    passed("mutex-priority-inheritance-handoff", &mut completed);

    low_owns_lock();
    phase(LOCK_LATE);
    assert_eq!(LOCK.acquire(Some(1)), Ok(()));
    assert_eq!(LOCK.with_owner(|v| *v), Ok(42));
    assert_eq!(LOCK.release(), Ok(()));
    passed("mutex-expired-before-handoff", &mut completed);

    low_owns_lock();
    phase(LOCK_TIMEOUT);
    assert_eq!(LOCK.acquire(Some(1)), Err(MutexError::Timeout));
    assert_eq!(scheduler::task_priority(2), Some(1));
    phase(LOCK_CLEANUP);
    scheduler::sleep_ms(1);
    assert_eq!(LOCK.acquire(None), Ok(()));
    assert_eq!(LOCK.with_owner(|v| *v), Ok(43));
    assert_eq!(LOCK.release(), Ok(()));
    passed("mutex-timeout-removes-boost", &mut completed);

    assert_eq!(completed, 12);
    hprintln!("SUMMARY trusted-sync cases=12 completed={}", completed);
}
