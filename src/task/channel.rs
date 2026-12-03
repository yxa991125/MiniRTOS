// Protected message runtime. Every mutation is serialized with the shared
// wait table; user data is copied before it can become a queued/pending send.
use super::{
    COPIES, VERSIONED_CONTEXT, WAITS, deliver, expire, hardware, native_wait_error, scheduler,
    user_buffer,
};
use crate::task::{
    domain::{Domain, Region, TaskPrivilege},
    message::{self, ChannelSpec, HEADER_BYTES, MAX_PAYLOAD, MessageBank, MessageError},
    rpc::{self as model, RequestId, RpcSpec, RpcTable},
    service_policy::{MAX_SERVICE_OBJECTS, ObjectKind},
    syscall_abi::{Error, ErrorCode, Reply},
    wait::{Completion, Outcome, Ticket, Wait, WaitKey, WaitKind, WaitTable},
};
use core::cell::RefCell;
use cortex_m::interrupt::Mutex;
use crate::task::critical::{free, CriticalSection};

type Bank = MessageBank<MAX_SERVICE_OBJECTS, { message::POOL_SLOTS }, { message::POOL_BYTES }>;
#[path = "rpc_runtime.rs"]
pub(super) mod rpc;
#[derive(Clone, Copy)]
struct Sending {
    ticket: Ticket,
    tag: u32,
    len: usize,
    rpc: bool,
}
#[derive(Clone, Copy)]
struct Receiving {
    ticket: Ticket,
    address: usize,
    capacity: usize,
    live: Region,
    kind: WaitKind,
    raw: bool,
}
struct Runtime {
    bank: Bank,
    rpc: RpcTable<{ model::MAX_SERVICES }, { scheduler::MAX_TASKS }>,
    stale_replies: u32,
    sending: [Option<Sending>; scheduler::MAX_TASKS],
    receiving: [Option<Receiving>; scheduler::MAX_TASKS],
}
static STATE: Mutex<RefCell<Runtime>> = Mutex::new(RefCell::new(Runtime {
    bank: Bank::new(),
    rpc: RpcTable::new(),
    stale_replies: 0,
    sending: [None; scheduler::MAX_TASKS],
    receiving: [None; scheduler::MAX_TASKS],
}));

pub(super) fn preflight(
    policy: &super::ServicePolicy,
    specs: &[ChannelSpec],
    rpcs: &[RpcSpec],
) -> Result<(), super::InstallError> {
    for spec in specs {
        if !matches!(
            policy.kind_at(spec.slot),
            Some(ObjectKind::MessageQueue | ObjectKind::Log)
        ) {
            return Err(super::InstallError::InvalidResource);
        }
        if policy.kind_at(spec.slot) == Some(ObjectKind::Log)
            && (spec.depth != message::MAX_DEPTH || spec.max_payload != MAX_PAYLOAD)
        {
            return Err(super::InstallError::InvalidResource);
        }
    }
    for slot in 0..MAX_SERVICE_OBJECTS {
        if matches!(
            policy.kind_at(slot),
            Some(ObjectKind::MessageQueue | ObjectKind::Log)
        ) && !specs.iter().any(|s| s.slot == slot)
        {
            return Err(super::InstallError::InvalidResource);
        }
    }
    free(|cs| {
        let state = STATE.borrow(cs).borrow();
        state
            .rpc
            .validate(rpcs, specs, policy)
            .map_err(|_| super::InstallError::InvalidResource)?;
        state
            .bank
            .validate_specs(specs)
            .map_err(|error| match error {
                MessageError::Capacity => super::InstallError::ResourceCapacity,
                _ => super::InstallError::InvalidResource,
            })
    })
}

pub(super) fn install(specs: &[ChannelSpec], rpcs: &[RpcSpec]) {
    free(|cs| {
        let mut state = STATE.borrow(cs).borrow_mut();
        state
            .bank
            .configure(specs)
            .expect("preflighted channel configuration");
        state.rpc.configure(rpcs);
        model::install_mailboxes(&mut state.bank, rpcs);
    });
}

fn error(error: MessageError) -> Error {
    match error {
        MessageError::TooLong(max) => Error::detail(ErrorCode::InvalidArgument, max as u32),
        MessageError::Short(required) => Error::detail(ErrorCode::BufferTooSmall, required as u32),
        MessageError::Full => Error::new(ErrorCode::TimeoutNotSubmitted),
        MessageError::Empty => Error::new(ErrorCode::TimedOut),
        MessageError::NotConfigured => Error::new(ErrorCode::NotConfigured),
        MessageError::Capacity => Error::new(ErrorCode::Capacity),
        _ => Error::new(ErrorCode::InvalidArgument),
    }
}

fn key(slot: usize, kind: WaitKind) -> WaitKey {
    WaitKey { object: slot, kind }
}

pub(super) fn discard(cs: &CriticalSection, completion: &Completion) -> Option<Reply> {
    let ticket = completion.ticket();
    {
        let mut state = STATE.borrow(cs).borrow_mut();
        let state = &mut *state;
        let pid = ticket.pid();
        if state.sending[pid].is_some_and(|p| p.ticket == ticket) {
            let sending = state.sending[pid].unwrap();
            if sending.rpc {
                let call = state.rpc.call(pid).unwrap();
                state.rpc.clear(pid, call.id).unwrap();
            }
            state.sending[pid] = None;
            COPIES.borrow(cs).borrow_mut()[pid][..sending.len].fill(0);
        }
        if state.receiving[pid].is_some_and(|p| p.ticket == ticket) {
            state.receiving[pid] = None;
            if completion.key().kind == WaitKind::Reply {
                let call = state.rpc.call(pid).unwrap();
                rpc::abandon(state, pid, call.id);
                return Some(Reply::error(Error::detail(
                    ErrorCode::OutcomeUnknown,
                    call.id.raw(),
                )));
            }
        }
        None
    }
}

fn copy_out(cs: &CriticalSection, receiver: Receiving, tag: u32, payload: &[u8]) {
    let header = message::header(tag, payload.len());
    copy_packet_in(cs,
        receiver.ticket.pid(),
        receiver.live,
        receiver.address,
        receiver.capacity,
        if receiver.raw { &[] } else { &header },
        payload,
    );
}

pub(super) fn copy_packet(
    pid: usize, live: Region, address: usize, capacity: usize, header: &[u8], payload: &[u8],
) {
    free(|cs| copy_packet_in(cs, pid, live, address, capacity, header, payload));
}

pub(super) fn copy_packet_in(
    cs: &CriticalSection,
    pid: usize,
    live: Region,
    address: usize,
    capacity: usize,
    header: &[u8],
    payload: &[u8],
) {
    let Some(TaskPrivilege::Protected(domain)) = scheduler::task_privilege_in(cs, pid) else {
        panic!("message receiver disappeared");
    };
    assert!(
        user_buffer::validate(
            domain,
            hardware::FLASH,
            live,
            address,
            capacity,
            user_buffer::Access::Write,
            1
        )
        .is_ok(),
        "invalid saved receive buffer"
    );
    copy_validated(address, capacity, header, payload);
}

// Call only after validating the entire destination under the kernel mask.
fn copy_validated(address: usize, capacity: usize, header: &[u8], payload: &[u8]) {
    assert!(header.len() + payload.len() <= capacity);
    unsafe {
        if !header.is_empty() {
            core::ptr::copy_nonoverlapping(header.as_ptr(), address as *mut u8, header.len());
        }
        if !payload.is_empty() {
            core::ptr::copy_nonoverlapping(
                payload.as_ptr(),
                (address + header.len()) as *mut u8,
                payload.len(),
            );
        }
    }
}

fn pump(
    cs: &CriticalSection,
    state: &mut Runtime,
    waits: &mut WaitTable<{ scheduler::MAX_TASKS }>,
    slot: usize,
    now: u32,
) {
    if !waits.has_pending() {
        #[cfg(feature = "mpu-queue-cost")]
        crate::queue_cost_fixture::work(false);
        #[cfg(feature = "mpu-svc-stages")]
        cortexos_timing_runtime::stages::work(1);
        return;
    }
    // A trusted trace hook can change priorities during delivery. Preserve its
    // eager snapshot; otherwise competing keys share one deferred snapshot.
    let mut cached_priorities = if scheduler::has_trace_hook() && !state.bank.is_empty(slot).unwrap() {
        Some(scheduler::task_priorities_in(cs))
    } else {
        None
    };
    let mut priorities = || *cached_priorities.get_or_insert_with(|| scheduler::task_priorities_in(cs));
    let is_rpc = state.rpc.request(slot).is_some();
    let receive_kind = if is_rpc {
        WaitKind::RpcAccept
    } else {
        WaitKind::QueueReceive
    };
    // Each iteration completes at least one of the at most MAX_TASKS records.
    for _ in 0..scheduler::MAX_TASKS {
        #[cfg(feature = "mpu-queue-cost")]
        crate::queue_cost_fixture::work(false);
        #[cfg(feature = "mpu-svc-stages")]
        cortexos_timing_runtime::stages::work(1);
        let mut progress = false;
        if !state.bank.is_empty(slot).unwrap()
            && let Some(ticket) = waits.select_with_priorities(key(slot, receive_kind), now, &mut priorities) {
            let receiver = state.receiving[ticket.pid()].expect("receive record");
            assert_eq!(receiver.ticket, ticket);
            match state.bank.front(
                slot,
                receiver.capacity + if receiver.raw { HEADER_BYTES } else { 0 }
                    - if is_rpc { 4 } else { 0 },
            ) {
                Ok(message) => {
                    let len = message.bytes.len();
                    let completion = waits
                        .finish(ticket, key(slot, receive_kind), Outcome::Granted, now)
                        .unwrap();
                    assert_eq!(completion.outcome(), Outcome::Granted);
                    if is_rpc {
                        let id = RequestId::from_raw(message.tag).unwrap();
                        state.rpc.accepted(ticket.pid(), slot, id).unwrap();
                        copy_packet_in(cs,
                            ticket.pid(),
                            receiver.live,
                            receiver.address,
                            receiver.capacity,
                            &model::request_header(id, message.extra, len),
                            message.bytes,
                        );
                    } else {
                        copy_out(cs, receiver, message.tag, message.bytes);
                    }
                    state.bank.pop(slot).unwrap();
                    state.receiving[ticket.pid()] = None;
                    deliver(cs, completion, Some(Reply::success(len as u32)));
                    progress = true;
                }
                Err(MessageError::Short(required)) => {
                    let completion = waits
                        .finish(ticket, key(slot, receive_kind), Outcome::Failed, now)
                        .unwrap();
                    assert_eq!(completion.outcome(), Outcome::Failed);
                    state.receiving[ticket.pid()] = None;
                    deliver(cs,
                        completion,
                        Some(Reply::error(error(MessageError::Short(
                            required + if is_rpc { 4 } else { 0 }
                                - if receiver.raw { HEADER_BYTES } else { 0 },
                        )))),
                    );
                    progress = true;
                }
                Err(MessageError::Empty) => {}
                Err(_) => panic!("invalid channel receive state"),
            }
        }
        if state.bank.has_space(slot).unwrap() {
            if let Some(ticket) = waits.select_with_priorities(key(slot, WaitKind::QueueSend), now, &mut priorities) {
                if scheduler::has_trace_hook() { priorities(); }
                let sending = state.sending[ticket.pid()].expect("send record");
                assert_eq!(sending.ticket, ticket);
                let completion = waits
                    .finish(
                        ticket,
                        key(slot, WaitKind::QueueSend),
                        Outcome::Granted,
                        now,
                    )
                    .unwrap();
                assert_eq!(completion.outcome(), Outcome::Granted);
                let extra = if sending.rpc {
                    state.rpc.call(ticket.pid()).unwrap().opcode
                } else {
                    0
                };
                state.bank.send_meta(
                    slot,
                    sending.tag,
                    extra,
                    &COPIES.borrow(cs).borrow()[ticket.pid()][..sending.len],
                )
                .unwrap();
                if sending.rpc {
                    state
                        .rpc
                        .submitted(ticket.pid(), RequestId::from_raw(sending.tag).unwrap());
                }
                state.sending[ticket.pid()] = None;
                COPIES.borrow(cs).borrow_mut()[ticket.pid()][..sending.len].fill(0);
                deliver(cs,
                    completion,
                    Some(Reply::success(if sending.rpc { sending.tag } else { 0 })),
                );
                progress = true;
            }
        }
        if !progress {
            break;
        }
    }
}

fn publish(
    cs: &CriticalSection,
    state: &mut Runtime,
    waits: &mut WaitTable<{ scheduler::MAX_TASKS }>,
    slot: usize,
    tag: u32,
    bytes: &[u8],
    now: u32,
) -> Result<(), MessageError> {
    state.bank.send(slot, tag, bytes)?;
    pump(cs, state, waits, slot, now);
    Ok(())
}

fn consume(
    cs: &CriticalSection,
    state: &mut Runtime,
    waits: &mut WaitTable<{ scheduler::MAX_TASKS }>,
    slot: usize,
    now: u32,
) -> Result<(), MessageError> {
    state.bank.pop(slot)?;
    pump(cs, state, waits, slot, now);
    Ok(())
}

// Trusted fixture I/O runs in the real SysTick before expiry scanning. It
// shares the SVC commit helpers, so selection must reject an expired ticket
// even when that ticket is still present. No user pointer or callback is used.
#[cfg(feature = "mpu-probe")]
pub(super) fn probe_irq_io(send: bool, now: u32) {
    free(|cs| {
        let mut waits = WAITS.borrow(cs).borrow_mut();
        let mut state = STATE.borrow(cs).borrow_mut();
        if send {
            publish(cs, &mut state, &mut waits, 10, 800, b"irq", now).unwrap();
        } else {
            assert_eq!(state.bank.front(10, 200).unwrap().tag, 801);
            consume(cs, &mut state, &mut waits, 10, now).unwrap();
        }
    });
}

#[inline(never)]
pub(super) fn send(
    slot: usize, address: usize, len: usize, tag: u32, wait: Wait, domain: Domain, live: Region,
) -> Result<u32, Error> {
    free(|cs| send_in(cs, slot, address, len, tag, wait, domain, live))
}

#[inline(never)]
pub(super) fn send_in(
    cs: &CriticalSection,
    slot: usize,
    address: usize,
    len: usize,
    tag: u32,
    wait: Wait,
    domain: Domain,
    live: Region,
) -> Result<u32, Error> {
    send_inner(cs, slot, address, len, tag, wait, domain, live, false)
}

pub(super) fn log_submit(
    cs: &CriticalSection,
    slot: usize,
    address: usize,
    len: usize,
    domain: Domain,
    live: Region,
) -> Result<u32, Error> {
    let pid = scheduler::current_pid().ok_or(Error::new(ErrorCode::WrongContext))?;
    send_inner(cs,
        slot,
        address,
        len,
        pid as u32,
        Wait::Poll,
        domain,
        live,
        true,
    )
}

#[inline(never)]
fn send_inner(
    cs: &CriticalSection,
    slot: usize,
    address: usize,
    len: usize,
    tag: u32,
    wait: Wait,
    domain: Domain,
    live: Region,
    diagnostic: bool,
) -> Result<u32, Error> {
    #[cfg(feature = "mpu-queue-cost")]
    {
        crate::queue_cost_fixture::begin_target(slot, tag, len, wait);
        crate::queue_cost_fixture::q(0);
    }
    wait.validate().map_err(native_wait_error)?;
    // Release each RefCell borrow before expiry/pump can complete another task.
    let result = (|| {
        let limit = {
            let state = STATE.borrow(cs).borrow();
            let limit = state.bank.limit(slot).map_err(error)?;
            if state.rpc.bound(slot) {
                return Err(Error::new(ErrorCode::WrongType));
            }
            limit
        };
        if len > limit {
            return Err(error(MessageError::TooLong(limit)));
        }
        user_buffer::validate(
            domain,
            hardware::FLASH,
            live,
            address,
            len,
            user_buffer::Access::Read,
            1,
        )?;
        let pid = scheduler::current_pid().unwrap();
        if WAITS.borrow(cs).borrow().ticket(pid).is_some() {
            return Err(Error::new(ErrorCode::Busy));
        }
        #[cfg(feature = "mpu-queue-cost")]
        {
            crate::queue_cost_fixture::q(1);
            if slot == 13 && tag & 0xffff_0000 == 0x4341_0000 && len == 4 {
                let status = u32::from_le_bytes(unsafe { (address as *const [u8; 4]).read() });
                crate::queue_cost_fixture::thread_return(tag & 0xffff, status);
            }
            if slot == 13 && tag == 0x444f_0008 && len == 4 {
                crate::queue_cost_fixture::thread_done(unsafe { core::slice::from_raw_parts(address as *const u8, 4) });
            }
        }
        let result = (|| {
            let mut waits = WAITS.borrow(cs).borrow_mut();
            let now = crate::timer::systick::now();
            expire(cs, &mut waits, now);
            #[cfg(feature = "mpu-queue-cost")]
            crate::queue_cost_fixture::q(2);
            let mut state = STATE.borrow(cs).borrow_mut();
            if waits.has_pending() || cfg!(feature = "mpu-queue-cost") {
                pump(cs, &mut state, &mut waits, slot, now);
            }
            #[cfg(feature = "mpu-queue-cost")]
            crate::queue_cost_fixture::q(3);
            if waits.ticket(pid).is_some() {
                return Err(Error::new(ErrorCode::Busy));
            }
            // Validation excludes kernel RAM; the mask keeps the caller suspended.
            let user_bytes = if len == 0 { &[] } else {
                unsafe { core::slice::from_raw_parts(address as *const u8, len) }
            };
            // Cost fixtures retain the measured enqueue/pump path and work counts.
            if !cfg!(feature = "mpu-queue-cost") && state.bank.is_empty(slot).unwrap() && waits.has_pending() {
                let key = key(slot, WaitKind::QueueReceive);
                let mut cached = None;
                while let Some(ticket) = waits.select_with_priorities(key, now,
                    || *cached.get_or_insert_with(|| scheduler::task_priorities_in(cs))) {
                    if scheduler::has_trace_hook() { cached.get_or_insert_with(|| scheduler::task_priorities_in(cs)); }
                    let receiver = state.receiving[ticket.pid()].expect("receive record");
                    assert_eq!(receiver.ticket, ticket);
                    let required = len + if receiver.raw { 0 } else { HEADER_BYTES };
                    let outcome = if receiver.capacity < required { Outcome::Failed } else { Outcome::Granted };
                    let completion = waits.finish(ticket, key, outcome, now).unwrap();
                    assert_eq!(completion.outcome(), outcome);
                    state.receiving[ticket.pid()] = None;
                    if outcome == Outcome::Failed {
                        deliver(cs, completion, Some(Reply::error(error(MessageError::Short(required)))));
                        continue;
                    }
                    state.bank.account_direct_handoff(slot, len).unwrap();
                    copy_out(cs, receiver, tag, user_bytes);
                    deliver(cs, completion, Some(Reply::success(len as u32)));
                    return Ok(if diagnostic { 1 } else { 0 });
                }
            }
            let sent = state.bank.send(slot, tag, user_bytes);
            #[cfg(feature = "mpu-queue-cost")]
            crate::queue_cost_fixture::q(4);
            match sent {
                Ok(()) => {
                    if waits.has_pending() || cfg!(feature = "mpu-queue-cost") {
                        pump(cs, &mut state, &mut waits, slot, now);
                    }
                    Ok(if diagnostic { 1 } else { 0 })
                }
                Err(MessageError::Full) => {
                    if diagnostic {
                        state.bank.count_drop(slot).unwrap();
                        return Ok(0);
                    }
                    if matches!(wait, Wait::Poll | Wait::For(0)) {
                        return Err(Error::new(ErrorCode::TimeoutNotSubmitted));
                    }
                    #[cfg(feature = "mpu-queue-cost")]
                    let wait = if slot == crate::queue_cost_fixture::model::AUXILIARY
                        && pid != crate::queue_cost_fixture::caller() {
                        crate::queue_cost_fixture::auxiliary_wait(pid, tag, len, wait, now)
                    } else { wait };
                    let ticket = waits
                        .begin(
                            pid,
                            key(slot, WaitKind::QueueSend),
                            wait,
                            now,
                            live.start | VERSIONED_CONTEXT,
                        )
                        .map_err(native_wait_error)?;
                    COPIES.borrow(cs).borrow_mut()[pid][..len].copy_from_slice(user_bytes);
                    state.sending[pid] = Some(Sending {
                        ticket,
                        tag,
                        len,
                        rpc: false,
                    });
                    scheduler::block_current_in(cs, None);
                    #[cfg(feature = "mpu-probe")]
                    super::deadline_probe::registered(
                        ticket,
                        key(slot, WaitKind::QueueSend),
                        wait,
                        now,
                    );
                    Ok(0)
                }
                Err(e) => Err(error(e)),
            }
        })();
        #[cfg(feature = "mpu-queue-cost")]
        crate::queue_cost_fixture::q(5);
        scheduler::request_preemption_if_needed_in(cs);
        result
    })();
    #[cfg(feature = "mpu-queue-cost")]
    crate::queue_cost_fixture::q(6);
    result
}

#[cfg(feature = "mpu-queue-cost")]
pub(super) fn cost_occupied(cs: &CriticalSection, slot: usize) -> u32 {
    STATE.borrow(cs).borrow().bank.stats(slot).unwrap().queued as u32
}

pub(super) fn receive(
    cs: &CriticalSection,
    slot: usize,
    address: usize,
    capacity: usize,
    wait: Wait,
    domain: Domain,
    live: Region,
) -> Result<u32, Error> {
    receive_format(cs, slot, address, capacity, wait, domain, live, false)
}

pub(super) fn receive_bytes(
    cs: &CriticalSection,
    slot: usize,
    address: usize,
    capacity: usize,
    wait: Wait,
    domain: Domain,
    live: Region,
) -> Result<u32, Error> {
    receive_format(cs, slot, address, capacity, wait, domain, live, true)
}

fn receive_format(
    cs: &CriticalSection,
    slot: usize,
    address: usize,
    capacity: usize,
    wait: Wait,
    domain: Domain,
    live: Region,
    raw: bool,
) -> Result<u32, Error> {
    if STATE.borrow(cs).borrow().rpc.bound(slot) {
        return Err(Error::new(ErrorCode::WrongType));
    }
    wait.validate().map_err(native_wait_error)?;
    let prefix = if raw { 0 } else { HEADER_BYTES };
    if capacity < prefix {
        return Err(error(MessageError::Short(prefix)));
    }
    if capacity > prefix + MAX_PAYLOAD {
        return Err(Error::detail(
            ErrorCode::InvalidArgument,
            (prefix + MAX_PAYLOAD) as u32,
        ));
    }
    user_buffer::validate(
        domain,
        hardware::FLASH,
        live,
        address,
        capacity,
        user_buffer::Access::Write,
        1,
    )?;
    STATE.borrow(cs).borrow().bank.limit(slot).map_err(error)?;
    let result = (|| {
        let mut waits = WAITS.borrow(cs).borrow_mut();
        let now = crate::timer::systick::now();
        expire(cs, &mut waits, now);
        let mut state = STATE.borrow(cs).borrow_mut();
        pump(cs, &mut state, &mut waits, slot, now);
        let pid = scheduler::current_pid().unwrap();
        if waits.ticket(pid).is_some() {
            return Err(Error::new(ErrorCode::Busy));
        }
        match state.bank.front(slot, capacity + HEADER_BYTES - prefix) {
            Ok(message) => {
                let len = message.bytes.len();
                // Immediate delivery has no wait ticket; the validated current
                // domain and live frame are used directly, without a fake ticket.
                let header = message::header(message.tag, len);
                copy_validated(
                    address,
                    capacity,
                    if raw { &[] } else { &header },
                    message.bytes,
                );
                consume(cs, &mut state, &mut waits, slot, now).unwrap();
                Ok(len as u32)
            }
            Err(MessageError::Empty) => {
                let ticket = waits
                    .begin(
                        pid,
                        key(slot, WaitKind::QueueReceive),
                        wait,
                        now,
                        live.start | VERSIONED_CONTEXT,
                    )
                    .map_err(native_wait_error)?;
                state.receiving[pid] = Some(Receiving {
                    ticket,
                    address,
                    capacity,
                    live,
                    kind: WaitKind::QueueReceive,
                    raw,
                });
                scheduler::block_current_in(cs, None);
                #[cfg(feature = "mpu-probe")]
                super::deadline_probe::registered(
                    ticket,
                    key(slot, WaitKind::QueueReceive),
                    wait,
                    now,
                );
                Ok(0)
            }
            Err(MessageError::Short(required)) if raw => {
                Err(error(MessageError::Short(required - HEADER_BYTES)))
            }
            Err(e) => Err(error(e)),
        }
    })();
    scheduler::request_preemption_if_needed_in(cs);
    result
}

pub(super) fn inspect(slot: usize) -> Result<u32, Error> {
    free(|cs| inspect_in(cs, slot))
}

pub(super) fn inspect_in(cs: &CriticalSection, slot: usize) -> Result<u32, Error> {
    {
        STATE
            .borrow(cs)
            .borrow()
            .bank
            .stats(slot)
            .map(|s| s.queued as u32)
            .map_err(error)
    }
}

pub(super) fn log_inspect(
    cs: &CriticalSection,
    slot: usize,
    address: usize,
    capacity: usize,
    domain: Domain,
    live: Region,
) -> Result<u32, Error> {
    if capacity < message::STATS_BYTES {
        return Err(error(MessageError::Short(message::STATS_BYTES)));
    }
    if capacity > message::STATS_BYTES {
        return Err(Error::detail(
            ErrorCode::InvalidArgument,
            message::STATS_BYTES as u32,
        ));
    }
    user_buffer::validate(
        domain,
        hardware::FLASH,
        live,
        address,
        capacity,
        user_buffer::Access::Write,
        1,
    )?;
    {
        let bytes = STATE
            .borrow(cs)
            .borrow()
            .bank
            .stats(slot)
            .map_err(error)?
            .encode();
        copy_packet_in(cs,
            scheduler::current_pid().unwrap(),
            live,
            address,
            capacity,
            &[],
            &bytes,
        );
        Ok(message::STATS_BYTES as u32)
    }
}
