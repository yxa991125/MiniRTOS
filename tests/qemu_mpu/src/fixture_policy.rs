//! Five-principal policy for normal ABI and transactional boot fixtures.
#![forbid(unsafe_code)]

use crate::kernel::{
    ChannelSpec, Handle, HealthSpec, MAX_SERVICE_OBJECTS, MAX_TASKS, RpcSpec,
    ServiceObjectKind as Kind, ServiceOperation as Op, ServicePolicy, ServicePolicyBuilder,
    ServicePolicyError, UartPort, UartSpec,
};

pub(crate) const CLOCK: Handle = Handle::from_raw(0xC001_0700);
pub(crate) const APP: Handle = Handle::from_raw(0xC001_0301);
pub(crate) const AUX: Handle = Handle::from_raw(0xC001_0302);
pub(crate) const CONTROLS: Handle = Handle::from_raw(0xC001_0403);
pub(crate) const HEALTH: Handle = Handle::from_raw(0xC001_0504);
pub(crate) const COMMANDS: Handle = Handle::from_raw(0xC001_0205);
pub(crate) const SREQ: Handle = Handle::from_raw(0xC001_0206);
pub(crate) const SREP: Handle = Handle::from_raw(0xC001_0207);
pub(crate) const OUT: Handle = Handle::from_raw(0xC001_0208);
pub(crate) const LOG: Handle = Handle::from_raw(0xC001_0609);
pub(crate) const RREQ: Handle = Handle::from_raw(0xC001_020A);
pub(crate) const RREP: Handle = Handle::from_raw(0xC001_020B);

// Role order is also the image order; task slot numbers are never assumed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TaskIds {
    command: usize,
    rx: usize,
    tx: usize,
    health: usize,
    peer: usize,
}
impl TaskIds {
    pub(crate) fn new(ids: [usize; 5]) -> Result<Self, ServicePolicyError> {
        for (i, &pid) in ids.iter().enumerate() {
            if pid == 0 || pid >= MAX_TASKS || pid >= 32 || ids[..i].contains(&pid) {
                return Err(ServicePolicyError::InvalidPrincipal);
            }
        }
        let [command, rx, tx, health, peer] = ids;
        Ok(Self {
            command,
            rx,
            tx,
            health,
            peer,
        })
    }
    pub(crate) const fn as_array(self) -> [usize; 5] {
        [self.command, self.rx, self.tx, self.health, self.peer]
    }
    pub(crate) const fn command(self) -> usize {
        self.command
    }
    pub(crate) const fn rx(self) -> usize {
        self.rx
    }
    pub(crate) const fn tx(self) -> usize {
        self.tx
    }
    pub(crate) const fn health(self) -> usize {
        self.health
    }
    pub(crate) const fn peer(self) -> usize {
        self.peer
    }
    pub(crate) fn members(self) -> u32 {
        self.as_array()
            .into_iter()
            .fold(0, |mask, pid| mask | (1 << pid))
    }
}

pub(crate) const CHANNELS: [ChannelSpec; 7] = [
    ChannelSpec {
        slot: 5,
        depth: 8,
        max_payload: 192,
    },
    ChannelSpec {
        slot: 6,
        depth: 8,
        max_payload: 192,
    },
    ChannelSpec {
        slot: 7,
        depth: 1,
        max_payload: 192,
    },
    ChannelSpec {
        slot: 8,
        depth: 8,
        max_payload: 512,
    },
    ChannelSpec {
        slot: 9,
        depth: 8,
        max_payload: 512,
    },
    ChannelSpec {
        slot: 10,
        depth: 2,
        max_payload: 16,
    },
    ChannelSpec {
        slot: 11,
        depth: 2,
        max_payload: 32,
    },
];
pub(crate) const UARTS: [UartSpec; 2] = [
    UartSpec {
        slot: 1,
        port: UartPort::App,
    },
    UartSpec {
        slot: 2,
        port: UartPort::Aux,
    },
];

pub(crate) struct Manifest {
    ids: TaskIds,
    pub(crate) rpcs: [RpcSpec; 2],
    pub(crate) health: HealthSpec,
}
impl Manifest {
    #[inline(never)]
    pub(crate) fn new(ids: TaskIds) -> Self {
        Self {
            ids,
            rpcs: [
                RpcSpec {
                    request: 6,
                    reply: 7,
                    server: ids.peer,
                    clients: 1 << ids.command,
                },
                RpcSpec {
                    request: 10,
                    reply: 11,
                    server: ids.rx,
                    clients: (1 << ids.command) | (1 << ids.health),
                },
            ],
            health: HealthSpec {
                slot: 4,
                members: ids.members(),
                manager: ids.health,
                heartbeat_ms: 1000,
                watchdog_ms: Some(1500),
            },
        }
    }
    pub(crate) fn policy(&self) -> Result<ServicePolicy, ServicePolicyError> {
        policy(self.ids)
    }
}

#[inline(never)]
fn policy(ids: TaskIds) -> Result<ServicePolicy, ServicePolicyError> {
    // Avoid a separate large runtime constructor frame during trusted boot.
    let mut b = const { ServicePolicyBuilder::<MAX_SERVICE_OBJECTS, MAX_TASKS>::new() };
    // Borrow fixed tables instead of materializing owned array iterators at boot.
    for &(slot, kind) in &[
        (0, Kind::Clock),
        (1, Kind::Uart),
        (2, Kind::Uart),
        (3, Kind::Controls),
        (4, Kind::Health),
        (5, Kind::MessageQueue),
        (6, Kind::MessageQueue),
        (7, Kind::MessageQueue),
        (8, Kind::MessageQueue),
        (9, Kind::Log),
        (10, Kind::MessageQueue),
        (11, Kind::MessageQueue),
    ] {
        b.define(slot, kind)?;
    }
    for &pid in &ids.as_array() {
        b.grant(pid, HEALTH, Op::HeartbeatOwn)?;
        b.grant(pid, CLOCK, Op::ClockNow)?;
        b.grant(pid, CLOCK, Op::ClockSleep)?;
    }
    for &pid in &[ids.command, ids.rx, ids.health, ids.peer] {
        b.grant(pid, APP, Op::UartStats)?;
    }
    b.grant(ids.rx, APP, Op::UartRead)?;
    for &op in &[Op::UartWrite, Op::UartWaitTx] {
        b.grant(ids.tx, APP, op)?;
    }
    for &op in &[Op::UartRead, Op::UartWrite, Op::UartStats] {
        b.grant(ids.peer, AUX, op)?;
    }
    for &op in &[Op::LedSet, Op::PwmSet] {
        b.grant(ids.command, CONTROLS, op)?;
    }
    for &pid in &[ids.command, ids.health] {
        for &op in &[Op::HealthRead, Op::TaskDiagnostics] {
            b.grant(pid, HEALTH, op)?;
        }
        b.grant(pid, COMMANDS, Op::QueueInspect)?;
        b.grant(pid, RREQ, Op::RpcSubmit)?;
        b.grant(pid, RREP, Op::RpcWait)?;
    }
    b.grant(ids.health, HEALTH, Op::WatchdogFeed)?;
    b.grant(ids.rx, COMMANDS, Op::QueueSend)?;
    b.grant(ids.command, COMMANDS, Op::QueueReceive)?;
    b.grant(ids.command, SREQ, Op::RpcSubmit)?;
    b.grant(ids.command, SREP, Op::RpcWait)?;
    b.grant(ids.peer, SREQ, Op::RpcAccept)?;
    b.grant(ids.peer, SREP, Op::RpcReply)?;
    for &pid in &[ids.command, ids.peer] {
        b.grant(pid, OUT, Op::QueueSend)?;
    }
    b.grant(ids.tx, OUT, Op::QueueReceive)?;
    b.grant(ids.rx, RREQ, Op::RpcAccept)?;
    b.grant(ids.rx, RREP, Op::RpcReply)?;
    for &pid in &[ids.command, ids.rx, ids.health, ids.peer] {
        b.grant(pid, LOG, Op::LogSubmit)?;
    }
    b.grant(ids.tx, LOG, Op::LogDrain)?;
    Ok(b.finish())
}
