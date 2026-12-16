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
    domain: gate::TaskDomain,
    live: Region,
) -> Result<(), Error> {
    let limit = STATE.borrow(cs).borrow().bank.limit(slot).map_err(error)?;
    if len > limit || len > model::MAX_PAYLOAD {
        return Err(error(MessageError::TooLong(limit.min(model::MAX_PAYLOAD))));
    }
    domain.input(live, address, len)
}
fn output(
    address: usize,
    capacity: usize,
    domain: gate::TaskDomain,
    live: Region,
    header: usize,
) -> Result<Output, Error> {
    if capacity < header {
        return Err(error(MessageError::Short(header)));
    }
    if capacity > header + model::MAX_PAYLOAD {
        return Err(Error::detail(
            ErrorCode::InvalidArgument,
            (header + model::MAX_PAYLOAD) as u32,
        ));
    }
    Output::new(domain, live, address, capacity)
}

#[inline(never)]
pub(crate) fn submit<B: PlatformBackend>(
    cs: &CriticalSection,
    slot: usize,
    address: usize,
    len: usize,
    opcode: u32,
    wait: Wait,
    domain: gate::TaskDomain,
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
    with_waits(cs, |waits| {
        let now = cortexos_core::timer::systick::now();
        gate::expire::<Services<B>>(cs, waits, now);
        let mut guard = STATE.borrow(cs).borrow_mut();
        let state = &mut *guard;
        let pid = scheduler::current_pid().unwrap();
        if waits.ticket(pid).is_some() {
            return Err(Error::new(ErrorCode::Busy));
        }
        let (_, spec) = state
            .rpc
            .request(slot)
            .ok_or(Error::new(ErrorCode::WrongType))?;
        let id = state.rpc.reserve(pid, slot, opcode).map_err(rpc_error)?;
        // The policy binds exactly one acceptor. Never bypass a queued request.
        let accept = key(slot, WaitKind::RpcAccept);
        let receiver = state.receiving[spec.server].get().filter(|r| {
            r.kind == WaitKind::RpcAccept
                && waits.eligible(r.ticket, accept, now)
                && state.bank.is_empty(slot).unwrap()
        });
        if let Some(r) = receiver.filter(|r| r.capacity >= model::REQUEST_HEADER + len) {
            state.bank.account_direct_handoff(slot, len).unwrap();
            state.rpc.submitted(pid, id);
            state.rpc.accepted(spec.server, slot, id).unwrap();
            copy_packet_in(
                cs,
                spec.server,
                r.live,
                r.address,
                r.capacity,
                &model::request_header(id, opcode, len),
                user_bytes,
            );
            complete_receiver(cs, state, waits, r, accept, now, Ok(len as u32));
            return Ok(id.raw());
        }
        match state.bank.send_meta(slot, id.raw(), opcode, user_bytes) {
            Ok(()) => {
                state.rpc.submitted(pid, id);
                if let Some(r) = receiver {
                    // Short accept leaves the submitted request at the FIFO head.
                    let short = error(MessageError::Short(model::REQUEST_HEADER + len));
                    complete_receiver(cs, state, waits, r, accept, now, Err(short));
                }
                Ok(id.raw())
            }
            Err(MessageError::Full) => {
                if pid >= scheduler::MAX_TASKS || len > gate::CopyStaging::cap(pid) {
                    state.rpc.clear(pid, id).unwrap();
                    return Err(Error::new(ErrorCode::Capacity));
                }
                let ticket = match gate::begin_wait(
                    waits,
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
                COPIES
                    .borrow(cs)
                    .borrow_mut()
                    .slice_mut(pid, len)
                    .expect("validated staging capacity")
                    .copy_from_slice(user_bytes);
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
    })
}

#[inline(never)]
pub(crate) fn accept<B: PlatformBackend>(
    cs: &CriticalSection,
    slot: usize,
    address: usize,
    capacity: usize,
    wait: Wait,
    domain: gate::TaskDomain,
    live: Region,
) -> Result<u32, Error> {
    wait.validate().map_err(native_wait_error)?;
    let destination = output(address, capacity, domain, live, model::REQUEST_HEADER)?;
    with_waits(cs, |waits| {
        let now = cortexos_core::timer::systick::now();
        gate::expire::<Services<B>>(cs, waits, now);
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
        match state.bank.front(slot, capacity - 4) {
            Ok(message) => {
                let len = message.bytes.len();
                let id = id(message.tag)?;
                state.rpc.accepted(pid, slot, id).map_err(rpc_error)?;
                destination.copy(
                    &model::request_header(id, message.extra, len),
                    message.bytes,
                );
                consume(cs, state, waits, slot, now).unwrap();
                Ok(len as u32)
            }
            Err(MessageError::Empty) => {
                let ticket = gate::begin_wait(
                    waits,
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
    })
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

fn complete_receiver(
    cs: &CriticalSection,
    state: &mut Runtime,
    waits: &mut gate::Waits,
    receiver: Receiving,
    key: WaitKey,
    now: u32,
    result: Result<u32, Error>,
) {
    let outcome = if result.is_ok() {
        Outcome::Granted
    } else {
        Outcome::Failed
    };
    let completion = waits.finish(receiver.ticket, key, outcome, now).unwrap();
    assert_eq!(completion.outcome(), outcome);
    state.receiving[receiver.ticket.pid()] = Slot::Empty;
    deliver(
        cs,
        completion,
        Some(result.map_or_else(Reply::error, Reply::success)),
    );
}

#[inline(never)]
pub(crate) fn reply<B: PlatformBackend>(
    cs: &CriticalSection,
    slot: usize,
    raw: u32,
    address: usize,
    len: usize,
    domain: gate::TaskDomain,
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
    with_waits(cs, |waits| {
        let now = cortexos_core::timer::systick::now();
        gate::expire::<Services<B>>(cs, waits, now);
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
        // Only this route can have become ready. A short receiver still
        // needs the mailbox copy, so it can retry with a larger destination.
        let client = route.client;
        let reply = key(slot, WaitKind::Reply);
        let receiver = state.receiving[client]
            .get()
            .filter(|r| r.kind == WaitKind::Reply && waits.eligible(r.ticket, reply, now));
        if let Some(r) = receiver.filter(|r| r.capacity >= HEADER_BYTES + len) {
            state
                .bank
                .account_mailbox_handoff(slot, route.index, raw, len)
                .map_err(error)?;
            state.rpc.replied(client);
            copy_out(cs, r, raw, user_bytes);
            state.rpc.clear(client, id).unwrap();
            complete_receiver(cs, state, waits, r, reply, now, Ok(len as u32));
        } else {
            state
                .bank
                .mailbox_write(slot, route.index, raw, user_bytes)
                .map_err(error)?;
            state.rpc.replied(client);
            if let Some(r) = receiver {
                let short = error(MessageError::Short(HEADER_BYTES + len));
                complete_receiver(cs, state, waits, r, reply, now, Err(short));
            }
        }
        Ok(0)
    })
}

#[cfg(feature = "uart-fixture")]
pub fn stale_reply_count_in(cs: &CriticalSection) -> u32 {
    STATE.borrow(cs).borrow().stale_replies
}

#[cfg(feature = "uart-fixture")]
pub fn stale_reply_count() -> u32 {
    free(stale_reply_count_in)
}

#[inline(never)]
pub(crate) fn wait_reply<B: PlatformBackend>(
    cs: &CriticalSection,
    slot: usize,
    raw: u32,
    address: usize,
    capacity: usize,
    wait: Wait,
    domain: gate::TaskDomain,
    live: Region,
) -> Result<u32, Error> {
    let id = id(raw)?;
    wait.validate().map_err(native_wait_error)?;
    let destination = output(address, capacity, domain, live, HEADER_BYTES)?;
    with_waits(cs, |waits| {
        let now = cortexos_core::timer::systick::now();
        gate::expire::<Services<B>>(cs, waits, now);
        let mut guard = STATE.borrow(cs).borrow_mut();
        let state = &mut *guard;
        let pid = scheduler::current_pid().unwrap();
        let (call, index) = state.rpc.waiting(pid, slot, id).map_err(rpc_error)?;
        if waits.ticket(pid).is_some() {
            return Err(Error::new(ErrorCode::Busy));
        }
        if call.phase == Phase::Replied {
            let message = state
                .bank
                .mailbox_front(slot, index, raw, capacity)
                .map_err(error)?;
            let len = message.bytes.len();
            destination.copy(&message::header(raw, len), message.bytes);
            state.bank.mailbox_take(slot, index, raw).unwrap();
            state.rpc.clear(pid, id).unwrap();
            return Ok(len as u32);
        }
        if matches!(wait, Wait::Poll | Wait::For(0)) {
            return Err(Error::new(ErrorCode::NotReady));
        }
        let ticket = gate::begin_wait(
            waits,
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
    })
}
