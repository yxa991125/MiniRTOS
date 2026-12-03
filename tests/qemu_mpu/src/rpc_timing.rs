//! Bounded RAM observations around the unchanged production SVC dispatcher.
use crate::task::{
    diagnostics::{TraceEvent, TraceEventKind}, domain::{Domain, Region, TaskPrivilege},
    scheduler, syscall_abi::{self as abi, Operation, Request}, user_buffer,
};
use core::cell::RefCell;
use core::sync::atomic::{AtomicU32, Ordering};
use cortex_m::interrupt::{Mutex, free};
use cortex_m_semihosting::hprintln;

const UNKNOWN: u32 = u32::MAX;
#[derive(Clone, Copy)]
struct Timing {
    opcode: u32,
    id: u32,
    submit: u32,
    submitted: u32,
    wait: u32,
    registered: u32,
    accepted: u32,
    reply: u32,
    replied: u32,
    delivered: u32,
    selected: u32,
    continued: u32,
    status: u32,
    reply_status: u32,
    frame: usize,
    in_wait: bool,
}
impl Timing {
    const fn new() -> Self {
        Self { opcode: 0, id: 0, submit: UNKNOWN, submitted: UNKNOWN, wait: UNKNOWN,
            registered: UNKNOWN, accepted: UNKNOWN, reply: UNKNOWN, replied: UNKNOWN,
            delivered: UNKNOWN, selected: UNKNOWN, continued: UNKNOWN, status: UNKNOWN,
            reply_status: UNKNOWN, frame: 0, in_wait: false }
    }
}
static TRACE: Mutex<RefCell<Timing>> = Mutex::new(RefCell::new(Timing::new()));
static ACK_TRACE: Mutex<RefCell<Timing>> = Mutex::new(RefCell::new(Timing::new()));
static ACK_ID: AtomicU32 = AtomicU32::new(0);
static ACK_DELAYED: AtomicU32 = AtomicU32::new(0);
static ACK_INDEX: AtomicU32 = AtomicU32::new(0);
static ACK_INJECTS: AtomicU32 = AtomicU32::new(0);
static ACK_RECORDS: Mutex<RefCell<[Timing; 2]>> = Mutex::new(RefCell::new([Timing::new(); 2]));
static ACK_DELAY_IDS: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static FAIR_START_ID: AtomicU32 = AtomicU32::new(0);
static FAIR_GATE: AtomicU32 = AtomicU32::new(0);
static FAIR_PENDING: AtomicU32 = AtomicU32::new(UNKNOWN);
static LOAD_SUBMISSIONS: AtomicU32 = AtomicU32::new(0);
static INJECTED: AtomicU32 = AtomicU32::new(0);
pub fn load_submissions() -> usize { LOAD_SUBMISSIONS.load(Ordering::Relaxed) as usize }

#[derive(Clone, Copy)]
pub struct Observed {
    pub(crate) operation: Operation,
    pub(crate) request: Request,
    pub(crate) frame: usize,
    pub(crate) domain: Domain,
}
pub(crate) fn word(address: usize) -> u32 {
    // RPC packets have byte alignment, unlike the validated exception frame.
    let mut bytes = [0; 4];
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte = unsafe { ((address + index) as *const u8).read_volatile() };
    }
    u32::from_le_bytes(bytes)
}
fn now() -> u32 { crate::timer::systick::now() }
pub fn begin_ack(index: usize) {
    free(|cs| {
        let mut previous = ACK_TRACE.borrow(cs).borrow_mut();
        if previous.status == abi::ErrorCode::OutcomeUnknown as u32 && crate::protected_startup_fixture::delay_ack() {
            let slot = if previous.opcode == 12 { 0 } else { 1 };
            if ACK_DELAY_IDS[slot].load(Ordering::Relaxed) == previous.id {
                ACK_RECORDS.borrow(cs).borrow_mut()[slot] = *previous;
            }
        }
        *previous = Timing::new();
    });
    ACK_INDEX.store(index as u32, Ordering::Relaxed);
    ACK_ID.store(0, Ordering::Relaxed);
}
pub fn ack_submissions() -> u32 { ACK_INJECTS.load(Ordering::Relaxed) }
#[inline(never)]
fn ack_before(pid: usize, request: Request, frame: usize) {
    if ACK_INDEX.load(Ordering::Relaxed) == 0 { return; }
    free(|cs| {
        let mut t = ACK_TRACE.borrow(cs).borrow_mut();
        if pid == 1 && t.delivered != UNKNOWN && t.continued == UNKNOWN { t.continued = now(); }
        match request {
            Request::RpcSubmit {opcode: opcode @ (11 | 12), ..} if pid == 1 && t.status != abi::ErrorCode::OutcomeUnknown as u32 => {
                *t = Timing::new(); t.opcode = opcode; t.submit = now();
            }
            Request::RpcWait {id, wait: crate::task::wait::Wait::For(100), ..} if pid == 1 && id == t.id => {
                t.wait = now(); t.frame = frame; t.in_wait = true;
            }
            Request::RpcReply {id, ..} if pid == 5 && id == t.id => t.reply = now(),
            _ => (),
        }
    });
}
#[inline(never)]
fn ack_after(o: &Observed, status: u32, value: u32) {
    if let Request::RpcSubmit {opcode: 11, ..} = o.request {
        if status == 0 { ACK_INJECTS.fetch_add(1, Ordering::Relaxed); }
    }
    if ACK_INDEX.load(Ordering::Relaxed) == 0 { return; }
    let delayed = free(|cs| {
        let mut t = ACK_TRACE.borrow(cs).borrow_mut();
        match o.request {
            Request::RpcSubmit {opcode: 11 | 12, ..} if status == 0 && t.status != abi::ErrorCode::OutcomeUnknown as u32 => {
                t.id = value; t.submitted = now(); ACK_ID.store(value, Ordering::Relaxed);
            }
            Request::RpcAccept {address, capacity, ..} if status == 0 && capacity >= 12 => {
                // Snapshot has an empty payload: RpcAccept returns zero bytes
                // even though its validated header identifies a real request.
                if t.id != 0 && o.domain.writable(address, 12)
                    && word(address) == t.id && word(address+4) == t.opcode {
                    t.accepted = now();
                    let edge = match (ACK_DELAYED.load(Ordering::Relaxed), t.opcode) { (0, 12) => 0, (1, 11) => 1, _ => 2 };
                    if crate::protected_startup_fixture::delay_ack() && t.registered != UNKNOWN
                        && !crate::task::domain::reached(now(), t.registered.wrapping_add(100))
                        && edge < 2 && ACK_DELAYED.compare_exchange(edge, edge+1, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
                        ACK_DELAY_IDS[edge as usize].store(t.id, Ordering::Relaxed); return true;
                    }
                }
            }
            Request::RpcWait {id, ..} if id == t.id => {
                t.in_wait = false;
                if t.registered == UNKNOWN { t.delivered = now(); t.status = status; }
            }
            Request::RpcReply {id, ..} if id == t.id => { t.replied = now(); t.reply_status = status; }
            _ => (),
        }
        false
    });
    if delayed { scheduler::sleep_ms(110); }
}
pub fn fair_release_requested(pending: usize) {
    if crate::protected_startup_fixture::defer_fair_sender()
        && FAIR_GATE.compare_exchange(1, 2, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
        FAIR_PENDING.store(pending as u32, Ordering::Relaxed);
    }
}
pub fn maybe_release_fair_sender() {
    if FAIR_GATE.compare_exchange(2, 3, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
        assert!(scheduler::unblock_deferred(5));
        scheduler::request_preemption_if_needed();
    }
}
pub fn fair_gate_receipt() -> bool {
    if !crate::protected_startup_fixture::defer_fair_sender() { return true; }
    let pending = FAIR_PENDING.load(Ordering::Relaxed);
    let valid = FAIR_GATE.load(Ordering::Relaxed) == 3 && pending == 0;
    hprintln!("FAIR_SENDER_GATE initial_pending={} released={} valid={}", pending, FAIR_GATE.load(Ordering::Relaxed) == 3, valid);
    valid
}
pub fn verified_ack_delays() -> bool {
    if !crate::protected_startup_fixture::delay_ack() { return true; }
    let records = free(|cs| *ACK_RECORDS.borrow(cs).borrow());
    let mut valid = ACK_DELAYED.load(Ordering::Relaxed) == 2;
    for (index, t) in records.into_iter().enumerate() {
        let deadline = t.registered.wrapping_add(100);
        let known = [t.submit,t.submitted,t.wait,t.registered,t.accepted,t.reply,t.replied,
            t.delivered,t.selected,t.continued].into_iter().all(|tick| tick != UNKNOWN);
        let row = known && t.id != 0 && t.id == ACK_DELAY_IDS[index].load(Ordering::Relaxed)
            && t.id != ACK_DELAY_IDS[1-index].load(Ordering::Relaxed)
            && t.opcode == (if index == 0 {12} else {11})
            && crate::task::domain::reached(t.submitted, t.submit)
            && crate::task::domain::reached(t.wait, t.submitted)
            && crate::task::domain::reached(t.registered, t.wait)
            && crate::task::domain::reached(t.accepted, t.registered)
            && t.delivered == deadline && t.status == abi::ErrorCode::OutcomeUnknown as u32
            && t.reply_status == abi::ErrorCode::StaleRequest as u32
            && !crate::task::domain::reached(t.accepted, deadline)
            && t.reply.wrapping_sub(t.accepted) >= 110
            && crate::task::domain::reached(t.replied, t.reply)
            && crate::task::domain::reached(t.selected, t.delivered)
            && crate::task::domain::reached(t.continued, t.selected);
        hprintln!("RPC_ACK_DEADLINE index={} opcode={} id={} registered={} deadline={} accepted={} reply={} delivered={} selected={} status={} reply_status={} valid={}",
            index, t.opcode, t.id, t.registered, deadline, t.accepted, t.reply, t.delivered, t.selected, t.status, t.reply_status, row);
        valid &= row;
    }
    valid
}
#[inline(never)]
fn ack_trace(event: TraceEvent) {
    if ACK_ID.load(Ordering::Relaxed) == 0 { return; }
    free(|cs| {
        let mut t = ACK_TRACE.borrow(cs).borrow_mut();
        match event.kind {
            TraceEventKind::TaskBlock if event.pid == 1 && t.in_wait => t.registered = event.tick,
            TraceEventKind::TaskUnblock if event.pid == 1 && t.frame != 0 && t.delivered == UNKNOWN => {
                t.delivered = event.tick; t.status = word(t.frame);
            }
            TraceEventKind::ContextSwitch if event.pid == 1 && t.delivered != UNKNOWN && t.selected == UNKNOWN => t.selected = event.tick,
            _ => (),
        }
    });
}
pub fn before(sp: *mut u32, exc_return: u32) -> Option<Observed> {
    #[cfg(feature="joint-load")]
    let capacity_active=false;
    #[cfg(not(feature="joint-load"))]
    let capacity_active=crate::protected_startup_fixture::capacity_limit().is_some() && !crate::capacity_fixture::done();
    if !crate::protected_startup_fixture::defer_fair_sender()
        && !capacity_active {
        return None;
    }
    let pid=scheduler::current_pid()?;
    free(|cs|{let mut t=TRACE.borrow(cs).borrow_mut();if pid==1 && t.delivered!=UNKNOWN && t.continued==UNKNOWN {t.continued=now();}});
    let o=read_request(sp,exc_return)?;
    let Observed{operation,request,frame,domain}=o;
    ack_before(pid, request, frame);
    free(|cs| {
        let mut t = TRACE.borrow(cs).borrow_mut();
        match request {
            Request::RpcSubmit {opcode: 3, ..} if pid == 1 => {
                LOAD_SUBMISSIONS.fetch_add(1, Ordering::Relaxed);
                if t.status != abi::ErrorCode::OutcomeUnknown as u32 {*t=Timing::new();t.submit=now();}
            }
            Request::RpcWait {id, wait: crate::task::wait::Wait::For(100), ..} if pid == 1 && id == t.id => {
                t.wait=now();t.frame=frame;t.in_wait=true;
            }
            Request::RpcReply {id, ..} if pid == 5 && id == t.id => t.reply=now(),
            _=>(),
        }
    });
    Some(Observed{operation,request,frame,domain})
}
pub(crate) fn read_request(sp:*mut u32,exc_return:u32)->Option<Observed> {
    let pid = scheduler::current_pid()?;
    let TaskPrivilege::Protected(domain) = scheduler::task_privilege(pid)? else { return None; };
    let frame = sp as usize;
    if exc_return != 0xFFFF_FFFD || frame & 7 != 0 || !domain.stack_contains(frame, 32) { return None; }
    let operation = abi::operation(word(frame)).ok()?;
    if !matches!(operation, Operation::RpcSubmit | Operation::RpcAccept | Operation::RpcReply | Operation::RpcWait) {
        return None;
    }
    let handle = word(frame + 4);
    if handle != crate::protected_app_config::SREQ.raw() && handle != crate::protected_app_config::SREP.raw() {
        return None;
    }
    let address = word(frame + 8) as usize;
    let len = word(frame + 12) as usize;
    if len != operation.request_bytes() { return None; }
    user_buffer::validate(domain, crate::task::protection::flash(), Region {start: frame, size: 32},
        address, len, user_buffer::Access::Read, 1).ok()?;
    let mut bytes = [0; abi::MAX_REQUEST_BYTES];
    unsafe { core::ptr::copy_nonoverlapping(address as *const u8, bytes.as_mut_ptr(), len); }
    let request = Request::decode(operation, &bytes[..len]).ok()?;
    Some(Observed {operation, request, frame, domain})
}
pub fn after(observed: Option<Observed>) {
    let Some(o) = observed else { return; };
    let status = word(o.frame);
    let value = word(o.frame + 4);
    ack_after(&o, status, value);
    if crate::protected_startup_fixture::defer_fair_sender() && status == 0 {
        match o.request {
            Request::RpcSubmit {opcode: 6, ..} if scheduler::current_pid() == Some(1) => FAIR_START_ID.store(value, Ordering::Relaxed),
            Request::RpcReply {id, ..} if id == FAIR_START_ID.load(Ordering::Relaxed)
                && scheduler::current_pid() == Some(5)
                && FAIR_GATE.compare_exchange(0, 1, Ordering::Relaxed, Ordering::Relaxed).is_ok() => scheduler::block_current(None),
            _ => (),
        }
    }
    let delay = free(|cs| {
        let mut t = TRACE.borrow(cs).borrow_mut();
        match o.request {
            Request::RpcSubmit {opcode: 3, ..} if status == 0 && t.status != abi::ErrorCode::OutcomeUnknown as u32 => {
                t.id = value;
                t.submitted = now();
            }
            Request::RpcAccept {address, capacity, ..} if status == 0 && value >= 1 && capacity >= 12 => {
                if o.domain.writable(address, 12) && word(address) == t.id && word(address + 4) == 3 {
                    t.accepted = now();
                    if crate::protected_startup_fixture::delay_reply() && t.registered != UNKNOWN
                        && INJECTED.compare_exchange(0, t.id, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
                        return true;
                    }
                }
            }
            Request::RpcWait {id, ..} if id == t.id => {
                t.in_wait = false;
                if t.registered == UNKNOWN { t.delivered = now(); t.status = status; }
            }
            Request::RpcReply {id, ..} if id == t.id => { t.replied = now(); t.reply_status = status; }
            _ => (),
        }
        false
    });
    if delay {
        // Fixed trusted fault stimulus after real accept/copy, before the
        // unchanged worker dispatches business. No priority or deadline change.
        scheduler::sleep_ms(110);
    }
    let _ = o.operation;
}
pub fn trace(event: TraceEvent) {
    ack_trace(event);
    free(|cs| {
        let mut t = TRACE.borrow(cs).borrow_mut();
        if t.id == 0 { return; }
        match event.kind {
            TraceEventKind::TaskBlock if event.pid == 1 && t.in_wait => t.registered = event.tick,
            TraceEventKind::TaskUnblock if event.pid == 1 && t.frame != 0 && t.delivered == UNKNOWN => {
                // The saved basic frame was range-checked in before(); these
                // static protected tasks cannot be deleted or change domains.
                t.delivered = event.tick;
                t.status = word(t.frame);
            }
            TraceEventKind::ContextSwitch if event.pid == 1 && t.delivered != UNKNOWN && t.selected == UNKNOWN => {
                t.selected = event.tick;
            }
            _ => (),
        }
    });
}
pub fn dump() {
    let ack = free(|cs| *ACK_TRACE.borrow(cs).borrow());
    if ack.id != 0 {
        hprintln!("RPC_ACK_TIMING opcode={} id={} submit={} submitted={} wait={} registered={} deadline={} accepted={} reply={} replied={} delivered={} selected={} continued={} status={} reply_status={}",
            ack.opcode, ack.id, ack.submit, ack.submitted, ack.wait, ack.registered,
            if ack.registered == UNKNOWN { UNKNOWN } else { ack.registered.wrapping_add(100) },
            ack.accepted, ack.reply, ack.replied, ack.delivered, ack.selected, ack.continued, ack.status, ack.reply_status);
    }
    let t = free(|cs| *TRACE.borrow(cs).borrow());
    if t.id == 0 { return; }
    hprintln!("RPC_TIMING id={} submit={} submitted={} wait={} registered={} deadline={} accepted={} reply={} replied={} delivered={} selected={} continued={} status={} reply_status={}",
        t.id, t.submit, t.submitted, t.wait, t.registered,
        if t.registered == UNKNOWN {UNKNOWN} else {t.registered.wrapping_add(100)},
        t.accepted, t.reply, t.replied, t.delivered, t.selected, t.continued, t.status, t.reply_status);
}
pub fn verified_delay() -> bool {
    let t = free(|cs| *TRACE.borrow(cs).borrow());
    let deadline = t.registered.wrapping_add(100);
    let known = [t.submit,t.submitted,t.wait,t.registered,t.accepted,t.reply,t.replied,
        t.delivered,t.selected,t.continued].into_iter().all(|tick| tick != UNKNOWN);
    let valid = known && INJECTED.load(Ordering::Relaxed) == t.id && t.id != 0
        && crate::task::domain::reached(t.submitted, t.submit)
        && crate::task::domain::reached(t.wait, t.submitted)
        && crate::task::domain::reached(t.registered, t.wait)
        && crate::task::domain::reached(t.accepted, t.registered)
        && !crate::task::domain::reached(t.accepted, deadline)
        && t.reply.wrapping_sub(t.accepted) >= 110
        && crate::task::domain::reached(t.replied, t.reply)
        && t.delivered == deadline && crate::task::domain::reached(t.reply, deadline)
        && crate::task::domain::reached(t.selected, t.delivered)
        && crate::task::domain::reached(t.continued, t.selected)
        && t.status == abi::ErrorCode::OutcomeUnknown as u32
        && t.reply_status == abi::ErrorCode::StaleRequest as u32;
    hprintln!("RPC_DEADLINE_RESULT injected={} deadline={} delivered={} late_reply={} continued={} status={} reply_status={} valid={}",
        (INJECTED.load(Ordering::Relaxed) != 0) as u32, deadline, t.delivered, t.reply,
        t.continued, t.status, t.reply_status, valid);
    valid
}
