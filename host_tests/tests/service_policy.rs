#![allow(dead_code)]
#[path = "../../src/task/service_policy.rs"]
mod service_policy;

use service_policy::{
    Handle, ObjectKind as Kind, Operation as Op, PolicyBuilder, PolicyError as Error,
};

#[test]
fn handles_are_stable_object_ids_not_pointers_or_bearer_authority() {
    let mut builder = PolicyBuilder::<3, 2>::new();
    let signal = builder.define(0, Kind::Signal).unwrap();
    assert_eq!(signal.raw(), 0xC001_0100);
    builder.grant(0, signal, Op::SignalWait).unwrap();
    let policy = builder.finish();
    assert_eq!(policy.authorize(0, signal, Op::SignalWait), Ok(0));
    assert_eq!(
        policy.authorize(1, signal, Op::SignalWait),
        Err(Error::Denied)
    );
    assert_eq!(
        policy.authorize(0, signal, Op::SignalGive),
        Err(Error::Denied)
    );
    assert_eq!(
        policy.authorize(2, signal, Op::SignalWait),
        Err(Error::InvalidPrincipal)
    );
    assert_eq!(
        policy.authorize(usize::MAX, signal, Op::SignalWait),
        Err(Error::InvalidPrincipal)
    );
}

#[test]
fn direction_and_object_grants_do_not_leak_to_neighbors() {
    let mut builder = PolicyBuilder::<2, 2>::new();
    let a = builder.define(0, Kind::Signal).unwrap();
    let b = builder.define(1, Kind::Signal).unwrap();
    builder.grant(0, a, Op::SignalWait).unwrap();
    builder.grant(1, a, Op::SignalGive).unwrap();
    builder.grant(0, b, Op::SignalGive).unwrap();
    let policy = builder.finish();
    assert_eq!(policy.authorize(0, a, Op::SignalGive), Err(Error::Denied));
    assert_eq!(policy.authorize(1, a, Op::SignalWait), Err(Error::Denied));
    assert_eq!(policy.authorize(0, b, Op::SignalGive), Ok(1));
    assert_eq!(policy.authorize(0, b, Op::SignalWait), Err(Error::Denied));
    assert_eq!(policy.authorize(1, b, Op::SignalGive), Err(Error::Denied));
}

#[test]
fn every_single_bit_handle_forgery_is_rejected_without_extra_grants() {
    let mut builder = PolicyBuilder::<16, 1>::new();
    let signal = builder.define(0, Kind::Signal).unwrap();
    builder.grant(0, signal, Op::SignalWait).unwrap();
    let policy = builder.finish();
    for bit in 0..32 {
        assert!(
            policy
                .authorize(
                    0,
                    Handle::from_raw(signal.raw() ^ (1 << bit)),
                    Op::SignalWait
                )
                .is_err(),
            "bit {bit}"
        );
    }
    assert_eq!(policy.authorize(0, signal, Op::SignalWait), Ok(0));
}

#[test]
fn invalid_prefix_missing_slot_and_type_mismatch_are_distinct() {
    let mut builder = PolicyBuilder::<3, 1>::new();
    let uart = builder.define(0, Kind::Uart).unwrap();
    builder.grant(0, uart, Op::UartRead).unwrap();
    let policy = builder.finish();
    for raw in [
        0,
        u32::MAX,
        0xC000_0300,
        0xC002_0300,
        0xC001_0301,
        0xC001_03FF,
    ] {
        assert_eq!(
            policy.authorize(0, Handle::from_raw(raw), Op::UartRead),
            Err(Error::InvalidHandle)
        );
    }
    assert_eq!(
        policy.authorize(0, Handle::from_raw(0xC001_0100), Op::SignalWait),
        Err(Error::WrongType)
    );
    assert_eq!(
        policy.authorize(0, uart, Op::SignalWait),
        Err(Error::WrongType)
    );
    assert_eq!(policy.authorize(0, uart, Op::UartWrite), Err(Error::Denied));
}

#[test]
fn rejected_boot_configuration_does_not_partially_change_policy() {
    let mut builder = PolicyBuilder::<1, 1>::new();
    let handle = builder.define(0, Kind::Signal).unwrap();
    builder.grant(0, handle, Op::SignalWait).unwrap();
    assert_eq!(builder.define(0, Kind::Uart), Err(Error::AlreadyDefined));
    assert_eq!(builder.define(1, Kind::Signal), Err(Error::Capacity));
    assert_eq!(
        builder.define(usize::MAX, Kind::Signal),
        Err(Error::Capacity)
    );
    assert_eq!(
        builder.grant(0, handle, Op::WatchdogFeed),
        Err(Error::WrongType)
    );
    assert_eq!(
        builder.grant(1, handle, Op::SignalGive),
        Err(Error::InvalidPrincipal)
    );
    assert_eq!(
        builder.grant(0, Handle::from_raw(0), Op::SignalGive),
        Err(Error::InvalidHandle)
    );
    let policy = builder.finish();
    assert_eq!(policy.authorize(0, handle, Op::SignalWait), Ok(0));
    assert_eq!(
        policy.authorize(0, handle, Op::SignalGive),
        Err(Error::Denied)
    );
}

#[test]
fn repeated_grants_are_idempotent_and_explicitly_additive() {
    let mut builder = PolicyBuilder::<1, 2>::new();
    let handle = builder.define(0, Kind::Signal).unwrap();
    for _ in 0..10 {
        builder.grant(0, handle, Op::SignalWait).unwrap();
    }
    builder.grant(0, handle, Op::SignalGive).unwrap();
    let policy = builder.finish();
    assert!(policy.has_grants(0));
    assert!(!policy.has_grants(1));
    assert!(!policy.has_grants(usize::MAX));
    assert_eq!(policy.authorize(0, handle, Op::SignalWait), Ok(0));
    assert_eq!(policy.authorize(0, handle, Op::SignalGive), Ok(0));
}

#[test]
fn handle_slot_encoding_never_truncates_an_oversized_index() {
    let mut builder = PolicyBuilder::<257, 1>::new();
    let last = builder.define(255, Kind::Signal).unwrap();
    assert_eq!(last.raw(), 0xC001_01FF);
    assert_eq!(builder.define(256, Kind::Signal), Err(Error::Capacity));
    builder.grant(0, last, Op::SignalWait).unwrap();
    assert_eq!(builder.finish().authorize(0, last, Op::SignalWait), Ok(255));
}

#[test]
fn empty_resource_and_principal_tables_fail_closed() {
    let mut empty = PolicyBuilder::<0, 1>::new();
    assert_eq!(empty.define(0, Kind::Signal), Err(Error::Capacity));
    let mut no_tasks = PolicyBuilder::<1, 0>::new();
    let signal = no_tasks.define(0, Kind::Signal).unwrap();
    assert_eq!(
        no_tasks.grant(0, signal, Op::SignalWait),
        Err(Error::InvalidPrincipal)
    );
    assert_eq!(
        no_tasks.finish().authorize(0, signal, Op::SignalWait),
        Err(Error::InvalidPrincipal)
    );
}

#[test]
fn all_declared_operations_have_non_aliasing_type_checked_rights() {
    let operations = [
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
        Op::LogInspect,
        Op::ClockNow,
        Op::ClockSleep,
        Op::ClockYield,
        Op::RpcSubmit,
        Op::RpcAccept,
        Op::RpcReply,
        Op::RpcWait,
    ];
    for operation in operations {
        let mut builder = PolicyBuilder::<1, 1>::new();
        let handle = builder.define(0, operation.kind()).unwrap();
        builder.grant(0, handle, operation).unwrap();
        let policy = builder.finish();
        for other in operations {
            let expected = if other == operation {
                Ok(0)
            } else if other.kind() == operation.kind() {
                Err(Error::Denied)
            } else {
                Err(Error::WrongType)
            };
            assert_eq!(
                policy.authorize(0, handle, other),
                expected,
                "{operation:?} vs {other:?}"
            );
        }
    }
}

#[test]
fn policy_storage_has_a_fixed_kernel_budget() {
    assert!(core::mem::size_of::<service_policy::Policy<16, 8>>() <= 640);
}

#[test]
fn constant_empty_builder_matches_runtime_initialization_without_shared_grants() {
    let mut constant = const { PolicyBuilder::<2, 2>::new() };
    let mut runtime = PolicyBuilder::<2, 2>::new();
    for builder in [&mut constant, &mut runtime] {
        let clock = builder.define(0, Kind::Clock).unwrap();
        let signal = builder.define(1, Kind::Signal).unwrap();
        builder.grant(0, clock, Op::ClockNow).unwrap();
        builder.grant(1, signal, Op::SignalWait).unwrap();
    }
    let constant = constant.finish();
    let runtime = runtime.finish();
    for caller in 0..=2 {
        assert_eq!(constant.has_grants(caller), runtime.has_grants(caller));
        for handle in [Handle::from_raw(0xC001_0700), Handle::from_raw(0xC001_0101)] {
            for operation in [Op::ClockNow, Op::ClockSleep, Op::SignalWait, Op::SignalGive] {
                assert_eq!(constant.authorize(caller, handle, operation),
                           runtime.authorize(caller, handle, operation));
            }
        }
    }
    let fresh = const { PolicyBuilder::<2, 2>::new() }.finish();
    assert!(!fresh.has_grants(0) && !fresh.has_grants(1));
    assert_eq!(fresh.kind_at(0), None);
    assert_eq!(fresh.kind_at(1), None);
    assert_eq!(constant.authorize(0, Handle::from_raw(0xC001_0700), Op::ClockNow), Ok(0));
    assert_eq!(constant.authorize(1, Handle::from_raw(0xC001_0101), Op::SignalWait), Ok(1));
}

#[test]
fn operation_presence_scans_all_principals_without_granting_new_rights() {
    let mut builder = PolicyBuilder::<4, 3>::new();
    let clock = builder.define(0, Kind::Clock).unwrap();
    let controls = builder.define(3, Kind::Controls).unwrap();
    builder.grant(0, clock, Op::ClockNow).unwrap();
    builder.grant(2, controls, Op::LedSet).unwrap();
    let policy = builder.finish();
    assert!(policy.has_operation(Op::ClockNow));
    assert!(policy.has_operation(Op::LedSet));
    for op in [Op::PwmSet, Op::ClockSleep, Op::HealthRead] {
        assert!(!policy.has_operation(op));
    }
    assert_eq!(policy.authorize(0, controls, Op::LedSet), Err(Error::Denied));
    assert_eq!(policy.authorize(2, controls, Op::PwmSet), Err(Error::Denied));
    assert!(!PolicyBuilder::<0, 0>::new().finish().has_operation(Op::LedSet));
}
