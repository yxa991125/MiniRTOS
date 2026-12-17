#![allow(dead_code)]

#[path = "../../crates/cortexos-bsp/src/f4_memory.rs"]
mod bsp;
#[path = "../../crates/cortexos-isolation/src/copy_staging.rs"]
mod copy_staging;
#[path = "../../crates/cortexos-bsp/src/f303_memory.rs"]
mod f303;
#[path = "../../apps/app-protected-ref/src/reference_app_config.rs"]
mod reference_app_config;

mod kernel {
    pub use cortexos_types::{
        config::NORMAL_MAX_TASKS as MAX_TASKS,
        domain::Domain,
        health::HealthSpec,
        message::ChannelSpec,
        rpc::RpcSpec,
        service_policy::{
            Handle, MAX_SERVICE_OBJECTS, ObjectKind as ServiceObjectKind,
            Operation as ServiceOperation, PolicyBuilder as ServicePolicyBuilder,
            PolicyError as ServicePolicyError,
        },
        uart::{Port as UartPort, UartSpec},
    };
    pub type ServicePolicy = cortexos_types::service_policy::Policy<16, 8>;
}

use copy_staging::CopyStaging;
use cortexos_types::{message::MessageBank, rpc::RpcTable, service_policy::Operation::*};
use reference_app_config::*;

#[test]
fn only_command_calls_parser_and_only_health_feeds() {
    let manifest = Manifest::new(TaskIds::new([1, 2, 3, 4, 5]).unwrap());
    let policy = manifest.policy().unwrap();
    assert_eq!(manifest.health.manager, 4);
    assert!(manifest.health.validate(&policy, 0b111110));
    assert_eq!(manifest.rpcs[0].clients, (1 << 1) | (1 << 4));
    assert_eq!(
        manifest.rpcs[1],
        kernel::RpcSpec {
            request: 12,
            reply: 13,
            server: 5,
            clients: 1 << 1,
        }
    );
    RpcTable::<2, 8>::new()
        .validate(&manifest.rpcs, &CHANNELS, &policy)
        .unwrap();
    for slot in 0..16 {
        for op in [
            SignalWait,
            SignalGive,
            QueueSend,
            QueueReceive,
            QueueInspect,
            UartRead,
            UartWrite,
            UartWaitRx,
            UartWaitTx,
            UartStats,
            UartDrain,
            LedSet,
            PwmSet,
            HealthRead,
            TaskDiagnostics,
            WatchdogFeed,
            HeartbeatOwn,
            LogSubmit,
            LogDrain,
            LogInspect,
            ClockNow,
            ClockSleep,
            ClockYield,
            RpcSubmit,
            RpcAccept,
            RpcReply,
            RpcWait,
        ] {
            assert_eq!(
                policy.granted_at(5, slot, op),
                matches!(
                    (slot, op),
                    (0, ClockSleep) | (4, HeartbeatOwn) | (12, RpcAccept) | (13, RpcReply)
                ),
                "Parser slot={slot} op={op:?}"
            );
        }
    }
    assert!(TaskIds::new([1, 2, 3, 4, 1]).is_err());
    for pid in 1..=5 {
        assert_eq!(
            policy.authorize(pid, HEALTH, WatchdogFeed).is_ok(),
            pid == 4
        );
    }
}

#[test]
fn route_a_fits_exact_outbound_partitions_but_not_the_old_pool() {
    let manifest = Manifest::new(TaskIds::new([1, 2, 3, 4, 5]).unwrap());
    let policy = manifest.policy().unwrap();
    assert_eq!(size_of::<CopyStaging>(), 1248);
    assert!(CopyStaging::fits(&policy, &CHANNELS, &UARTS));
    let mut too_large = CHANNELS;
    too_large[6].max_payload = 17;
    assert!(!CopyStaging::fits(&policy, &too_large, &UARTS));
    assert_eq!(
        CHANNELS[5].depth,
        if cfg!(feature = "p4-req-depth-1") {
            1
        } else {
            2
        }
    );
    assert_eq!(CHANNELS[5].max_payload, 192);
    assert_eq!(CHANNELS[6].max_payload, 16);
    MessageBank::<16, 31, 10224>::new()
        .configure(&CHANNELS)
        .unwrap();
    assert!(
        MessageBank::<16, 28, 9824>::new()
            .configure(&CHANNELS)
            .is_err()
    );
}

#[test]
fn both_boards_have_five_disjoint_domains() {
    assert_eq!(
        PRIORITIES,
        [
            1,
            2,
            3,
            4,
            if cfg!(feature = "p4-parser-low-prio") {
                3
            } else {
                0
            }
        ]
    );
    assert_eq!(DOMAINS[..4], bsp::REFERENCE_DOMAINS);
    assert_eq!(DOMAINS[4].arena.start, 0x2001_0000);
    assert_eq!(f303::PROTECTED_TOPOLOGY.kernel_ram.end(), Some(0x2000_5000));
    for (domains, topology) in [
        (DOMAINS, bsp::PROTECTED_TOPOLOGY),
        (f303::REFERENCE_DOMAINS_P4, f303::PROTECTED_TOPOLOGY),
    ] {
        for (i, domain) in domains.iter().enumerate() {
            assert!(domain.valid());
            assert!(
                topology
                    .user_ram
                    .contains(domain.arena.start, domain.arena.size)
            );
            assert_eq!(domain.guard().size, 32);
            assert!(
                domains[..i]
                    .iter()
                    .all(|other| !domain.arena.overlaps(other.arena))
            );
        }
        assert_eq!(domains[4].stack.size, 2048);
    }
}
