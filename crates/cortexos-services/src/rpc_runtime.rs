// RPC shares the queue pool and wait owner; no business state or callbacks.
use super::*;
use cortexos_types::rpc::{Phase, RpcError};

fn rpc_error(e: RpcError) -> Error {
    Error::new(match e {
        RpcError::Busy => ErrorCode::Busy,
        RpcError::Capacity => ErrorCode::Capacity,
        RpcError::Denied => ErrorCode::Denied,
        RpcError::Stale => ErrorCode::StaleRequest,
        RpcError::NotReady => ErrorCode::NotReady,
        RpcError::Configuration => ErrorCode::NotConfigured,
    })
}
fn id(raw: u32) -> Result<RequestId, Error> {
    RequestId::from_raw(raw).ok_or(Error::new(ErrorCode::InvalidArgument))
}
fn input(
    cs: &CriticalSection,
    slot: usize,
    address: usize,
    len: usize,
    domain: Domain,
    live: Region,
) -> Result<(), Error> {
    let limit = STATE.borrow(cs).borrow().bank.limit(slot).map_err(error)?;
    if len > limit || len > model::MAX_PAYLOAD {
        return Err(error(MessageError::TooLong(limit.min(model::MAX_PAYLOAD))));
    }
    gate::input(domain, live, address, len)
}
fn output(
    address: usize,
    capacity: usize,
    domain: Domain,
    live: Region,
    header: usize,
) -> Result<(), Error> {
    if capacity < header {
        return Err(error(MessageError::Short(header)));
    }
    if capacity > header + model::MAX_PAYLOAD {
        return Err(Error::detail(
            ErrorCode::InvalidArgument,
            (header + model::MAX_PAYLOAD) as u32,
        ));
    }
    gate::output(domain, live, address, capacity)
}

pub(crate) fn submit<B: PlatformBackend>(
    cs: &CriticalSection,
    slot: usize,
    address: usize,
    len: usize,
    opcode: u32,
    wait: Wait,
    domain: Domain,
    live: Region,
) -> Result<u32, Error> {
    wait.validate().map_err(native_wait_error)?;
    input(cs, slot, address, len, domain, live)?;
    // Validated, disjoint caller memory remains immutable under the SVC mask.
    let user_bytes = if len == 0 {
        &[]
    } else {
        unsafe { core::slice::from_raw_parts(address as *const u8, len) }
    };
    let result = (|| {
        let mut waits = WAITS.borrow(cs).borrow_mut();
        let now = cortexos_core::timer::systick::now();
        gate::expire::<Services<B>>(cs, &mut waits, now);
        let mut guard = STATE.borrow(cs).borrow_mut();
        let state = &mut *guard;
        let pid = scheduler::current_pid().unwrap();
        if waits.ticket(pid).is_some() {
            return Err(Error::new(ErrorCode::Busy));
        }
        state
            .rpc
            .request(slot)
            .ok_or(Error::new(ErrorCode::WrongType))?;
        pump(cs, state, &mut waits, slot, now);
        let id = state.rpc.reserve(pid, slot, opcode).map_err(rpc_error)?;
        match state.bank.send_meta(slot, id.raw(), opcode, user_bytes) {
            Ok(()) => {
                state.rpc.submitted(pid, id);
                pump(cs, state, &mut waits, slot, now);
                Ok(id.raw())
            }
            Err(MessageError::Full) => {
                let ticket = match waits.begin(
                    pid,
                    key(slot, WaitKind::QueueSend),
                    wait,
                    now,
                    live.start | VERSIONED_CONTEXT,
                ) {
                    Ok(ticket) => ticket,
                    Err(e) => {
                        state.rpc.clear(pid, id).unwrap();
                        return Err(if e == cortexos_types::wait::WaitError::WouldBlock {
                            Error::new(ErrorCode::TimeoutNotSubmitted)
                        } else {
                            native_wait_error(e)
                        });
                    }
                };
                COPIES.borrow(cs).borrow_mut()[pid][..len].copy_from_slice(user_bytes);
                state.sending[pid] = Slot::Occupied(Sending {
                    ticket,
                    tag: id.raw(),
                    len,
                    rpc: true,
                });
                scheduler::block_current_in(cs, None);
                Ok(0)
            }
            Err(e) => {
                state.rpc.clear(pid, id).unwrap();
                Err(error(e))
            }
        }
    })();
    scheduler::request_preemption_if_needed_in(cs);
    result
}

pub(crate) fn accept<B: PlatformBackend>(
    cs: &CriticalSection,
    slot: usize,
    address: usize,
    capacity: usize,
    wait: Wait,
    domain: Domain,
    live: Region,
) -> Result<u32, Error> {
    wait.validate().map_err(native_wait_error)?;
    output(address, capacity, domain, live, model::REQUEST_HEADER)?;
    let result = (|| {
        let mut waits = WAITS.borrow(cs).borrow_mut();
        let now = cortexos_core::timer::systick::now();
        gate::expire::<Services<B>>(cs, &mut waits, now);
        let mut guard = STATE.borrow(cs).borrow_mut();
        let state = &mut *guard;
        let pid = scheduler::current_pid().unwrap();
        let (_, spec) = state
            .rpc
            .request(slot)
            .ok_or(Error::new(ErrorCode::WrongType))?;
        if spec.server != pid {
            return Err(Error::new(ErrorCode::Denied));
        }
        if waits.ticket(pid).is_some() {
            return Err(Error::new(ErrorCode::Busy));
        }
        pump(cs, state, &mut waits, slot, now);
        match state.bank.front(slot, capacity - 4) {
            Ok(message) => {
                let len = message.bytes.len();
                let id = id(message.tag)?;
                state.rpc.accepted(pid, slot, id).map_err(rpc_error)?;
                copy_packet_in(
                    cs,
                    pid,
                    live,
                    address,
                    capacity,
                    &model::request_header(id, message.extra, len),
                    message.bytes,
                );
                consume(cs, state, &mut waits, slot, now).unwrap();
                Ok(len as u32)
            }
            Err(MessageError::Empty) => {
                let ticket = waits
                    .begin(
                        pid,
                        key(slot, WaitKind::RpcAccept),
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
                    kind: WaitKind::RpcAccept,
                    raw: false,
                });
                scheduler::block_current_in(cs, None);
                Ok(0)
            }
            Err(MessageError::Short(size)) => Err(error(MessageError::Short(size + 4))),
            Err(e) => Err(error(e)),
        }
    })();
    scheduler::request_preemption_if_needed_in(cs);
    result
}

fn collect(
    cs: &CriticalSection,
    state: &mut Runtime,
    pid: usize,
    id: RequestId,
    slot: usize,
    index: usize,
    address: usize,
    capacity: usize,
    live: Region,
) -> Result<u32, Error> {
    let message = state
        .bank
        .mailbox_front(slot, index, id.raw(), capacity)
        .map_err(error)?;
    let len = message.bytes.len();
    copy_packet_in(
        cs,
        pid,
        live,
        address,
        capacity,
        &message::header(id.raw(), len),
        message.bytes,
    );
    state.bank.mailbox_take(slot, index, id.raw()).unwrap();
    state.rpc.clear(pid, id).unwrap();
    Ok(len as u32)
}

pub(super) fn abandon(state: &mut Runtime, pid: usize, id: RequestId) {
    let call = state.rpc.call(pid).unwrap();
    let spec = state.rpc.spec(call.service);
    let (_, index) = state.rpc.waiting(pid, spec.reply, id).unwrap();
    if call.phase == Phase::Replied {
        state
            .bank
            .mailbox_take(spec.reply, index, id.raw())
            .unwrap();
    }
    state.rpc.clear(pid, id).unwrap();
}

fn pump_replies(
    cs: &CriticalSection,
    state: &mut Runtime,
    waits: &mut WaitTable<{ scheduler::MAX_TASKS }>,
    now: u32,
) {
    for pid in 0..scheduler::MAX_TASKS {
        let Some(receiver) = state.receiving[pid].get().filter(|r| r.kind == WaitKind::Reply) else {
            continue;
        };
        let call = state.rpc.call(pid).unwrap();
        if call.phase != Phase::Replied {
            continue;
        }
        let spec = state.rpc.spec(call.service);
        let key = key(spec.reply, WaitKind::Reply);
        if !waits.eligible(receiver.ticket, key, now) {
            continue;
        }
        let (_, index) = state.rpc.waiting(pid, spec.reply, call.id).unwrap();
        let result = collect(
            cs,
            state,
            pid,
            call.id,
            spec.reply,
            index,
            receiver.address,
            receiver.capacity,
            receiver.live,
        );
        let outcome = if result.is_ok() {
            Outcome::Granted
        } else {
            Outcome::Failed
        };
        let completion = waits.finish(receiver.ticket, key, outcome, now).unwrap();
        assert_eq!(completion.outcome(), outcome);
        state.receiving[pid] = Slot::Empty;
        deliver(
            cs,
            completion,
            Some(match result {
                Ok(len) => Reply::success(len),
                Err(e) => Reply::error(e),
            }),
        );
    }
}

pub(crate) fn reply<B: PlatformBackend>(
    cs: &CriticalSection,
    slot: usize,
    raw: u32,
    address: usize,
    len: usize,
    domain: Domain,
    live: Region,
) -> Result<u32, Error> {
    let id = id(raw)?;
    input(cs, slot, address, len, domain, live)?;
    // As in submit, validation and use share the caller's kernel mask epoch.
    let user_bytes = if len == 0 {
        &[]
    } else {
        unsafe { core::slice::from_raw_parts(address as *const u8, len) }
    };
    let result = (|| {
        let mut waits = WAITS.borrow(cs).borrow_mut();
        let now = cortexos_core::timer::systick::now();
        gate::expire::<Services<B>>(cs, &mut waits, now);
        let mut guard = STATE.borrow(cs).borrow_mut();
        let state = &mut *guard;
        let server = scheduler::current_pid().unwrap();
        let route = match state.rpc.route(server, slot, id) {
            Ok(route) => route,
            Err(e) => {
                if e == RpcError::Stale {
                    state.stale_replies = state.stale_replies.saturating_add(1);
                }
                return Err(rpc_error(e));
            }
        };
        state
            .bank
            .mailbox_write(slot, route.index, id.raw(), user_bytes)
            .map_err(error)?;
        state.rpc.replied(route.client);
        pump_replies(cs, state, &mut waits, now);
        Ok(0)
    })();
    scheduler::request_preemption_if_needed_in(cs);
    result
}

#[cfg(feature = "uart-fixture")]
pub fn stale_reply_count_in(cs: &CriticalSection) -> u32 {
    STATE.borrow(cs).borrow().stale_replies
}

#[cfg(feature = "uart-fixture")]
pub fn stale_reply_count() -> u32 {
    free(stale_reply_count_in)
}

pub(crate) fn wait_reply<B: PlatformBackend>(
    cs: &CriticalSection,
    slot: usize,
    raw: u32,
    address: usize,
    capacity: usize,
    wait: Wait,
    domain: Domain,
    live: Region,
) -> Result<u32, Error> {
    let id = id(raw)?;
    wait.validate().map_err(native_wait_error)?;
    output(address, capacity, domain, live, HEADER_BYTES)?;
    let result = (|| {
        let mut waits = WAITS.borrow(cs).borrow_mut();
        let now = cortexos_core::timer::systick::now();
        gate::expire::<Services<B>>(cs, &mut waits, now);
        let mut guard = STATE.borrow(cs).borrow_mut();
        let state = &mut *guard;
        let pid = scheduler::current_pid().unwrap();
        let (call, index) = state.rpc.waiting(pid, slot, id).map_err(rpc_error)?;
        if waits.ticket(pid).is_some() {
            return Err(Error::new(ErrorCode::Busy));
        }
        if call.phase == Phase::Replied {
            return collect(cs, state, pid, id, slot, index, address, capacity, live);
        }
        if matches!(wait, Wait::Poll | Wait::For(0)) {
            return Err(Error::new(ErrorCode::NotReady));
        }
        let ticket = waits
            .begin(
                pid,
                key(slot, WaitKind::Reply),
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
            kind: WaitKind::Reply,
            raw: false,
        });
        scheduler::block_current_in(cs, None);
        Ok(0)
    })();
    scheduler::request_preemption_if_needed_in(cs);
    result
}
