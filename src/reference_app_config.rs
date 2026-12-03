//! CNC-independent reference manifest; publication remains a trusted boot step.
#![forbid(unsafe_code)]

use crate::kernel::{
    ChannelSpec, Domain, F411_DOMAINS, Handle, HealthSpec, MAX_SERVICE_OBJECTS, MAX_TASKS, RpcSpec,
    ServiceObjectKind as Kind, ServiceOperation as Op, ServicePolicy, ServicePolicyBuilder,
    ServicePolicyError, UartPort, UartSpec,
};

pub(crate) const CLOCK: Handle = Handle::from_raw(0xC001_0700);
pub(crate) const APP: Handle = Handle::from_raw(0xC001_0301);
pub(crate) const CONTROLS: Handle = Handle::from_raw(0xC001_0403);
pub(crate) const HEALTH: Handle = Handle::from_raw(0xC001_0504);
pub(crate) const COMMANDS: Handle = Handle::from_raw(0xC001_0205);
pub(crate) const OUT: Handle = Handle::from_raw(0xC001_0208);
pub(crate) const LOG: Handle = Handle::from_raw(0xC001_0609);
pub(crate) const RREQ: Handle = Handle::from_raw(0xC001_020A);
pub(crate) const RREP: Handle = Handle::from_raw(0xC001_020B);

// Command, RX, TX, health. Keep the existing physical partitions and guards.
pub(crate) const DOMAINS: [Domain; 4] = [
    F411_DOMAINS[1],
    F411_DOMAINS[3],
    F411_DOMAINS[4],
    F411_DOMAINS[2],
];
pub(crate) const PRIORITIES: [u8; 4] = [1, 2, 3, 4];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TaskIds {
    command: usize,
    rx: usize,
    tx: usize,
    health: usize,
}

impl TaskIds {
    pub(crate) fn new(ids: [usize; 4]) -> Result<Self, ServicePolicyError> {
        for (index, &pid) in ids.iter().enumerate() {
            if pid == 0 || pid >= MAX_TASKS || pid >= 32 || ids[..index].contains(&pid) {
                return Err(ServicePolicyError::InvalidPrincipal);
            }
        }
        let [command, rx, tx, health] = ids;
        Ok(Self {
            command,
            rx,
            tx,
            health,
        })
    }

    pub(crate) const fn as_array(self) -> [usize; 4] {
        [self.command, self.rx, self.tx, self.health]
    }

    pub(crate) fn members(self) -> u32 {
        self.as_array()
            .into_iter()
            .fold(0, |mask, pid| mask | (1 << pid))
    }
}

// Slots 2, 6 and 7 stay undefined, not aliases for the removed CNC resources.
pub(crate) const CHANNELS: [ChannelSpec; 5] = [
    ChannelSpec {
        slot: 5,
        depth: 8,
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
pub(crate) const UARTS: [UartSpec; 1] = [UartSpec {
    slot: 1,
    port: UartPort::App,
}];

pub(crate) struct Manifest {
    ids: TaskIds,
    pub(crate) rpcs: [RpcSpec; 1],
    pub(crate) health: HealthSpec,
}

impl Manifest {
    #[inline(never)]
    pub(crate) fn new(ids: TaskIds) -> Self {
        Self {
            ids,
            rpcs: [RpcSpec {
                request: 10,
                reply: 11,
                server: ids.rx,
                clients: (1 << ids.command) | (1 << ids.health),
            }],
            health: HealthSpec {
                slot: 4,
                members: ids.members(),
                manager: ids.health,
                heartbeat_ms: 1000,
                watchdog_ms: Some(1500),
            },
        }
    }

    #[inline(never)]
    pub(crate) fn policy(&self) -> Result<ServicePolicy, ServicePolicyError> {
        let mut b = const { ServicePolicyBuilder::<MAX_SERVICE_OBJECTS, MAX_TASKS>::new() };
        self.populate_policy(&mut b)?;
        Ok(b.finish())
    }

    // Trusted boot supplies a fresh builder. Keep grant construction separate
    // from the frame carrying a large policy return value into publication.
    #[inline(never)]
    pub(crate) fn populate_policy(
        &self,
        b: &mut ServicePolicyBuilder<MAX_SERVICE_OBJECTS, MAX_TASKS>,
    ) -> Result<(), ServicePolicyError> {
        let ids = self.ids;
        for &(slot, kind) in &[
            (0, Kind::Clock),
            (1, Kind::Uart),
            (3, Kind::Controls),
            (4, Kind::Health),
            (5, Kind::MessageQueue),
            (8, Kind::MessageQueue),
            (9, Kind::Log),
            (10, Kind::MessageQueue),
            (11, Kind::MessageQueue),
        ] {
            b.define(slot, kind)?;
        }
        for &pid in &ids.as_array() {
            b.grant(pid, HEALTH, Op::HeartbeatOwn)?;
            b.grant(pid, CLOCK, Op::ClockSleep)?;
        }
        b.grant(ids.health, CLOCK, Op::ClockNow)?;
        for &pid in &[ids.command, ids.rx, ids.health] {
            b.grant(pid, APP, Op::UartStats)?;
        }
        b.grant(ids.rx, APP, Op::UartRead)?;
        for &op in &[Op::UartWrite, Op::UartWaitTx] {
            b.grant(ids.tx, APP, op)?;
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
        b.grant(ids.command, OUT, Op::QueueSend)?;
        b.grant(ids.tx, OUT, Op::QueueReceive)?;
        b.grant(ids.rx, RREQ, Op::RpcAccept)?;
        b.grant(ids.rx, RREP, Op::RpcReply)?;
        for &pid in &[ids.rx, ids.health] {
            b.grant(pid, LOG, Op::LogSubmit)?;
        }
        b.grant(ids.tx, LOG, Op::LogDrain)?;
        Ok(())
    }
}
