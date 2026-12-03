//! Actual baseline RPC identities and fixed accept-delay stimulus, QEMU only.
use crate::{
    baseline_ack_program as plan,
    command_worker_fixture::task_ids,
    rpc_timing::{self, Observed},
    task::{
        diagnostics::{TraceEvent, TraceEventKind},
        scheduler,
        syscall_abi::{ErrorCode, Request},
        wait::Wait,
    },
};
use core::{
    cell::RefCell,
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
};
use cortex_m::interrupt::{Mutex, free};
use cortex_m_semihosting::hprintln;
const UNKNOWN: u32 = u32::MAX;
#[derive(Clone, Copy)]
struct Record {
    id: u32,
    submissions: u32,
    submitted: u32,
    registered: u32,
    accepted: u32,
    reply: u32,
    delivered: u32,
    selected: u32,
    status: u32,
    reply_status: u32,
    frame: usize,
    injected: bool,
    released: u32,
}
impl Record {
    const fn new() -> Self {
        Self {
            id: 0,
            submissions: 0,
            submitted: UNKNOWN,
            registered: UNKNOWN,
            accepted: UNKNOWN,
            reply: UNKNOWN,
            delivered: UNKNOWN,
            selected: UNKNOWN,
            status: UNKNOWN,
            reply_status: UNKNOWN,
            frame: 0,
            injected: false,
            released: UNKNOWN,
        }
    }
}
static STARTED: AtomicBool = AtomicBool::new(false);
static ACTIVE: AtomicBool = AtomicBool::new(false);
static CLIENT_HOLDS: AtomicU32 = AtomicU32::new(0);
static SERVER_HOLDS: AtomicU32 = AtomicU32::new(0);
static SERVER_RELEASES: AtomicU32 = AtomicU32::new(0);
static RECORDS: Mutex<RefCell<[Record; plan::EFFECTS + 1]>> =
    Mutex::new(RefCell::new([Record::new(); plan::EFFECTS + 1]));
fn opcode(slot: usize) -> u32 {
    if slot == plan::EFFECTS {
        12
    } else {
        plan::opcode(slot + 10).unwrap()
    }
}
pub fn start() {
    if !STARTED.swap(true, Ordering::AcqRel) {
        ACTIVE.store(true, Ordering::Release);
    }
}
pub fn finish() {
    ACTIVE.store(false, Ordering::Release);
}
pub struct Observation {
    rpc: Observed,
    slot: Option<usize>,
    pid: usize,
}
pub fn before(sp: *mut u32, exc: u32) -> Option<Observation> {
    if !ACTIVE.load(Ordering::Acquire) {
        return None;
    }
    let pid = scheduler::current_pid()?;
    let ids = task_ids();
    if pid != ids.command() && pid != ids.sender() {
        return None;
    }
    let rpc = rpc_timing::read_request(sp, exc)?;
    let mut slot = None;
    free(|cs| {
        let mut rows = RECORDS.borrow(cs).borrow_mut();
        match rpc.request {
            Request::RpcSubmit { opcode, .. } if pid == ids.command() => {
                if let Some(step) = crate::command_worker_fixture::baseline_step() {
                    if plan::opcode(step) == Some(opcode) {
                        let r = &mut rows[step - 10];
                        r.submissions += 1;
                        assert_eq!(r.submissions, 1);
                        slot = Some(step - 10);
                    }
                } else if opcode == 12
                    && crate::protected_startup_fixture::baseline_ack_timeout()
                    && rows[plan::EFFECTS].id == 0
                {
                    let r = &mut rows[plan::EFFECTS];
                    r.submissions += 1;
                    assert_eq!(r.submissions, 1);
                    slot = Some(plan::EFFECTS);
                }
            }
            Request::RpcWait {
                id,
                wait: Wait::For(100),
                ..
            } if pid == ids.command() => {
                if let Some(i) = rows.iter().position(|r| r.id == id) {
                    rows[i].frame = rpc.frame;
                    slot = Some(i);
                }
            }
            Request::RpcReply { id, .. } if pid == ids.sender() => {
                slot = rows.iter().position(|r| r.id == id);
            }
            _ => (),
        }
    });
    Some(Observation { rpc, slot, pid })
}
pub fn after(observed: Option<Observation>) {
    let Some(o) = observed else {
        return;
    };
    let status = rpc_timing::word(o.rpc.frame);
    let value = rpc_timing::word(o.rpc.frame + 4);
    let now = crate::timer::systick::now();
    let ids = task_ids();
    let action = free(|cs| {
        let mut rows = RECORDS.borrow(cs).borrow_mut();
        if let Some(i) = o.slot {
            let r = &mut rows[i];
            match o.rpc.request {
                Request::RpcSubmit { .. } => {
                    assert_eq!(status, 0);
                    r.id = value;
                    r.submitted = now;
                    if crate::protected_startup_fixture::baseline_ack_timeout() {
                        assert_ne!(value, 0);
                        return 1;
                    }
                }
                Request::RpcWait { .. } if r.registered == UNKNOWN => {
                    r.delivered = now;
                    r.status = status;
                }
                Request::RpcReply { .. } => {
                    r.reply = now;
                    r.reply_status = status;
                }
                _ => (),
            }
        }
        if let Request::RpcAccept {
            address, capacity, ..
        } = o.rpc.request
        {
            if o.pid == ids.sender()
                && status == 0
                && capacity >= 12
                && o.rpc.domain.writable(address, 12)
            {
                let id = rpc_timing::word(address);
                let actual_opcode = rpc_timing::word(address + 4);
                if let Some(i) = rows.iter().position(|r| r.id == id && id != 0) {
                    assert_eq!(opcode(i), actual_opcode);
                    let r = &mut rows[i];
                    r.accepted = now;
                    if crate::protected_startup_fixture::baseline_ack_timeout() && !r.injected {
                        assert_eq!(r.registered, UNKNOWN);
                        r.injected = true;
                        return 2;
                    }
                }
            }
        }
        0
    });
    // Hold the client between submit/wait, then hold the accepted server until
    // the real wait has registered. No deadline runs before this handshake.
    match action {
        1 => {
            scheduler::block_current(None);
            CLIENT_HOLDS.fetch_add(1, Ordering::Relaxed);
        }
        2 => {
            scheduler::block_current(None);
            SERVER_HOLDS.fetch_add(1, Ordering::Relaxed);
            assert!(scheduler::unblock_deferred(ids.command()));
            scheduler::request_preemption_if_needed();
        }
        _ => (),
    }
}
pub fn on_tick(now: u32) {
    if !ACTIVE.load(Ordering::Acquire) || !crate::protected_startup_fixture::baseline_ack_timeout()
    {
        return;
    }
    let release = free(|cs| {
        let mut rows = RECORDS.borrow(cs).borrow_mut();
        let next = rows.iter_mut().find(|r| {
            r.injected
                && r.registered != UNKNOWN
                && r.released == UNKNOWN
                && crate::task::domain::reached(now, r.registered.wrapping_add(plan::DELAY_TICKS))
        });
        if let Some(r) = next {
            assert_eq!(now, r.registered.wrapping_add(plan::DELAY_TICKS));
            r.released = now;
            true
        } else {
            false
        }
    });
    if release {
        assert!(scheduler::unblock_deferred(task_ids().sender()));
        SERVER_RELEASES.fetch_add(1, Ordering::Relaxed);
        scheduler::request_preemption_if_needed();
    }
}
pub fn trace(event: TraceEvent) {
    if !ACTIVE.load(Ordering::Acquire) || event.pid != task_ids().command() {
        return;
    }
    free(|cs| {
        for r in RECORDS
            .borrow(cs)
            .borrow_mut()
            .iter_mut()
            .filter(|r| r.frame != 0)
        {
            match event.kind {
                TraceEventKind::TaskBlock if r.registered == UNKNOWN => r.registered = event.tick,
                TraceEventKind::TaskUnblock if r.delivered == UNKNOWN => {
                    r.delivered = event.tick;
                    r.status = rpc_timing::word(r.frame);
                }
                TraceEventKind::ContextSwitch
                    if r.delivered != UNKNOWN && r.selected == UNKNOWN =>
                {
                    r.selected = event.tick
                }
                _ => (),
            }
        }
    });
}
pub fn receipt() {
    let forced = crate::protected_startup_fixture::baseline_ack_timeout();
    free(|cs| {
        let rows = RECORDS.borrow(cs).borrow();
        assert!(
            rows[..plan::EFFECTS]
                .iter()
                .all(|r| r.submissions == 1 && r.id != 0)
        );
        for (i, r) in rows.iter().enumerate() {
            if forced {
                let d = r.registered.wrapping_add(100);
                assert!(
                    r.injected
                        && r.registered != UNKNOWN
                        && r.accepted != UNKNOWN
                        && r.selected != UNKNOWN
                );
                assert_eq!(
                    (r.delivered, r.status, r.reply_status),
                    (
                        d,
                        ErrorCode::OutcomeUnknown as u32,
                        ErrorCode::StaleRequest as u32
                    )
                );
                assert!(crate::task::domain::reached(r.registered, r.submitted));
                assert!(crate::task::domain::reached(r.accepted, r.submitted));
                assert!(crate::task::domain::reached(r.registered, r.accepted));
                assert!(!crate::task::domain::reached(r.accepted, d));
                assert_eq!(r.released, r.registered.wrapping_add(plan::DELAY_TICKS));
                assert!(crate::task::domain::reached(r.reply, r.released));
                assert!(crate::task::domain::reached(r.selected, r.delivered));
                hprintln!(
                    "BASELINE_ACK_DEADLINE step={} opcode={} id={} submitted={} registered={} accepted={} deadline={} delivered={} selected={} reply={} status=17 reply_status=18 submissions=1 injected=true valid=true",
                    i + 10,
                    opcode(i),
                    r.id,
                    r.submitted,
                    r.registered,
                    r.accepted,
                    d,
                    r.delivered,
                    r.selected,
                    r.reply
                );
            }
        }
        hprintln!(
            "BASELINE_ACK_RPC effects=9 submissions=9 injected={} query_injected={} valid=true",
            rows.iter().filter(|r| r.injected).count(),
            rows[plan::EFFECTS].injected as u8
        );
        if forced {
            assert_eq!(CLIENT_HOLDS.load(Ordering::Relaxed), 10);
            assert_eq!(SERVER_HOLDS.load(Ordering::Relaxed), 10);
            assert_eq!(SERVER_RELEASES.load(Ordering::Relaxed), 10);
            hprintln!(
                "BASELINE_ACK_SCHEDULE clients_held=10 servers_held=10 released=10 accept_before_wait=true valid=true"
            );
        }
    });
}
