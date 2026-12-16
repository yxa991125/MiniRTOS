// Protected message runtime. Every mutation is serialized with the shared
// wait table; user data is copied before it can become a queued/pending send.
use super::{
    COPIES, PlatformBackend, Services, VERSIONED_CONTEXT, deliver, gate, native_wait_error,
    scheduler, with_waits,
};
use core::cell::RefCell;
use cortex_m::interrupt::Mutex;
use cortexos_arch_cm::critical::{CriticalSection, free};
use cortexos_types::{
    domain::Region,
    message::{self, ChannelSpec, HEADER_BYTES, MAX_PAYLOAD, MessageBank, MessageError},
    rpc::{self as model, RequestId, RpcSpec, RpcTable},
    service_policy::{MAX_SERVICE_OBJECTS, ObjectKind},
    slot::Slot,
    syscall_abi::{Error, ErrorCode, Reply},
    wait::{Completion, Outcome, Ticket, Wait, WaitKey, WaitKind},
};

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
    sending: [Slot<Sending>; scheduler::MAX_TASKS],
    receiving: [Slot<Receiving>; scheduler::MAX_TASKS],
}
static STATE: Mutex<RefCell<Runtime>> = Mutex::new(RefCell::new(Runtime {
    bank: Bank::new(),
    rpc: RpcTable::new(),
    stale_replies: 0,
    sending: [Slot::Empty; scheduler::MAX_TASKS],
    receiving: [Slot::Empty; scheduler::MAX_TASKS],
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
        if let Some(sending) = state.sending[pid].get().filter(|p| p.ticket == ticket) {
            if sending.rpc {
                let call = state.rpc.call(pid).unwrap();
                state.rpc.clear(pid, call.id).unwrap();
            }
            state.sending[pid] = Slot::Empty;
            COPIES.borrow(cs).borrow_mut().clear(pid, sending.len);
        }
        if state.receiving[pid]
            .as_ref()
            .is_some_and(|p| p.ticket == ticket)
        {
            state.receiving[pid] = Slot::Empty;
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
    copy_packet_in(
        cs,
        receiver.ticket.pid(),
        receiver.live,
        receiver.address,
        receiver.capacity,
        if receiver.raw { &[] } else { &header },
        payload,
    );
}

// Constructed and consumed under one service mask. Deferred operations store
// only raw coordinates and must validate again against the saved receiver.
pub(super) struct Output {
    address: usize,
    capacity: usize,
}

impl Output {
    pub(super) fn new(
        domain: gate::TaskDomain,
        live: Region,
        address: usize,
        capacity: usize,
    ) -> Result<Self, Error> {
        domain.output(live, address, capacity)?;
        Ok(Self { address, capacity })
    }

    pub(super) fn copy(self, header: &[u8], payload: &[u8]) {
        let Self { address, capacity } = self;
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
    let domain = gate::TaskDomain::for_receiver(cs, pid);
    Output::new(domain, live, address, capacity)
        .expect("invalid saved receive buffer")
        .copy(header, payload);
}

fn publish(
    cs: &CriticalSection,
    state: &mut Runtime,
    waits: &mut gate::Waits,
    slot: usize,
    tag: u32,
    user_bytes: &[u8],
    now: u32,
) -> Result<(), MessageError> {
    let len = user_bytes.len();
    // A pop refills from waiting senders before releasing the mask.
    // Only an empty FIFO can have eligible receivers, all handled here.
    if waits.has_pending() && state.bank.is_empty(slot).unwrap() {
        let key = key(slot, WaitKind::QueueReceive);
        let mut cached = None;
        while let Some(ticket) = waits.select_with_priorities(key, now, || {
            *cached.get_or_insert_with(|| scheduler::task_priorities_in(cs))
        }) {
            if scheduler::has_trace_hook() {
                cached.get_or_insert_with(|| scheduler::task_priorities_in(cs));
            }
            let receiver = state.receiving[ticket.pid()].get().expect("receive record");
            assert_eq!(receiver.ticket, ticket);
            let required = len + if receiver.raw { 0 } else { HEADER_BYTES };
            let outcome = if receiver.capacity < required {
                Outcome::Failed
            } else {
                Outcome::Granted
            };
            let completion = waits.finish(ticket, key, outcome, now).unwrap();
            assert_eq!(completion.outcome(), outcome);
            state.receiving[ticket.pid()] = Slot::Empty;
            if outcome == Outcome::Failed {
                deliver(
                    cs,
                    completion,
                    Some(Reply::error(error(MessageError::Short(required)))),
                );
                continue;
            }
            state.bank.account_direct_handoff(slot, len).unwrap();
            copy_out(cs, receiver, tag, user_bytes);
            deliver(cs, completion, Some(Reply::success(len as u32)));
            return Ok(());
        }
    }
    state.bank.send(slot, tag, user_bytes)
}

fn consume(
    cs: &CriticalSection,
    state: &mut Runtime,
    waits: &mut gate::Waits,
    slot: usize,
    now: u32,
) -> Result<(), MessageError> {
    // Senders block only on a full FIFO. One pop creates exactly one vacancy;
    // refill it before a new caller can overtake the highest-priority sender.
    let refill = waits.has_pending() && !state.bank.has_space(slot)?;
    state.bank.pop(slot)?;
    if !refill {
        return Ok(());
    }
    let Some(ticket) = waits.select_with_priorities(key(slot, WaitKind::QueueSend), now, || {
        scheduler::task_priorities_in(cs)
    }) else {
        return Ok(());
    };
    let sending = state.sending[ticket.pid()].get().expect("send record");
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
    {
        let mut copies = COPIES.borrow(cs).borrow_mut();
        let bytes = copies
            .slice_mut(ticket.pid(), sending.len)
            .expect("validated pending send");
        state
            .bank
            .send_meta(slot, sending.tag, extra, bytes)
            .unwrap();
        bytes.fill(0);
    }
    if sending.rpc {
        state
            .rpc
            .submitted(ticket.pid(), RequestId::from_raw(sending.tag).unwrap());
    }
    state.sending[ticket.pid()] = Slot::Empty;
    deliver(
        cs,
        completion,
        Some(Reply::success(if sending.rpc { sending.tag } else { 0 })),
    );
    Ok(())
}

// Trusted fixture I/O runs in the real SysTick before expiry scanning. It
// shares the SVC commit helpers, so selection must reject an expired ticket
// even when that ticket is still present. No user pointer or callback is used.
#[cfg(feature = "mpu-probe-fixture")]
pub fn probe_irq_io(send: bool, now: u32) {
    free(|cs| {
        let mut waits = super::WAITS.borrow(cs).borrow_mut();
        let mut state = STATE.borrow(cs).borrow_mut();
        if send {
            publish(cs, &mut state, &mut waits, 10, 800, b"irq", now).unwrap();
        } else {
            assert_eq!(state.bank.front(10, 200).unwrap().tag, 801);
            consume(cs, &mut state, &mut waits, 10, now).unwrap();
        }
    });
}

#[cfg(feature = "mpu-probe-fixture")]
#[inline(never)]
pub fn send<B: PlatformBackend>(
    slot: usize,
    address: usize,
    len: usize,
    tag: u32,
    wait: Wait,
    domain: cortexos_types::domain::Domain,
    live: Region,
) -> Result<u32, Error> {
    let domain = gate::TaskDomain::checked(domain)?;
    free(|cs| send_in::<B>(cs, slot, address, len, tag, wait, domain, live))
}

#[inline(never)]
pub(super) fn send_in<B: PlatformBackend>(
    cs: &CriticalSection,
    slot: usize,
    address: usize,
    len: usize,
    tag: u32,
    wait: Wait,
    domain: gate::TaskDomain,
    live: Region,
) -> Result<u32, Error> {
    send_inner::<B>(cs, slot, address, len, tag, wait, domain, live, false)
}

pub(super) fn log_submit<B: PlatformBackend>(
    cs: &CriticalSection,
    slot: usize,
    address: usize,
    len: usize,
    domain: gate::TaskDomain,
    live: Region,
) -> Result<u32, Error> {
    let pid = scheduler::current_pid().ok_or(Error::new(ErrorCode::WrongContext))?;
    send_inner::<B>(
        cs,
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
fn send_inner<B: PlatformBackend>(
    cs: &CriticalSection,
    slot: usize,
    address: usize,
    len: usize,
    tag: u32,
    wait: Wait,
    domain: gate::TaskDomain,
    live: Region,
    diagnostic: bool,
) -> Result<u32, Error> {
    wait.validate().map_err(native_wait_error)?;
    with_waits(cs, |waits| {
        let mut state = STATE.borrow(cs).borrow_mut();
        let limit = state.bank.limit(slot).map_err(error)?;
        if state.rpc.bound(slot) {
            return Err(Error::new(ErrorCode::WrongType));
        }
        if len > limit {
            return Err(error(MessageError::TooLong(limit)));
        }
        domain.input(live, address, len)?;
        let pid = scheduler::current_pid().unwrap();
        if waits.ticket(pid).is_some() {
            return Err(Error::new(ErrorCode::Busy));
        }
        let now = cortexos_core::timer::systick::now();
        if waits.expiry_candidates(now) != 0 {
            // Expiry may need STATE to discard a staged send or receive.
            drop(state);
            gate::expire::<Services<B>>(cs, waits, now);
            state = STATE.borrow(cs).borrow_mut();
        }
        // Validation excludes kernel RAM; the mask keeps the caller suspended.
        let user_bytes = if len == 0 {
            &[]
        } else {
            unsafe { core::slice::from_raw_parts(address as *const u8, len) }
        };
        match publish(cs, &mut state, waits, slot, tag, user_bytes, now) {
            Ok(()) => Ok(if diagnostic { 1 } else { 0 }),
            Err(MessageError::Full) => {
                if diagnostic {
                    state.bank.count_drop(slot).unwrap();
                    return Ok(0);
                }
                if matches!(wait, Wait::Poll | Wait::For(0)) {
                    return Err(Error::new(ErrorCode::TimeoutNotSubmitted));
                }
                if pid >= scheduler::MAX_TASKS || len > gate::CopyStaging::cap(pid) {
                    return Err(Error::new(ErrorCode::Capacity));
                }
                let ticket = gate::begin_wait(
                    waits,
                    pid,
                    key(slot, WaitKind::QueueSend),
                    wait,
                    now,
                    live.start | VERSIONED_CONTEXT,
                )
                .map_err(native_wait_error)?;
                COPIES
                    .borrow(cs)
                    .borrow_mut()
                    .slice_mut(pid, len)
                    .expect("validated staging capacity")
                    .copy_from_slice(user_bytes);
                state.sending[pid] = Slot::Occupied(Sending {
                    ticket,
                    tag,
                    len,
                    rpc: false,
                });
                scheduler::block_current_in(cs, None);
                #[cfg(feature = "mpu-probe-fixture")]
                B::registered(ticket, key(slot, WaitKind::QueueSend), wait, now);
                Ok(0)
            }
            Err(e) => Err(error(e)),
        }
    })
}

pub(super) fn receive<B: PlatformBackend>(
    cs: &CriticalSection,
    slot: usize,
    address: usize,
    capacity: usize,
    wait: Wait,
    domain: gate::TaskDomain,
    live: Region,
) -> Result<u32, Error> {
    receive_format::<B>(cs, slot, address, capacity, wait, domain, live, false)
}

pub(super) fn receive_bytes<B: PlatformBackend>(
    cs: &CriticalSection,
    slot: usize,
    address: usize,
    capacity: usize,
    wait: Wait,
    domain: gate::TaskDomain,
    live: Region,
) -> Result<u32, Error> {
    receive_format::<B>(cs, slot, address, capacity, wait, domain, live, true)
}

#[inline(never)]
fn receive_format<B: PlatformBackend>(
    cs: &CriticalSection,
    slot: usize,
    address: usize,
    capacity: usize,
    wait: Wait,
    domain: gate::TaskDomain,
    live: Region,
    raw: bool,
) -> Result<u32, Error> {
    let mut state = STATE.borrow(cs).borrow_mut();
    if state.rpc.bound(slot) {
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
    let destination = Output::new(domain, live, address, capacity)?;
    state.bank.limit(slot).map_err(error)?;
    with_waits(cs, |waits| {
        let now = cortexos_core::timer::systick::now();
        if waits.expiry_candidates(now) != 0 {
            drop(state);
            gate::expire::<Services<B>>(cs, waits, now);
            state = STATE.borrow(cs).borrow_mut();
        }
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
                destination.copy(if raw { &[] } else { &header }, message.bytes);
                consume(cs, &mut state, waits, slot, now).unwrap();
                Ok(len as u32)
            }
            Err(MessageError::Empty) => {
                let ticket = gate::begin_wait(
                    waits,
                    pid,
                    key(slot, WaitKind::QueueReceive),
                    wait,
                    now,
                    live.start | VERSIONED_CONTEXT,
                )
                .map_err(native_wait_error)?;
                state.receiving[pid] = Slot::Occupied(Receiving {
                    ticket,
                    address,
                    capacity,
                    live,
                    kind: WaitKind::QueueReceive,
                    raw,
                });
                scheduler::block_current_in(cs, None);
                #[cfg(feature = "mpu-probe-fixture")]
                B::registered(ticket, key(slot, WaitKind::QueueReceive), wait, now);
                Ok(0)
            }
            Err(MessageError::Short(required)) if raw => {
                Err(error(MessageError::Short(required - HEADER_BYTES)))
            }
            Err(e) => Err(error(e)),
        }
    })
}

#[cfg(feature = "uart-fixture")]
pub fn inspect(slot: usize) -> Result<u32, Error> {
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
    domain: gate::TaskDomain,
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
    let destination = Output::new(domain, live, address, capacity)?;
    {
        let bytes = STATE
            .borrow(cs)
            .borrow()
            .bank
            .stats(slot)
            .map_err(error)?
            .encode();
        destination.copy(&[], &bytes);
        Ok(message::STATS_BYTES as u32)
    }
}
