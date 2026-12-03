// Real task-side protocol/adapter and production RPC, with controlled RX counts.
use crate::{
    app_state::{CommandPrivate, HealthPrivate, RxPrivate},
    rx_stats::{
        self, Snapshot,
        services::{self, ClientError, Completion},
    },
    task::{
        domain::{Domain, F411_DOMAINS},
        image::BootImage,
        protection as gate,
        rpc::RpcSpec,
        service_policy::{Handle, MAX_SERVICE_OBJECTS, ObjectKind, Operation, PolicyBuilder},
        syscall_abi::{Error, ErrorCode as E},
        wait::Wait,
    },
};

const REQUEST: Handle = Handle::from_raw(0xC001_0200);
const REPLY: Handle = Handle::from_raw(0xC001_0201);
const CLOCK: Handle = Handle::from_raw(0xC001_0702);
const READY: Handle = Handle::from_raw(0xC001_0103);
const GO: Handle = Handle::from_raw(0xC001_0104);
const DONE: Handle = Handle::from_raw(0xC001_0105);
const FINISHED: Handle = Handle::from_raw(0xC001_0106);
const CHANNELS: [gate::ChannelSpec; 2] = [
    gate::ChannelSpec {
        slot: 0,
        depth: 2,
        max_payload: 16,
    },
    gate::ChannelSpec {
        slot: 1,
        depth: 2,
        max_payload: 32,
    },
];
const RPCS: [RpcSpec; 1] = [RpcSpec {
    request: 0,
    reply: 1,
    server: 1,
    clients: (1 << 2) | (1 << 3),
}];

pub fn register() {
    let mut rx = F411_DOMAINS[3];
    rx.permissions = Domain::PROBE | Domain::CLOCK | Domain::SIGNAL;
    let mut command = F411_DOMAINS[1];
    command.permissions = rx.permissions;
    let mut health = F411_DOMAINS[2];
    health.permissions = rx.permissions;
    let images = [
        unsafe { BootImage::zeroed(rx, 2, server).unwrap() },
        unsafe { BootImage::zeroed(command, 1, client).unwrap() },
        unsafe { BootImage::zeroed(health, 4, health_client).unwrap() },
    ];
    let ids = crate::task::scheduler::preview_boot_images(&images).unwrap();
    assert_eq!(ids, [1, 2, 3]);
    let mut b = PolicyBuilder::<MAX_SERVICE_OBJECTS, 8>::new();
    for (slot, kind) in [
        (0, ObjectKind::MessageQueue),
        (1, ObjectKind::MessageQueue),
        (2, ObjectKind::Clock),
        (3, ObjectKind::Signal),
        (4, ObjectKind::Signal),
        (5, ObjectKind::Signal),
        (6, ObjectKind::Signal),
    ] {
        b.define(slot, kind).unwrap();
    }
    b.grant(1, REQUEST, Operation::RpcAccept).unwrap();
    b.grant(1, REPLY, Operation::RpcReply).unwrap();
    for pid in [2, 3] {
        b.grant(pid, REQUEST, Operation::RpcSubmit).unwrap();
        b.grant(pid, REPLY, Operation::RpcWait).unwrap();
    }
    for pid in [1, 2, 3] {
        for op in [Operation::ClockNow, Operation::ClockSleep] {
            b.grant(pid, CLOCK, op).unwrap();
        }
    }
    for (giver, waiter, signal) in [(1, 2, READY), (2, 3, GO), (3, 2, DONE), (1, 2, FINISHED)] {
        b.grant(giver, signal, Operation::SignalGive).unwrap();
        b.grant(waiter, signal, Operation::SignalWait).unwrap();
    }
    gate::create_boot_system_with_rpc(&images, &ids, b.finish(), &CHANNELS, &RPCS).unwrap();
}

fn protected() {
    assert!(
        cortex_m::register::control::read()
            .npriv()
            .is_unprivileged()
    );
}

fn park() -> ! {
    loop {
        gate::clock_sleep(CLOCK, 1000).unwrap();
    }
}

fn server(state: &'static mut RxPrivate) -> ! {
    protected();
    for _ in 0..3 {
        state.record_line_drop();
    }
    for _ in 0..2 {
        state.record_command_drop();
    }
    // The first client's finite reply wait expires before this read executes.
    gate::clock_sleep(CLOCK, 10).unwrap();
    assert_eq!(
        services::serve_one(state, REQUEST, REPLY, Wait::Forever),
        Ok(Completion::Abandoned)
    );
    gate::give_signal(READY).unwrap();
    for round in 2..=9 {
        assert_eq!(
            services::serve_one(state, REQUEST, REPLY, Wait::Forever),
            Ok(Completion::Replied)
        );
        if round == 2 {
            state.record_line_drop();
            state.record_command_drop();
        }
    }
    assert_eq!((state.line_drops, state.command_drops), (4, 3));
    assert_eq!(
        services::serve_one(state, REQUEST, REPLY, Wait::Poll)
            .unwrap_err()
            .code,
        E::TimedOut
    );
    gate::give_signal(FINISHED).unwrap();
    park()
}

fn client(state: &'static mut CommandPrivate) -> ! {
    protected();
    assert_eq!(gate::call(gate::PROBE_START, 0, 0, 0), 0);
    let expired = services::submit(REQUEST, Wait::Poll).unwrap();
    assert_eq!(
        services::submit(REQUEST, Wait::Poll).unwrap_err().code,
        E::Busy
    );
    assert_eq!(
        services::receive(REPLY, expired, Wait::Poll),
        Err(ClientError::Service(Error::new(E::NotReady)))
    );
    assert_eq!(
        services::receive(REPLY, expired, Wait::For(1)),
        Err(ClientError::Service(Error::detail(
            E::OutcomeUnknown,
            expired.raw()
        )))
    );
    gate::wait_signal(READY, Wait::For(100)).unwrap();
    let cached = services::submit(REQUEST, Wait::Poll).unwrap();
    assert!(cached.raw() > expired.raw());
    let mut short = [0xCC; 8];
    let error = gate::rpc_wait_reply(REPLY, cached, &mut short, Wait::For(100)).unwrap_err();
    assert_eq!((error.code, error.detail), (E::BufferTooSmall, 24));
    assert_eq!(short, [0xCC; 8]);
    gate::give_signal(GO).unwrap();
    gate::wait_signal(DONE, Wait::For(100)).unwrap();
    // The other client consumed its newer snapshot first; this one is unchanged.
    assert_eq!(
        services::receive(REPLY, cached, Wait::Poll),
        Ok(Snapshot {
            line_drops: 3,
            command_drops: 2
        })
    );
    assert_eq!(
        gate::queue_receive(REPLY, &mut state.incoming, Wait::Poll)
            .unwrap_err()
            .code,
        E::Denied
    );
    malformed_requests();
    let last = services::submit(REQUEST, Wait::Poll).unwrap();
    assert_eq!(
        services::receive(REPLY, last, Wait::For(100)),
        Ok(Snapshot {
            line_drops: 4,
            command_drops: 3
        })
    );
    gate::wait_signal(FINISHED, Wait::For(100)).unwrap();
    assert_eq!(gate::call(gate::PROBE_WAIT_STATS, 4, 0, 0), 0);
    assert_eq!(gate::call(gate::PROBE_WAIT_STATS, 2, 0, 0), 1);
    assert_eq!(gate::call(gate::PROBE_WAIT_STATS, 7, 0, 0), 1);
    let _ = gate::call(gate::PROBE_RESULT, 0, 0, 0);
    park()
}

#[inline(never)]
fn malformed_requests() {
    for (opcode, bytes) in [
        (99, &[1, 0, 0, 0][..]),
        (1, &[2, 0, 0, 0][..]),
        (1, &[][..]),
        (1, &[0; 16][..]),
    ] {
        let id = gate::rpc_submit(REQUEST, opcode, bytes, Wait::Poll).unwrap();
        assert_eq!(
            services::receive(REPLY, id, Wait::For(100)),
            Err(ClientError::Rejected)
        );
    }
    let mut bytes = [1, 0, 1, 0];
    let id = gate::rpc_submit(REQUEST, 1, &bytes, Wait::Poll).unwrap();
    bytes[2] = 0;
    assert_eq!(bytes, rx_stats::Request.encode());
    // The SVC reads the mutated memory, so release cannot elide the store.
    assert_eq!(
        gate::call_versioned(
            crate::task::syscall_abi::Operation::ProbeScalar.selector(),
            0,
            bytes.as_ptr() as usize,
            bytes.len(),
        )
        .decode(),
        Ok(1)
    );
    assert_eq!(
        services::receive(REPLY, id, Wait::For(100)),
        Err(ClientError::Rejected)
    );
}

fn health_client(_: &'static mut HealthPrivate) -> ! {
    protected();
    gate::wait_signal(GO, Wait::Forever).unwrap();
    let id = services::submit(REQUEST, Wait::Poll).unwrap();
    assert_eq!(
        services::receive(REPLY, id, Wait::For(100)),
        Ok(Snapshot {
            line_drops: 4,
            command_drops: 3
        })
    );
    gate::give_signal(DONE).unwrap();
    park()
}
