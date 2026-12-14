//! Trusted QEMU-only access to the live scheduler. No duplicate kernel state.
use super::*;
use core::cell::Ref;
use cortex_m::peripheral::SCB;

pub const IDLE_PID: usize = super::IDLE_PID;
pub const INVALID_PID: usize = super::INVALID_PID;

pub fn tasks(cs: &CriticalSection) -> Ref<'_, [Option<Tcb>; MAX_TASKS]> {
    TASKS.borrow(cs).borrow()
}

pub fn ready(cs: &CriticalSection) -> Ref<'_, ReadyQueues> {
    READY_QUEUES.borrow(cs).borrow()
}

pub fn wheel(cs: &CriticalSection) -> Ref<'_, TimeoutWheel> {
    TIMEOUT_WHEEL.borrow(cs).borrow()
}

#[cfg(feature = "mpu")]
pub fn samples(cs: &CriticalSection) -> Ref<'_, [stack_sample::Sample; MAX_TASKS]> {
    STACK_SAMPLES.borrow(cs).borrow()
}

pub fn ready_mask() -> u32 {
    READY_MASK.load(Ordering::Relaxed)
}

pub fn started() -> bool {
    SCHED_STARTED.load(Ordering::Relaxed)
}

pub fn boot_pending() -> bool {
    BOOT_PENDING.load(Ordering::Relaxed)
}

pub fn raw_pid() -> usize {
    CURRENT_PID.load(Ordering::Relaxed)
}

pub fn set_raw_pid(pid: usize) {
    CURRENT_PID.store(pid, Ordering::Relaxed);
}

pub fn table_available(cs: &CriticalSection) -> bool {
    TASKS.borrow(cs).try_borrow_mut().is_ok()
}

pub fn with_exclusive_table(cs: &CriticalSection, check: impl FnOnce()) {
    let tasks = TASKS.borrow(cs).borrow_mut();
    check();
    core::hint::black_box(&*tasks);
}

pub fn saved_stack_sane(cs: &CriticalSection, pid: usize) -> Option<bool> {
    tasks(cs)[pid].as_ref().map(|t| stack_pointer_is_sane(t, t.sp))
}

pub fn exit_trap_address() -> usize {
    task_exit_trap as usize
}

pub fn bucket_index(tick: u32) -> usize {
    timeout_bucket_index(tick)
}

// Deterministic cases run with interrupts masked before live scheduling.
pub fn reset() {
    SCHED_STARTED.store(false, Ordering::Relaxed);
    SCB::clear_pendsv();
    init();
}

pub fn select_first() -> usize {
    let pid = free(|cs| {
        let mut tasks = TASKS.borrow(cs).borrow_mut();
        let mut ready = READY_QUEUES.borrow(cs).borrow_mut();
        let pid = ready_pop_highest(&mut ready, &mut tasks).unwrap_or(IDLE_PID);
        tasks[pid].as_mut().unwrap().state = TaskState::Running;
        CURRENT_PID.store(pid, Ordering::Relaxed);
        pid
    });
    SCHED_STARTED.store(true, Ordering::Relaxed);
    pid
}

pub fn wait(pid: usize, blocked: bool) {
    free(|cs| {
        let mut tasks = TASKS.borrow(cs).borrow_mut();
        let mut ready = READY_QUEUES.borrow(cs).borrow_mut();
        let mut wheel = TIMEOUT_WHEEL.borrow(cs).borrow_mut();
        assert!(ready_remove(&mut ready, &mut tasks, pid));
        let t = tasks[pid].as_mut().unwrap();
        t.state = if blocked {
            TaskState::Blocked
        } else {
            TaskState::Sleeping
        };
        t.has_timeout = blocked;
        t.wake_tick = systick::now().wrapping_add(1);
        assert!(timeout_push(&mut wheel, &mut tasks, pid, systick::now()));
    });
}

pub fn set_slice(pid: usize, slice: u32) {
    free(|cs| {
        TASKS.borrow(cs).borrow_mut()[pid]
            .as_mut()
            .unwrap()
            .remaining_slice = slice
    });
}
