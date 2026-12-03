// Transport acceptance only, not the normal Sender business loop.
use super::*;
use crate::task::rpc::{RequestId, RpcSpec};
const REQUEST: Handle = Handle::from_raw(0xC001_0200);
const REPLY: Handle = Handle::from_raw(0xC001_0201);
const CLOCK: Handle = Handle::from_raw(0xC001_0702);
const GO: Handle = Handle::from_raw(0xC001_0103);
const DONE: Handle = Handle::from_raw(0xC001_0104);
pub(super) const CHANNELS: [gate::ChannelSpec; 2] = [
    gate::ChannelSpec {
        slot: 0,
        depth: 8,
        max_payload: 192,
    },
    gate::ChannelSpec {
        slot: 1,
        depth: 2,
        max_payload: 192,
    },
];
pub(super) const RPCS: [RpcSpec; 1] = [RpcSpec {
    request: 0,
    reply: 1,
    server: 1,
    clients: (1 << 2) | (1 << 3),
}];

#[inline(never)]
pub(super) fn reject_config(images: &[BootImage; 5], pids: &[usize; 5]) {
    let creates = scheduler::trace_counters().task_creates;
    for case in 0..5 {
        reject_one_config(images, pids, case);
        let mut tasks = [0; scheduler::MAX_TASKS];
        assert_eq!(scheduler::list_tasks(&mut tasks), 1);
        assert_eq!(scheduler::trace_counters().task_creates, creates);
        for image in images {
            assert_eq!(
                unsafe { (image.layout().header.start as *const u32).read_volatile() },
                0x1234_ABCD
            );
        }
    }
}
#[inline(never)]
fn reject_one_config(images: &[BootImage; 5], pids: &[usize; 5], case: usize) {
    let mut specs = RPCS;
    let mut count = 1;
    let mut channels = 2;
    match case {
        0 => count = 0,
        1 => specs[0].server = 7,
        2 => specs[0].clients = 1 << 2,
        3 => specs[0].reply = 0,
        4 => channels = 1,
        _ => unreachable!(),
    }
    assert_eq!(
        gate::create_boot_system_with_rpc(
            images,
            pids,
            policy(),
            &CHANNELS[..channels],
            &specs[..count]
        ),
        Err(gate::BootError::Services(
            gate::InstallError::InvalidResource
        ))
    );
}

#[inline(never)]
pub(super) fn policy() -> gate::ServicePolicy {
    let mut p = PolicyBuilder::<MAX_SERVICE_OBJECTS, { scheduler::MAX_TASKS }>::new();
    for (slot, kind) in [
        (0, ObjectKind::MessageQueue),
        (1, ObjectKind::MessageQueue),
        (2, ObjectKind::Clock),
        (3, ObjectKind::Signal),
        (4, ObjectKind::Signal),
    ] {
        p.define(slot, kind).unwrap();
    }
    p.grant(1, REQUEST, Operation::RpcAccept).unwrap();
    p.grant(1, REPLY, Operation::RpcReply).unwrap();
    for pid in [2, 3] {
        p.grant(pid, REQUEST, Operation::RpcSubmit).unwrap();
        p.grant(pid, REPLY, Operation::RpcWait).unwrap();
    }
    for pid in [1, 2, 3] {
        for op in [Operation::ClockNow, Operation::ClockSleep] {
            p.grant(pid, CLOCK, op).unwrap();
        }
    }
    p.grant(2, GO, Operation::SignalGive).unwrap();
    p.grant(3, GO, Operation::SignalWait).unwrap();
    p.grant(3, DONE, Operation::SignalGive).unwrap();
    p.grant(2, DONE, Operation::SignalWait).unwrap();
    p.finish()
}
pub(super) fn parked<T>(_: &'static mut T) -> ! {
    loop {
        gate::sleep(100);
    }
}

pub(super) fn server(state: &'static mut SenderPrivate) -> ! {
    check(state_in_domain(state, 0) && state.bridge_sequence == 0, 300);
    let mut packet = [0; 204];
    loop {
        let request = gate::rpc_accept(REQUEST, &mut packet, Wait::Forever).unwrap();
        state.bridge_sequence += 1;
        check(
            ![&b"full"[..], &b"expired"[..], &b"busy"[..]]
                .contains(&request.payload(&packet).unwrap()),
            325,
        );
        if request.opcode == 2 {
            gate::clock_sleep(CLOCK, 3).unwrap();
        }
        if request.opcode == 7 {
            gate::clock_sleep(CLOCK, 50).unwrap();
        }
        let count = state.bridge_sequence.to_le_bytes();
        let payload = if request.opcode == 8 {
            &count[..]
        } else if request.opcode == 3 {
            &b"short"[..]
        } else {
            request.payload(&packet).unwrap()
        };
        let result = gate::rpc_reply(REPLY, request.id, payload);
        check(
            result.is_ok() || result == Err(Error::new(ErrorCode::StaleRequest)),
            301,
        );
        check(
            gate::rpc_reply(REPLY, request.id, b"duplicate")
                == Err(Error::new(ErrorCode::StaleRequest)),
            302,
        );
    }
}

fn receive(id: RequestId, packet: &mut [u8]) {
    let response = gate::rpc_wait_reply(REPLY, id, packet, Wait::For(100)).unwrap();
    check(response.tag == id.raw(), 303);
}

pub(super) fn client(state: &'static mut CommandPrivate) -> ! {
    check(state_in_domain(state, 1), 304);
    check(gate::call(gate::PROBE_START, 0, 0, 0) == 0, 305);
    gate::clock_sleep(CLOCK, 1).unwrap();
    let source = [b'x'; 192];
    let first = gate::rpc_submit(REQUEST, 1, &source, Wait::Poll).unwrap();
    check(
        gate::rpc_submit(REQUEST, 1, b"busy", Wait::Poll) == Err(Error::new(ErrorCode::Busy)),
        306,
    );
    check(
        gate::rpc_wait_reply(REPLY, first, &mut state.incoming, Wait::Poll)
            == Err(Error::new(ErrorCode::NotReady)),
        307,
    );
    receive(first, &mut state.incoming);
    check(&state.incoming[8..] == &source, 308);
    check(
        gate::queue_receive(REPLY, &mut state.incoming, Wait::Poll).map_err(|e| e.code)
            == Err(ErrorCode::Denied),
        309,
    );
    let unknown = gate::rpc_submit(REQUEST, 2, b"late", Wait::Poll).unwrap();
    check(
        gate::rpc_wait_reply(REPLY, unknown, &mut state.incoming, Wait::For(1))
            == Err(Error::detail(ErrorCode::OutcomeUnknown, unknown.raw())),
        310,
    );
    let next = gate::rpc_submit(REQUEST, 1, b"next", Wait::Poll).unwrap();
    check(next.raw() > unknown.raw(), 311);
    receive(next, &mut state.incoming);
    check(&state.incoming[8..12] == b"next", 312);
    let short = gate::rpc_submit(REQUEST, 3, b"", Wait::Poll).unwrap();
    let mut small = [0xCC; 8];
    check(
        gate::rpc_wait_reply(REPLY, short, &mut small, Wait::Forever)
            == Err(Error::detail(ErrorCode::BufferTooSmall, 13))
            && small == [0xCC; 8],
        313,
    );
    receive(short, &mut state.incoming);
    check(&state.incoming[8..13] == b"short", 314);
    let cached = gate::rpc_submit(REQUEST, 1, b"cached", Wait::Poll).unwrap();
    gate::give_signal(GO).unwrap();
    gate::clock_sleep(CLOCK, 1).unwrap();
    gate::wait_signal(DONE, Wait::For(20)).unwrap();
    receive(cached, &mut state.incoming);
    check(&state.incoming[8..14] == b"cached", 315);
    pressure(state);
    let counted = gate::rpc_submit(REQUEST, 8, &[], Wait::Poll).unwrap();
    receive(counted, &mut state.incoming);
    check(
        u32::from_le_bytes(state.incoming[8..12].try_into().unwrap()) == 17,
        326,
    );
    check(gate::call(gate::PROBE_WAIT_STATS, 7, 0, 0) > 0, 316);
    crate::task::protection::rpc_wait_reply(REPLY, next, &mut state.incoming, Wait::Poll)
        .err()
        .filter(|e| e.code == ErrorCode::StaleRequest)
        .unwrap();
    report(0)
}

#[inline(never)]
fn pressure(state: &mut CommandPrivate) {
    let holding = gate::rpc_submit(REQUEST, 7, b"holding", Wait::Poll).unwrap();
    check(
        gate::rpc_wait_reply(REPLY, holding, &mut state.incoming, Wait::For(1)).map_err(|e| e.code)
            == Err(ErrorCode::OutcomeUnknown),
        320,
    );
    for _ in 0..8 {
        let id = gate::rpc_submit(REQUEST, 1, b"committed", Wait::Poll).unwrap();
        check(
            gate::rpc_wait_reply(REPLY, id, &mut state.incoming, Wait::For(1)).map_err(|e| e.code)
                == Err(ErrorCode::OutcomeUnknown),
            321,
        );
    }
    check(
        gate::rpc_submit(REQUEST, 1, b"full", Wait::Poll)
            == Err(Error::new(ErrorCode::TimeoutNotSubmitted)),
        322,
    );
    check(
        gate::rpc_submit(REQUEST, 1, b"expired", Wait::For(1))
            == Err(Error::new(ErrorCode::TimeoutNotSubmitted)),
        323,
    );
    let id = gate::rpc_submit(REQUEST, 1, b"after-space", Wait::Forever).unwrap();
    receive(id, &mut state.incoming);
    check(&state.incoming[8..19] == b"after-space", 324);
}

pub(super) fn peer(state: &'static mut HealthPrivate) -> ! {
    check(state_in_domain(state, 2), 330);
    gate::wait_signal(GO, Wait::Forever).unwrap();
    let other = RequestId::from_raw(5).unwrap();
    check(
        gate::rpc_wait_reply(REPLY, other, &mut state.output[..200], Wait::Poll)
            .map_err(|e| e.code)
            == Err(ErrorCode::StaleRequest),
        331,
    );
    let id = gate::rpc_submit(REQUEST, 1, b"peer", Wait::Poll).unwrap();
    receive(id, &mut state.output[..200]);
    check(&state.output[8..12] == b"peer", 332);
    check(
        gate::rpc_reply(REPLY, id, b"forged").map_err(|e| e.code) == Err(ErrorCode::Denied),
        333,
    );
    gate::give_signal(DONE).unwrap();
    loop {
        gate::sleep(100);
    }
}
