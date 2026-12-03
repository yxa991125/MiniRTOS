use super::*;
use cortex_m::peripheral::SCB;
use cortex_m_semihosting::hprintln;

#[repr(align(8))]
struct FixtureStack([u32; 512]);
static mut STACKS: [FixtureStack; 4] = [const { FixtureStack([0; 512]) }; 4];
static GAPS: AtomicU32 = AtomicU32::new(0);
pub const DETERMINISTIC_CASES: usize = 13;

pub fn gap_count() -> u32 {
    GAPS.load(Ordering::Relaxed)
}

fn entry(_: usize) -> ! {
    panic!("a deterministic fixture must never execute");
}

fn create(index: usize, priority: u8) -> usize {
    // Run with interrupts masked; reset() drops all old TCBs before stack reuse.
    let stack = unsafe { &mut (*core::ptr::addr_of_mut!(STACKS))[index].0 };
    create_task(entry, 0, stack, priority).unwrap()
}

fn reset() {
    SCHED_STARTED.store(false, Ordering::Relaxed);
    SCB::clear_pendsv();
    init();
}

fn select_first() -> usize {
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

fn wait(pid: usize, blocked: bool) {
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

fn set_slice(pid: usize, slice: u32) {
    free(|cs| {
        TASKS.borrow(cs).borrow_mut()[pid]
            .as_mut()
            .unwrap()
            .remaining_slice = slice
    });
}

fn pending() -> bool {
    unsafe { (*SCB::PTR).icsr.read() & (1 << 28) != 0 }
}

fn switch_if_pending() -> usize {
    if pending() {
        let sp = free(|cs| {
            TASKS.borrow(cs).borrow()[CURRENT_PID.load(Ordering::Relaxed)]
                .as_ref()
                .unwrap()
                .sp
        });
        SCB::clear_pendsv();
        assert!(!context_switch(sp).is_null());
    }
    CURRENT_PID.load(Ordering::Relaxed)
}

fn check_queues() {
    free(|cs| {
        let tasks = TASKS.borrow(cs).borrow();
        let ready = READY_QUEUES.borrow(cs).borrow();
        let wheel = TIMEOUT_WHEEL.borrow(cs).borrow();
        let mut mask = 0;
        let mut seen_ready = [false; MAX_TASKS];
        let mut seen_timeout = [false; MAX_TASKS];
        for prio in 0..MAX_PRIORITY {
            let mut prev = None;
            let mut cursor = ready.heads[prio];
            let mut count = 0;
            while let Some(pid) = cursor {
                assert!(!seen_ready[pid]);
                seen_ready[pid] = true;
                let t = tasks[pid].as_ref().unwrap();
                assert_eq!(t.state, TaskState::Ready);
                assert_eq!(t.priority as usize, prio);
                assert_eq!(t.ready_prev, prev);
                assert!(t.in_ready_queue);
                prev = Some(pid);
                cursor = t.ready_next;
                count += 1;
            }
            assert_eq!(ready.tails[prio], prev);
            assert_eq!(ready.counts[prio], count);
            if count > 0 {
                mask |= 1 << prio;
            }
        }
        assert_eq!(READY_MASK.load(Ordering::Relaxed), mask);
        for bucket in 0..TIMEOUT_WHEEL_SIZE {
            let mut prev = None;
            let mut cursor = wheel.heads[bucket];
            while let Some(pid) = cursor {
                assert!(!seen_timeout[pid]);
                seen_timeout[pid] = true;
                let t = tasks[pid].as_ref().unwrap();
                assert!(t.in_timeout_queue);
                assert_eq!(timeout_bucket_index(t.wake_tick), bucket);
                assert_eq!(t.timeout_prev, prev);
                prev = Some(pid);
                cursor = t.timeout_next;
            }
            assert_eq!(wheel.tails[bucket], prev);
        }
        for (pid, slot) in tasks.iter().enumerate() {
            if let Some(t) = slot {
                assert_eq!(t.pid, pid);
                assert_eq!(t.in_ready_queue, seen_ready[pid]);
                assert_eq!(t.in_timeout_queue, seen_timeout[pid]);
                if pid != IDLE_PID {
                    assert_eq!(t.state == TaskState::Ready, seen_ready[pid]);
                }
                match t.state {
                    TaskState::Sleeping => assert!(seen_timeout[pid]),
                    TaskState::Blocked => assert_eq!(t.has_timeout, seen_timeout[pid]),
                    TaskState::Ready | TaskState::Running => assert!(!seen_timeout[pid]),
                }
                // Idle's state is not reset when switched out in current code.
                if pid != IDLE_PID && t.state == TaskState::Running {
                    assert_eq!(CURRENT_PID.load(Ordering::Relaxed), pid);
                }
            }
        }
    });
}

fn case(name: &str, priority: u8, peer: bool, slice: u32, blocked: bool) {
    reset();
    let current = create(0, 1);
    let peer_pid = peer.then(|| create(1, 1));
    let sleeper = create(2, priority);
    wait(sleeper, blocked);
    assert_eq!(select_first(), current);
    set_slice(current, slice);
    check_queues();
    tick_at(systick::on_tick());
    let actual_pending = pending();
    let expected_pending = slice == 1 || priority < 1;
    if !cfg!(feature = "contract") {
        assert_eq!(actual_pending, expected_pending);
    }
    assert_eq!(trace_counters().timeout_expirations, 1);
    assert_eq!(trace_counters().pendsv_requests, u32::from(actual_pending));
    let t = task_diagnostics(sleeper).unwrap();
    assert_eq!(t.state, TaskState::Ready);
    assert_eq!(t.remaining_slice, DEFAULT_TIME_SLICE_TICKS);
    assert_eq!(t.wake_tick, 0);
    assert!(!t.has_timeout);
    check_queues();
    let expected_next = if !expected_pending {
        current
    } else if priority < 1 {
        sleeper
    } else {
        peer_pid.unwrap_or(if priority == 1 { sleeper } else { current })
    };
    let actual_next = switch_if_pending();
    if !cfg!(feature = "contract") {
        assert_eq!(actual_next, expected_next);
    }
    assert_eq!(
        task_diagnostics(current).unwrap().remaining_slice,
        if slice == 1 {
            DEFAULT_TIME_SLICE_TICKS
        } else {
            slice - 1
        }
    );
    check_queues();
    let gap = actual_pending != expected_pending || actual_next != expected_next;
    if gap {
        GAPS.fetch_add(1, Ordering::Relaxed);
        hprintln!(
            "CONTRACT_GAP {}: pending actual={} expected={} next actual={} expected={}",
            name,
            actual_pending,
            expected_pending,
            actual_next,
            expected_next
        );
    }
    hprintln!(
        "{} {}: pending={} next={} remaining={}",
        if cfg!(feature = "contract") && gap {
            "CONTRACT_FAIL"
        } else {
            "PASS"
        },
        name,
        actual_pending,
        actual_next,
        task_diagnostics(current).unwrap().remaining_slice
    );
    if !gap && priority == 1 && slice > 1 {
        // A same-priority wakeup must defer, but not prevent the next rotation.
        for _ in 0..slice - 2 {
            tick_at(systick::on_tick());
            assert!(!pending());
            assert_eq!(CURRENT_PID.load(Ordering::Relaxed), current);
            check_queues();
        }
        assert_eq!(task_diagnostics(current).unwrap().remaining_slice, 1);
        tick_at(systick::on_tick());
        assert!(pending());
        assert_eq!(switch_if_pending(), peer_pid.unwrap_or(sleeper));
        assert_eq!(
            task_diagnostics(current).unwrap().remaining_slice,
            DEFAULT_TIME_SLICE_TICKS
        );
        check_queues();
        hprintln!("PASS continuation {}: rotated only at slice expiry", name);
    }
}

fn wake_case(name: &str, priority: u8, peer: bool, existing: bool) {
    reset();
    let current = create(0, 1);
    let peer_pid = peer.then(|| create(1, 1));
    let waiter = create(2, priority);
    wait(waiter, true);
    assert_eq!(select_first(), current);
    set_slice(current, 5);
    if existing { request_context_switch(); }
    assert!(unblock(waiter));
    let actual_pending = pending();
    let requests = trace_counters().pendsv_requests;
    let expected_pending = existing || priority < 1;
    let expected_next = if priority < 1 { waiter }
        else if existing { peer_pid.unwrap() } else { current };
    check_queues();
    let awake = task_diagnostics(waiter).unwrap();
    assert_eq!(awake.state, TaskState::Ready);
    assert!(!awake.has_timeout);
    assert_eq!(awake.wake_tick, 0);
    assert!(!unblock(waiter));
    assert_eq!(pending(), actual_pending);
    assert_eq!(trace_counters().pendsv_requests, requests);
    check_queues();
    let actual_next = switch_if_pending();
    assert_eq!(task_diagnostics(current).unwrap().remaining_slice, 5);
    check_queues();
    let gap = actual_pending != expected_pending || actual_next != expected_next
        || requests != u32::from(expected_pending);
    if gap {
        GAPS.fetch_add(1, Ordering::Relaxed);
        hprintln!("CONTRACT_GAP wake-{}: pending={}/{} next={}/{} requests={}/{}", name,
            actual_pending, expected_pending, actual_next, expected_next, requests, u32::from(expected_pending));
    }
    hprintln!("{} trusted-wakeup {}", if gap { "CONTRACT_FAIL" } else { "PASS" }, name);
}

pub fn run() {
    assert!(!cortex_m::register::primask::read().is_active());
    case("higher-sleep", 0, false, 5, false);
    case("equal-sleep", 1, false, 5, false);
    case("lower-sleep", 3, false, 5, false);
    case("lower-with-peer", 3, true, 5, false);
    case("equal-and-slice-expiry", 1, false, 1, false);
    case("higher-blocked-timeout", 0, false, 5, true);
    case("equal-blocked-timeout", 1, false, 5, true);
    case("lower-blocked-timeout", 3, false, 5, true);

    reset();
    let current = create(0, 1);
    assert_eq!(select_first(), current);
    tick_at(systick::on_tick());
    assert!(!pending());
    assert_eq!(task_diagnostics(current).unwrap().remaining_slice, 9);
    check_queues();
    hprintln!("PASS no-expiry: pending=false next={}", current);

    reset();
    let sleeper = create(0, 3);
    wait(sleeper, false);
    assert_eq!(select_first(), IDLE_PID);
    tick_at(systick::on_tick());
    assert!(pending());
    assert_eq!(switch_if_pending(), sleeper);
    check_queues();
    hprintln!(
        "PASS idle-wakeup: next={} idle_state={:?}",
        sleeper,
        task_diagnostics(IDLE_PID).unwrap().state
    );

    reset();
    let current = create(0, 2);
    let lower = create(1, 3);
    let higher = create(2, 0);
    wait(lower, false);
    wait(higher, true);
    assert_eq!(select_first(), current);
    tick_at(systick::on_tick());
    assert!(pending());
    assert_eq!(trace_counters().timeout_expirations, 2);
    assert_eq!(trace_counters().pendsv_requests, 1);
    assert_eq!(switch_if_pending(), higher);
    check_queues();
    hprintln!(
        "PASS simultaneous-mixed: expired=2 requests=1 next={}",
        higher
    );

    reset();
    let current = create(0, 1);
    let peer = create(1, 1);
    assert_eq!(select_first(), current);
    request_context_switch();
    tick_at(systick::on_tick());
    assert!(pending());
    assert_eq!(trace_counters().pendsv_requests, 1);
    assert_eq!(switch_if_pending(), peer);
    check_queues();
    hprintln!("PASS existing-pendsv: preserved prior yield request");

    reset();
    let current = create(0, 1);
    let peer = create(1, 1);
    assert_eq!(select_first(), current);
    block_current(None);
    // Isolate tick_at's non-runnable-current fallback from block_current's request.
    SCB::clear_pendsv();
    tick_at(systick::on_tick());
    assert!(pending());
    assert_eq!(trace_counters().pendsv_requests, 2);
    assert_eq!(switch_if_pending(), peer);
    assert_eq!(task_diagnostics(current).unwrap().state, TaskState::Blocked);
    check_queues();
    hprintln!("PASS blocked-current: tick requests necessary switch");
    wake_case("higher", 0, false, false);
    wake_case("equal-with-peer", 1, true, false);
    wake_case("lower", 3, false, false);
    wake_case("lower-with-peer", 3, true, false);
    wake_case("equal-existing-pendsv", 1, true, true);
    wake_case("lower-existing-pendsv", 3, true, true);
    reset();
}
