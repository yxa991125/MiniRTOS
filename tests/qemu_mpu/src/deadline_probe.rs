// Trusted, probe-only I/O edges driven by the real SysTick, not a virtual clock.
use cortexos_services::protection::{BUSY, DENIED, INVALID, fixture as channels, give_to_signal};
use cortexos_core::scheduler;
use cortexos_isolation::gate::WAITS;
use crate::task::{
    diagnostics::{TraceEvent, TraceEventKind},
    domain::reached,
    wait::{CompleteError, Outcome, Ticket, Wait, WaitKey, WaitKind},
};
use core::cell::RefCell;
use cortex_m::interrupt::{Mutex, free};

const CALLER: usize = 1;
const BLOCKER: usize = 3;
const BLOCK_SIGNAL: usize = 15;
const CASES: u32 = 6;

#[derive(Clone, Copy)]
struct Plan {
    index: u32,
    record: Option<(Ticket, WaitKey)>,
    deadline: u32,
    event: u32,
    release: u32,
    blocker_woken: bool,
    event_done: bool,
    pending_before: bool,
    verified: bool,
    resumed: Option<u32>,
}
struct State {
    plan: Option<Plan>,
    previous: Option<(Ticket, WaitKey)>,
    completed: u32,
    duplicate_rejections: u32,
    old_during_new_rejections: u32,
}
enum Action {
    Wake {
        current: Ticket,
        previous: Option<(Ticket, WaitKey)>,
    },
    Io {
        send: bool,
    },
}
static STATE: Mutex<RefCell<State>> = Mutex::new(RefCell::new(State {
    plan: None,
    previous: None,
    completed: 0,
    duplicate_rejections: 0,
    old_during_new_rejections: 0,
}));

fn exception() -> u32 {
    let value: u32;
    unsafe {
        core::arch::asm!("mrs {0}, ipsr", out(reg) value, options(nostack));
    }
    value
}

pub(super) fn arm(index: u32) -> u32 {
    if scheduler::current_pid() != Some(CALLER) {
        return DENIED;
    }
    free(|cs| {
        let mut state = STATE.borrow(cs).borrow_mut();
        if index >= CASES || index != state.completed || state.plan.is_some() {
            return INVALID;
        }
        let ready = WAITS
            .borrow(cs)
            .borrow()
            .select(
                WaitKey {
                    object: BLOCK_SIGNAL,
                    kind: WaitKind::Signal,
                },
                crate::timer::systick::now(),
                &[0; scheduler::MAX_TASKS],
            )
            .is_some_and(|ticket| ticket.pid() == BLOCKER);
        if !ready {
            return BUSY;
        }
        state.plan = Some(Plan {
            index,
            record: None,
            deadline: 0,
            event: 0,
            release: 0,
            blocker_woken: false,
            event_done: false,
            pending_before: false,
            verified: false,
            resumed: None,
        });
        scheduler::set_trace_hook(Some(on_trace));
        0
    })
}

fn on_trace(event: TraceEvent) {
    if event.kind != TraceEventKind::ContextSwitch || event.pid != CALLER {
        return;
    }
    free(|cs| {
        let mut state = STATE.borrow(cs).borrow_mut();
        let Some(plan) = state.plan.as_mut() else {
            return;
        };
        if plan.record.is_none() || plan.resumed.is_some() {
            return;
        }
        assert!(plan.verified && reached(event.tick, plan.release));
        plan.resumed = Some(event.tick);
    });
}

pub(super) fn registered(ticket: Ticket, key: WaitKey, wait: Wait, now: u32) {
    if ticket.pid() != CALLER {
        return;
    }
    free(|cs| {
        let mut state = STATE.borrow(cs).borrow_mut();
        let Some(mut plan) = state.plan else {
            return;
        };
        assert_eq!(exception(), 11);
        assert!(plan.record.is_none());
        assert_eq!(wait, Wait::For(4));
        assert_eq!(key.object, 10);
        assert_eq!(
            key.kind,
            if plan.index < 3 {
                WaitKind::QueueReceive
            } else {
                WaitKind::QueueSend
            }
        );
        if let Some((old, _)) = state.previous {
            assert!(ticket.sequence() > old.sequence());
        }
        plan.record = Some((ticket, key));
        plan.deadline = now.wrapping_add(4);
        plan.event = plan.deadline.wrapping_add((plan.index % 3).wrapping_sub(1));
        plan.release = plan.deadline.wrapping_add(5);
        state.plan = Some(plan);
    });
}

pub(super) fn before_expire(now: u32) {
    assert_eq!(exception(), 15);
    let action = free(|cs| {
        let mut state = STATE.borrow(cs).borrow_mut();
        let previous = state.previous;
        let Some(plan) = state.plan.as_mut() else {
            return None;
        };
        let Some((ticket, _)) = plan.record else {
            return None;
        };
        if !plan.blocker_woken && now == plan.deadline.wrapping_sub(3) {
            plan.blocker_woken = true;
            return Some(Action::Wake {
                current: ticket,
                previous,
            });
        }
        if !plan.event_done && now == plan.event {
            assert!(plan.blocker_woken);
            plan.pending_before = WAITS.borrow(cs).borrow().ticket(CALLER) == Some(ticket);
            assert_eq!(plan.pending_before, plan.index % 3 != 2);
            plan.event_done = true;
            return Some(Action::Io {
                send: plan.index < 3,
            });
        }
        None
    });
    match action {
        Some(Action::Wake { current, previous }) => {
            if let Some((old, key)) = previous {
                free(|cs| {
                    let mut waits = WAITS.borrow(cs).borrow_mut();
                    assert_eq!(waits.ticket(CALLER), Some(current));
                    assert_eq!(
                        waits.finish(old, key, Outcome::Granted, now),
                        Err(CompleteError::StaleTicket)
                    );
                    assert_eq!(waits.ticket(CALLER), Some(current));
                    STATE.borrow(cs).borrow_mut().old_during_new_rejections += 1;
                });
            }
            assert!(scheduler::set_priority(BLOCKER, 0));
            give_to_signal::<super::Platform>(BLOCK_SIGNAL);
        }
        Some(Action::Io { send }) => channels::probe_irq_io(send, now),
        None => {}
    }
}

pub(super) fn after_expire(now: u32) {
    free(|cs| {
        let mut state = STATE.borrow(cs).borrow_mut();
        let Some(mut plan) = state.plan else {
            return;
        };
        if !plan.event_done || plan.verified || now != plan.event {
            return;
        }
        let (ticket, key) = plan.record.unwrap();
        assert_eq!(
            WAITS
                .borrow(cs)
                .borrow_mut()
                .finish(ticket, key, Outcome::Granted, now),
            Err(CompleteError::StaleTicket)
        );
        state.duplicate_rejections += 1;
        plan.verified = true;
        state.plan = Some(plan);
    });
}

pub(super) fn info(field: u32) -> u32 {
    free(|cs| {
        let state = STATE.borrow(cs).borrow();
        match field {
            4 => return state.completed,
            5 => return state.duplicate_rejections,
            6 => return state.old_during_new_rejections,
            _ => {}
        }
        let Some(plan) = state.plan else {
            return INVALID;
        };
        match field {
            0 => plan.deadline,
            1 => plan.release,
            2 => plan.event,
            3 => plan.pending_before as u32,
            _ => INVALID,
        }
    })
}

pub(super) fn finish(index: u32) -> u32 {
    if scheduler::current_pid() != Some(CALLER) {
        return DENIED;
    }
    let now = crate::timer::systick::now();
    let plan = free(|cs| {
        let mut state = STATE.borrow(cs).borrow_mut();
        let plan = state.plan.ok_or(INVALID)?;
        if plan.index != index
            || !plan.verified
            || !plan.resumed.is_some_and(|tick| reached(tick, plan.release))
            || !reached(now, plan.release)
        {
            return Err(INVALID);
        }
        state.previous = plan.record;
        state.plan = None;
        state.completed += 1;
        Ok(plan)
    });
    let plan = match plan {
        Ok(plan) => plan,
        Err(error) => return error,
    };
    scheduler::set_trace_hook(None);
    if index + 1 == CASES {
        assert!(scheduler::set_priority(BLOCKER, 3));
    }
    crate::log::emergency_write_fmt(format_args!(
        "MPU_IRQ_DEADLINE case={} deadline={} event={} resumed={} observed={} pending_before={}\r\n",
        index,
        plan.deadline,
        plan.event,
        plan.resumed.unwrap(),
        now,
        plan.pending_before
    ));
    0
}

pub(super) fn report() {
    let (completed, duplicate, old_during_new) = free(|cs| {
        let state = STATE.borrow(cs).borrow();
        (
            state.completed,
            state.duplicate_rejections,
            state.old_during_new_rejections,
        )
    });
    crate::log::emergency_write_fmt(format_args!(
        "MPU_IRQ_SUMMARY completed={} duplicate_rejected={} old_during_new_rejected={}\r\n",
        completed, duplicate, old_during_new
    ));
}
