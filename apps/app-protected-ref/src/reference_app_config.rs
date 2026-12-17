//! Protected reference manifest; publication remains a trusted boot step.
#![forbid(unsafe_code)]

use crate::kernel::{
    ChannelSpec, Domain, Handle, HealthSpec, MAX_SERVICE_OBJECTS, MAX_TASKS, RpcSpec,
    ServiceObjectKind as Kind, ServiceOperation as Op, ServicePolicy, ServicePolicyBuilder,
    ServicePolicyError, UartPort, UartSpec,
};

pub const CLOCK: Handle = Handle::from_raw(0xC001_0700);
pub const APP: Handle = Handle::from_raw(0xC001_0301);
pub const CONTROLS: Handle = Handle::from_raw(0xC001_0403);
pub const HEALTH: Handle = Handle::from_raw(0xC001_0504);
pub const COMMANDS: Handle = Handle::from_raw(0xC001_0205);
pub const OUT: Handle = Handle::from_raw(0xC001_0208);
pub const LOG: Handle = Handle::from_raw(0xC001_0609);
pub const RREQ: Handle = Handle::from_raw(0xC001_020A);
pub const RREP: Handle = Handle::from_raw(0xC001_020B);

#[cfg(feature = "p4-parse-remote")]
pub const PARSE_REQ: Handle = Handle::from_raw(0xC001_020C);
#[cfg(feature = "p4-parse-remote")]
pub const PARSE_REP: Handle = Handle::from_raw(0xC001_020D);

// Command, RX, TX, health, optional Parser.
const REMOTE: usize = cfg!(feature = "p4-parse-remote") as usize;
pub const TASK_COUNT: usize = 4 + REMOTE;
#[cfg(not(feature = "p4-parse-remote"))]
pub const DOMAINS: [Domain; TASK_COUNT] = crate::kernel::REFERENCE_DOMAINS;
#[cfg(feature = "p4-parse-remote")]
pub const DOMAINS: [Domain; TASK_COUNT] = crate::bsp::REFERENCE_DOMAINS_P4;
pub const PRIORITIES: [u8; TASK_COUNT] = [
    1,
    2,
    3,
    4,
    #[cfg(feature = "p4-parse-remote")]
    if cfg!(feature = "p4-parser-low-prio") {
        3
    } else {
        0
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaskIds {
    command: usize,
    rx: usize,
    tx: usize,
    health: usize,
    #[cfg(feature = "p4-parse-remote")]
    parser: usize,
}

impl TaskIds {
    pub fn new(ids: [usize; TASK_COUNT]) -> Result<Self, ServicePolicyError> {
        for (index, &pid) in ids.iter().enumerate() {
            if pid == 0 || pid >= MAX_TASKS || pid >= 32 || ids[..index].contains(&pid) {
                return Err(ServicePolicyError::InvalidPrincipal);
            }
        }
        let [command, rx, tx, health, ..] = ids;
        Ok(Self {
            command,
            rx,
            tx,
            health,
            #[cfg(feature = "p4-parse-remote")]
            parser: ids[4],
        })
    }

    pub const fn as_array(self) -> [usize; TASK_COUNT] {
        [
            self.command,
            self.rx,
            self.tx,
            self.health,
            #[cfg(feature = "p4-parse-remote")]
            self.parser,
        ]
    }

    pub fn members(self) -> u32 {
        self.as_array()
            .into_iter()
            .fold(0, |mask, pid| mask | (1 << pid))
    }
}

// Slots 2, 6 and 7 stay undefined, not aliases for other resources.
pub const CHANNELS: [ChannelSpec; 5 + 2 * REMOTE] = [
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
    #[cfg(feature = "p4-parse-remote")]
    ChannelSpec {
        slot: 12,
        depth: if cfg!(feature = "p4-req-depth-1") {
            1
        } else {
            2
        },
        max_payload: 192,
    },
    #[cfg(feature = "p4-parse-remote")]
    ChannelSpec {
        slot: 13,
        depth: 1,
        max_payload: 16,
    },
];
pub const UARTS: [UartSpec; 1] = [UartSpec {
    slot: 1,
    port: UartPort::App,
}];

pub struct Manifest {
    ids: TaskIds,
    pub rpcs: [RpcSpec; 1 + REMOTE],
    pub health: HealthSpec,
}

impl Manifest {
    #[inline(never)]
    pub fn new(ids: TaskIds) -> Self {
        Self {
            ids,
            rpcs: [
                RpcSpec {
                    request: 10,
                    reply: 11,
                    server: ids.rx,
                    clients: (1 << ids.command) | (1 << ids.health),
                },
                #[cfg(feature = "p4-parse-remote")]
                RpcSpec {
                    request: 12,
                    reply: 13,
                    server: ids.parser,
                    clients: 1 << ids.command,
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

    #[inline(never)]
    pub fn policy(&self) -> Result<ServicePolicy, ServicePolicyError> {
        let mut b = const { ServicePolicyBuilder::<MAX_SERVICE_OBJECTS, MAX_TASKS>::new() };
        self.populate_policy(&mut b)?;
        Ok(b.finish())
    }

    // Trusted boot supplies a fresh builder. Keep grant construction separate
    // from the frame carrying a large policy return value into publication.
    #[inline(never)]
    pub fn populate_policy(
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
        #[cfg(feature = "p4-parse-remote")]
        {
            b.define(12, Kind::MessageQueue)?;
            b.define(13, Kind::MessageQueue)?;
            b.grant(ids.command, PARSE_REQ, Op::RpcSubmit)?;
            b.grant(ids.command, PARSE_REP, Op::RpcWait)?;
            b.grant(ids.parser, PARSE_REQ, Op::RpcAccept)?;
            b.grant(ids.parser, PARSE_REP, Op::RpcReply)?;
        }
        for &pid in &[ids.rx, ids.health] {
            b.grant(pid, LOG, Op::LogSubmit)?;
        }
        b.grant(ids.tx, LOG, Op::LogDrain)?;
        Ok(())
    }
}
