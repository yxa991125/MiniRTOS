#![allow(dead_code)]
#[path = "../../apps/app-protected-ref/src/app_protocol.rs"]
mod app_protocol;
#[path = "../../apps/app-protected-ref/src/app_state.rs"]
mod app_state;
#[path = "../../tests/fixtures/f411_memory.rs"]
mod domain;
#[path = "../../crates/cortexos-bsp/src/f4_memory.rs"]
mod board_memory;
use cortexos_types::health;
use cortexos_core::task::image;
use cortexos_types::message;
use cortexos_types::rpc;
use cortexos_types::service_policy;
use cortexos_types::uart;
use cortexos_types::config::{MAX_SERVICE_OBJECTS, MESSAGE_POOL_BYTES, MESSAGE_POOL_SLOTS};

type ProductionBank = message::MessageBank<MAX_SERVICE_OBJECTS, MESSAGE_POOL_SLOTS, MESSAGE_POOL_BYTES>;

mod kernel {
    pub const MAX_TASKS: usize = 8;
    pub use crate::board_memory::REFERENCE_DOMAINS;
    pub use crate::domain::Domain;
    pub use crate::health::HealthSpec;
    pub use crate::message::ChannelSpec;
    pub use crate::rpc::RpcSpec;
    pub use crate::service_policy::{
        Handle, MAX_SERVICE_OBJECTS, ObjectKind as ServiceObjectKind,
        Operation as ServiceOperation, PolicyBuilder as ServicePolicyBuilder,
        PolicyError as ServicePolicyError,
    };
    pub use crate::uart::{Port as UartPort, UartSpec};
    pub type ServicePolicy = crate::service_policy::Policy<16, 8>;
}
#[path = "../../apps/app-protected-ref/src/reference_app_config.rs"]
mod reference_app_config;
#[path = "../../tests/fixtures/app_isolation_probe/src/contract.rs"]
mod fault_contract;

use reference_app_config::*;
use service_policy::{Handle, ObjectKind as Kind, Operation as Op, PolicyError};
#[path = "../../tests/qemu_mpu/src/reference_authorization_case.rs"]
mod authorization_case;

#[test]
fn reference_cpu_denial_plan_has_exact_status_for_every_identity_assignment() {
    assert_eq!(authorization_case::ROLES, 4);
    assert_eq!(authorization_case::CASES, 5);
    assert_eq!(assignments(|ids| {
        let policy = Manifest::new(TaskIds::new(ids).unwrap()).policy().unwrap();
        for role in 0..4 {
            for index in 0..5 {
                let case = authorization_case::case(role, index).unwrap();
                if index == 4 {
                    assert_eq!((case.operation, case.handle, case.status), (240, 0, 2));
                    assert!(DOMAINS[role].permissions == 0);
                    continue;
                }
                let operation = match case.operation {
                    2 => Op::ClockSleep, 13 => Op::UartRead, 14 => Op::UartWrite,
                    _ => panic!("unexpected denial operation"),
                };
                let expected = match case.status {
                    3 => PolicyError::Denied, 4 => PolicyError::InvalidHandle, 5 => PolicyError::WrongType,
                    _ => panic!("unexpected denial status"),
                };
                assert_eq!(policy.authorize(ids[role], Handle::from_raw(case.handle), operation), Err(expected));
            }
            assert_eq!(authorization_case::case(role, 5), None);
        }
    }), 840);
    assert_eq!(authorization_case::case(4, 0), None);
    assert_eq!(authorization_case::case(usize::MAX, usize::MAX), None);
}

const OPS: [Op; 27] = [
    Op::SignalWait,
    Op::SignalGive,
    Op::QueueSend,
    Op::QueueReceive,
    Op::QueueInspect,
    Op::UartRead,
    Op::UartWrite,
    Op::UartWaitRx,
    Op::UartWaitTx,
    Op::UartStats,
    Op::UartDrain,
    Op::LedSet,
    Op::PwmSet,
    Op::HealthRead,
    Op::TaskDiagnostics,
    Op::WatchdogFeed,
    Op::HeartbeatOwn,
    Op::LogSubmit,
    Op::LogDrain,
    Op::ClockNow,
    Op::ClockSleep,
    Op::ClockYield,
    Op::RpcSubmit,
    Op::RpcAccept,
    Op::RpcReply,
    Op::RpcWait,
    Op::LogInspect,
];
const OBJECTS: [(usize, Kind); 9] = [
    (0, Kind::Clock),
    (1, Kind::Uart),
    (3, Kind::Controls),
    (4, Kind::Health),
    (5, Kind::MessageQueue),
    (8, Kind::MessageQueue),
    (9, Kind::Log),
    (10, Kind::MessageQueue),
    (11, Kind::MessageQueue),
];

// The expected allowlist is independent of the manifest's grant loops.
fn expected(role: usize, slot: usize, op: Op) -> bool {
    if matches!((slot, op), (0, Op::ClockSleep) | (4, Op::HeartbeatOwn)) {
        return true;
    }
    let grants: &[(usize, Op)] = match role {
        0 => &[
            (1, Op::UartStats),
            (3, Op::LedSet),
            (3, Op::PwmSet),
            (4, Op::HealthRead),
            (4, Op::TaskDiagnostics),
            (5, Op::QueueReceive),
            (5, Op::QueueInspect),
            (8, Op::QueueSend),
            (10, Op::RpcSubmit),
            (11, Op::RpcWait),
        ],
        1 => &[
            (1, Op::UartRead),
            (1, Op::UartStats),
            (5, Op::QueueSend),
            (9, Op::LogSubmit),
            (10, Op::RpcAccept),
            (11, Op::RpcReply),
        ],
        2 => &[
            (1, Op::UartWrite),
            (1, Op::UartWaitTx),
            (8, Op::QueueReceive),
            (9, Op::LogDrain),
        ],
        3 => &[
            (0, Op::ClockNow),
            (1, Op::UartStats),
            (4, Op::HealthRead),
            (4, Op::TaskDiagnostics),
            (4, Op::WatchdogFeed),
            (5, Op::QueueInspect),
            (9, Op::LogSubmit),
            (10, Op::RpcSubmit),
            (11, Op::RpcWait),
        ],
        _ => &[],
    };
    grants.contains(&(slot, op))
}

fn assignments(mut check: impl FnMut([usize; 4])) -> usize {
    let mut count = 0;
    for a in 1..8 {
        for b in 1..8 {
            for c in 1..8 {
                for d in 1..8 {
                    let ids = [a, b, c, d];
                    if TaskIds::new(ids).is_ok() {
                        check(ids);
                        count += 1;
                    }
                }
            }
        }
    }
    count
}

#[test]
fn every_assignment_has_exact_grants_and_reserved_slots_are_not_defined() {
    assert_eq!(
        assignments(|pids| {
            let manifest = Manifest::new(TaskIds::new(pids).unwrap());
            let policy = manifest.policy().unwrap();
            for slot in 0..16 {
                assert_eq!(
                    policy.kind_at(slot),
                    OBJECTS.iter().find(|x| x.0 == slot).map(|x| x.1)
                );
            }
            for pid in 0..8 {
                let role = pids.iter().position(|&p| p == pid);
                assert_eq!(policy.has_grants(pid), role.is_some());
                for &(slot, kind) in &OBJECTS {
                    let handle = Handle::from_raw(0xC001_0000 | ((kind as u32) << 8) | slot as u32);
                    for op in OPS {
                        assert_eq!(
                            policy.authorize(pid, handle, op).is_ok(),
                            role.is_some_and(|r| expected(r, slot, op)),
                            "ids={pids:?} pid={pid} slot={slot} op={op:?}"
                        );
                    }
                }
                for raw in [0xC001_0302, 0xC001_0206, 0xC001_0207] {
                    for op in OPS {
                        assert_eq!(
                            policy.authorize(pid, Handle::from_raw(raw), op),
                            Err(PolicyError::InvalidHandle)
                        );
                    }
                }
            }
        }),
        840
    );
}

#[test]
fn populated_policy_has_the_same_exact_allowlist_for_every_assignment() {
    assert_eq!(assignments(|pids| {
        let manifest = Manifest::new(TaskIds::new(pids).unwrap());
        let returned = manifest.policy().unwrap();
        let mut builder = kernel::ServicePolicyBuilder::<16,8>::new();
        manifest.populate_policy(&mut builder).unwrap();
        let populated = builder.finish();
        for slot in 0..16 {
            assert_eq!(populated.kind_at(slot),returned.kind_at(slot));
        }
        for pid in 0..8 {
            let role = pids.iter().position(|&p| p == pid);
            assert_eq!(populated.has_grants(pid),returned.has_grants(pid));
            for &(slot,kind) in &OBJECTS {
                let handle = Handle::from_raw(0xC001_0000 | ((kind as u32)<<8) | slot as u32);
                for op in OPS {
                    assert_eq!(populated.authorize(pid,handle,op),returned.authorize(pid,handle,op));
                    assert_eq!(populated.authorize(pid,handle,op).is_ok(),role.is_some_and(|r|expected(r,slot,op)));
                }
            }
        }
    }),840);
}

#[test]
fn every_assignment_binds_two_rx_clients_one_uart_and_only_the_health_manager() {
    assert_eq!(
        assignments(|pids| {
            let ids = TaskIds::new(pids).unwrap();
            let manifest = Manifest::new(ids);
            let policy = manifest.policy().unwrap();
            let members = pids.into_iter().fold(0, |mask, pid| mask | (1 << pid));
            assert_eq!(ids.as_array(), pids);
            assert_eq!(ids.members(), members);
            assert_eq!(
                manifest.health,
                health::HealthSpec {
                    slot: 4,
                    members,
                    manager: pids[3],
                    heartbeat_ms: 1000,
                    watchdog_ms: Some(1500),
                }
            );
            assert!(manifest.health.validate(&policy, members));
            assert!(!manifest.health.validate(&policy, members | 1));
            assert_eq!(
                manifest.rpcs,
                [rpc::RpcSpec {
                    request: 10,
                    reply: 11,
                    server: pids[1],
                    clients: (1 << pids[0]) | (1 << pids[3]),
                }]
            );
            assert_eq!(
                rpc::RpcTable::<2, 8>::new().validate(&manifest.rpcs, &CHANNELS, &policy),
                Ok(())
            );
            assert_eq!(
                UARTS,
                [uart::UartSpec {
                    slot: 1,
                    port: uart::Port::App
                }]
            );
            let mut bindings = uart::Bindings::new();
            assert!(bindings.validate(&UARTS, &policy));
            assert!(!bindings.validate(&[], &policy));
            assert!(!bindings.validate(
                &[uart::UartSpec {
                    slot: 2,
                    port: uart::Port::Aux
                }],
                &policy
            ));
            bindings.install(&UARTS);
            assert_eq!(bindings.get(1), Some(uart::Port::App));
            assert_eq!(bindings.slot(uart::Port::Aux), None);
        }),
        840
    );
}

#[test]
fn idle_duplicates_and_out_of_range_ids_are_rejected() {
    for index in 0..4 {
        for bad in [0, 8, 31, 32, usize::MAX] {
            let mut ids = [1, 2, 3, 4];
            ids[index] = bad;
            assert_eq!(TaskIds::new(ids), Err(PolicyError::InvalidPrincipal));
        }
        for other in 0..4 {
            if index != other {
                let mut ids = [1, 2, 3, 4];
                ids[index] = ids[other];
                assert_eq!(TaskIds::new(ids), Err(PolicyError::InvalidPrincipal));
            }
        }
    }
}

#[test]
fn retained_capacity_fits_existing_pool_and_full_channels_do_not_share_storage() {
    assert_eq!(CHANNELS.iter().map(|s| s.depth).sum::<usize>(), 28);
    assert_eq!(
        CHANNELS
            .iter()
            .map(|s| s.depth * s.max_payload)
            .sum::<usize>(),
        9824
    );
    assert_eq!(
        CHANNELS
            .iter()
            .map(|s| (s.slot, s.depth, s.max_payload))
            .collect::<Vec<_>>(),
        [
            (5, 8, 192),
            (8, 8, 512),
            (9, 8, 512),
            (10, 2, 16),
            (11, 2, 32)
        ]
    );
    assert_eq!((MESSAGE_POOL_SLOTS, MESSAGE_POOL_BYTES), (28, 9824));
    let mut bank = ProductionBank::new();
    bank.configure(&CHANNELS).unwrap();
    let payload = [0xA5; 512];
    for spec in CHANNELS {
        for tag in 0..spec.depth {
            bank.send(spec.slot, tag as u32, &payload[..spec.max_payload])
                .unwrap();
        }
        assert_eq!(
            bank.send(spec.slot, 0, &payload[..spec.max_payload]),
            Err(message::MessageError::Full)
        );
    }
    for spec in CHANNELS {
        assert_eq!(bank.stats(spec.slot).unwrap().queued, spec.depth);
    }
}

#[test]
fn four_domains_keep_original_addresses_stacks_guards_and_zero_prototype_permissions() {
    use app_state::{CommandPrivate, HealthPrivate, RxPrivate, TxPrivate};
    assert_eq!(PRIORITIES, [1, 2, 3, 4]);
    let expected = [
        (0x2001_8000, 8192, 0x2001_9000, 4096),
        (0x2001_C000, 4096, 0x2001_C800, 2048),
        (0x2001_D000, 4096, 0x2001_D800, 2048),
        (0x2001_A000, 8192, 0x2001_B000, 4096),
    ];
    let layouts = [
        image::ImageLayout::for_state::<CommandPrivate>(DOMAINS[0]).unwrap(),
        image::ImageLayout::for_state::<RxPrivate>(DOMAINS[1]).unwrap(),
        image::ImageLayout::for_state::<TxPrivate>(DOMAINS[2]).unwrap(),
        image::ImageLayout::for_state::<HealthPrivate>(DOMAINS[3]).unwrap(),
    ];
    for (index, d) in DOMAINS.iter().enumerate() {
        assert!(d.valid());
        assert_eq!(
            (d.arena.start, d.arena.size, d.stack.start, d.stack.size),
            expected[index]
        );
        assert_eq!(d.permissions, 0);
        assert_eq!(d.guard().size, 32);
        assert!(!d.writable(d.guard().start, 1));
        assert!(layouts[index].state.end().unwrap() <= d.stack.start);
        assert_eq!(layouts[index].stack.size, d.stack.size - 32);
        assert!(!d.arena.overlaps(domain::F411_DOMAINS[0].arena));
        for other in &DOMAINS[..index] {
            assert!(!d.arena.overlaps(other.arena));
        }
    }
    assert_eq!(
        DOMAINS.iter().map(|d| d.arena.size).sum::<usize>(),
        24 * 1024
    );
}

#[test]
fn reference_full_fifo_and_routed_mailboxes_recover_without_sharing_storage() {
    assert_eq!(assignments(|pids| {
        let manifest = Manifest::new(TaskIds::new(pids).unwrap());
        let policy = manifest.policy().unwrap();
        let mut calls = rpc::RpcTable::<2, 8>::new();
        calls.validate(&manifest.rpcs, &CHANNELS, &policy).unwrap();
        calls.configure(&manifest.rpcs);
        let mut bank = ProductionBank::new();
        bank.configure(&CHANNELS).unwrap();
        rpc::install_mailboxes(&mut bank, &manifest.rpcs);
        let spec = manifest.rpcs[0];
        let clients = [pids[0], pids[3]];
        for channel in CHANNELS.into_iter().filter(|c| c.slot != spec.reply && c.slot != spec.request) {
            for tag in 0..channel.depth {
                let byte = channel.slot as u8 ^ tag as u8;
                bank.send(channel.slot, tag as u32, &[byte; 512][..channel.max_payload]).unwrap();
            }
        }
        let submitted = clients.map(|client| {
            let id = calls.reserve(client, spec.request, 1).unwrap();
            bank.send_meta(spec.request, id.raw(), 1, &[client as u8; 16]).unwrap();
            calls.submitted(client, id);
            (client, id)
        });
        // Request and reply cells remain separately reserved, not simultaneous
        // copies of the same live RPC envelope.
        assert_eq!(CHANNELS.iter().map(|s| bank.stats(s.slot).unwrap().queued).sum::<usize>(), 26);
        let before = CHANNELS.map(|s| bank.stats(s.slot).unwrap());
        for channel in CHANNELS.into_iter().filter(|c| c.slot != spec.reply) {
            assert_eq!(bank.send(channel.slot, 99, b"extra"), Err(message::MessageError::Full));
            assert!(matches!(bank.front(channel.slot, channel.max_payload + message::HEADER_BYTES - 1),
                Err(message::MessageError::Short(required)) if required == channel.max_payload + message::HEADER_BYTES));
        }
        assert_eq!(bank.send(spec.reply, 99, b"extra"), Err(message::MessageError::WrongMode));
        assert_eq!(CHANNELS.map(|s| bank.stats(s.slot).unwrap()), before);
        let routes = submitted.map(|(client, id)| {
            let request = bank.front(spec.request, 24).unwrap();
            assert_eq!((request.tag, request.extra), (id.raw(), 1));
            assert_eq!(request.bytes, &[client as u8; 16]);
            calls.accepted(spec.server, spec.request, id).unwrap();
            bank.pop(spec.request).unwrap();
            let route = calls.route(spec.server, spec.reply, id).unwrap();
            assert_eq!(route.client, client);
            bank.mailbox_write(spec.reply, route.index, id.raw(), &[client as u8; 32]).unwrap();
            calls.replied(client);
            (client, id, route.index)
        });
        assert_ne!(routes[0].2, routes[1].2);
        assert_eq!(CHANNELS.iter().map(|s| bank.stats(s.slot).unwrap().queued).sum::<usize>(), 26);
        let replies_full = CHANNELS.map(|s| bank.stats(s.slot).unwrap());
        for (client, id, index) in routes {
            assert_eq!(calls.reserve(client, spec.request, 2), Err(rpc::RpcError::Busy));
            assert_eq!(bank.mailbox_write(spec.reply, index, id.raw(), b"extra"), Err(message::MessageError::Full));
            assert!(matches!(bank.mailbox_front(spec.reply, index, id.raw(), 39), Err(message::MessageError::Short(40))));
        }
        assert_eq!(CHANNELS.map(|s| bank.stats(s.slot).unwrap()), replies_full);
        for (client, old, index) in routes.into_iter().rev() {
            assert_eq!(bank.mailbox_front(spec.reply, index, old.raw(), 40).unwrap().bytes, &[client as u8; 32]);
            bank.mailbox_take(spec.reply, index, old.raw()).unwrap();
            calls.clear(client, old).unwrap();
            let fresh = calls.reserve(client, spec.request, 3).unwrap();
            assert_ne!(fresh, old);
            bank.send_meta(spec.request, fresh.raw(), 3, &[client as u8; 16]).unwrap();
            calls.submitted(client, fresh);
            let request = bank.front(spec.request, 24).unwrap();
            assert_eq!((request.tag, request.extra), (fresh.raw(), 3));
            assert_eq!(request.bytes, &[client as u8; 16]);
            calls.accepted(spec.server, spec.request, fresh).unwrap();
            bank.pop(spec.request).unwrap();
            let route = calls.route(spec.server, spec.reply, fresh).unwrap();
            assert_eq!((route.client, route.index), (client, index));
            bank.mailbox_write(spec.reply, index, fresh.raw(), b"new").unwrap();
            calls.replied(client);
            let unchanged = bank.stats(spec.reply).unwrap();
            assert_eq!(bank.mailbox_take(spec.reply, index, old.raw()), Err(message::MessageError::Empty));
            assert_eq!(calls.clear(client, old), Err(rpc::RpcError::Stale));
            assert_eq!(bank.stats(spec.reply).unwrap(), unchanged);
            assert_eq!(bank.mailbox_front(spec.reply, index, fresh.raw(), 11).unwrap().bytes, b"new");
            bank.mailbox_take(spec.reply, index, fresh.raw()).unwrap();
            calls.clear(client, fresh).unwrap();
        }
        for channel in CHANNELS.into_iter().filter(|c| c.slot != spec.reply && c.slot != spec.request) {
            for tag in 0..channel.depth {
                let view = bank.front(channel.slot, 520).unwrap();
                assert_eq!(view.tag, tag as u32);
                assert_eq!(view.bytes, &[channel.slot as u8 ^ tag as u8; 512][..channel.max_payload]);
                bank.pop(channel.slot).unwrap();
            }
        }
        for channel in CHANNELS {
            let stats = bank.stats(channel.slot).unwrap();
            assert_eq!(stats.queued, 0);
            assert_eq!(stats.sent, stats.received);
            assert_eq!(stats.high_water, channel.depth);
            assert_eq!(stats.dropped, 0);
        }
        assert!(clients.into_iter().all(|client| calls.call(client).is_none()));
    }), 840);
}

#[test]
fn handles_keep_wire_encoding_without_renumbering_removed_objects() {
    for ((slot, kind), handle) in OBJECTS
        .into_iter()
        .zip([CLOCK, APP, CONTROLS, HEALTH, COMMANDS, OUT, LOG, RREQ, RREP])
    {
        assert_eq!(
            handle.raw(),
            0xC001_0000 | ((kind as u32) << 8) | slot as u32
        );
    }
}

#[test]
fn fault_fixture_prechecks_match_reference_clock_grants_without_widening_policy() {
    let pids = [1, 2, 3, 4];
    let policy = Manifest::new(TaskIds::new(pids).unwrap()).policy().unwrap();
    for variant in 1..=48 {
        let spec = fault_contract::ReferenceSpec::decode(variant).unwrap();
        let pid = pids[spec.actor];
        assert_eq!(policy.authorize(pid, CLOCK, Op::ClockNow).is_ok(), spec.clock_now_allowed());
        assert!(policy.authorize(pid, CLOCK, Op::ClockSleep).is_ok());
        assert!(policy.authorize(pid, CLOCK, Op::ClockYield).is_err());
    }
}
