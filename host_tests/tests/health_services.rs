#![allow(dead_code)]
#[path = "../../src/task/health.rs"]
mod health;
#[path = "../../src/task/service_policy.rs"]
mod service_policy;
use health::*;
use service_policy::{ObjectKind, Operation, Policy, PolicyBuilder};
fn policy(extra_feed: bool) -> Policy<4, 8> {
    let mut b = PolicyBuilder::<4, 8>::new();
    let h = b.define(0, ObjectKind::Health).unwrap();
    for pid in [1, 2] {
        b.grant(pid, h, Operation::HeartbeatOwn).unwrap();
    }
    b.grant(2, h, Operation::WatchdogFeed).unwrap();
    if extra_feed {
        b.grant(1, h, Operation::WatchdogFeed).unwrap();
    }
    b.finish()
}
#[test]
fn heartbeat_freshness_has_the_legacy_inclusive_boundary_and_wrap_behavior() {
    assert!(heartbeat_fresh(true, 10, 1000, 1010));
    assert!(!heartbeat_fresh(true, 10, 1000, 1011));
    assert!(!heartbeat_fresh(false, 10, 1000, 10));
    let last = u32::MAX - 500;
    assert!(heartbeat_fresh(true, last, 1000, last.wrapping_add(1000)));
    assert!(!heartbeat_fresh(true, last, 1000, last.wrapping_add(1001)));
}
const SPEC: HealthSpec = HealthSpec {
    slot: 0,
    members: 6,
    manager: 2,
    heartbeat_ms: 1000,
    watchdog_ms: Some(1500),
};

#[test]
fn controls_require_only_the_backends_with_actual_operation_grants() {
    for grant_mask in 0..4 {
        let mut builder = PolicyBuilder::<4, 8>::new();
        let clock = builder.define(0, ObjectKind::Clock).unwrap();
        let controls = builder.define(3, ObjectKind::Controls).unwrap();
        builder.grant(1, clock, Operation::ClockNow).unwrap();
        if grant_mask & 1 != 0 { builder.grant(7, controls, Operation::LedSet).unwrap(); }
        if grant_mask & 2 != 0 { builder.grant(2, controls, Operation::PwmSet).unwrap(); }
        let policy = builder.finish();
        for led in [false, true] {
            for pwm in [false, true] {
                let expected = (grant_mask & 1 == 0 || led) && (grant_mask & 2 == 0 || pwm);
                assert_eq!(validate_controls(&policy, led, pwm), expected,
                           "grants={grant_mask}, led={led}, pwm={pwm}");
            }
        }
    }
}

#[test]
fn controls_duplicate_objects_remain_invalid_and_absent_objects_need_no_devices() {
    assert!(validate_controls(&PolicyBuilder::<0, 0>::new().finish(), false, false));
    let mut builder = PolicyBuilder::<4, 8>::new();
    let clock = builder.define(0, ObjectKind::Clock).unwrap();
    builder.grant(7, clock, Operation::ClockNow).unwrap();
    assert!(validate_controls(&builder.finish(), false, false));
    let mut builder = PolicyBuilder::<4, 8>::new();
    builder.define(1, ObjectKind::Controls).unwrap();
    builder.define(2, ObjectKind::Controls).unwrap();
    let policy = builder.finish();
    for led in [false, true] {
        for pwm in [false, true] {
            assert!(!validate_controls(&policy, led, pwm));
        }
    }
}
#[test]
fn health_spec_requires_all_protected_members_and_the_unique_watchdog_manager() {
    assert!(SPEC.validate(&policy(false), 6));
    assert!(!SPEC.validate(&policy(true), 6));
    for changed in [
        HealthSpec { members: 2, ..SPEC },
        HealthSpec { members: 7, ..SPEC },
        HealthSpec { manager: 1, ..SPEC },
        HealthSpec { manager: 8, ..SPEC },
        HealthSpec {
            heartbeat_ms: 0,
            ..SPEC
        },
        HealthSpec {
            heartbeat_ms: 1001,
            ..SPEC
        },
        HealthSpec {
            watchdog_ms: Some(0),
            ..SPEC
        },
        HealthSpec {
            watchdog_ms: Some(1501),
            ..SPEC
        },
        HealthSpec { slot: 1, ..SPEC },
    ] {
        assert!(!changed.validate(&policy(false), 6));
    }
    assert!(
        HealthSpec {
            watchdog_ms: None,
            ..SPEC
        }
        .validate(&policy(false), 6)
    );
}
#[test]
fn missing_heartbeat_and_duplicate_health_object_are_configuration_errors() {
    let mut b = PolicyBuilder::<4, 8>::new();
    let h = b.define(0, ObjectKind::Health).unwrap();
    b.grant(1, h, Operation::HeartbeatOwn).unwrap();
    b.grant(2, h, Operation::WatchdogFeed).unwrap();
    assert!(!SPEC.validate(&b.finish(), 6));
    let mut b = PolicyBuilder::<4, 8>::new();
    let h = b.define(0, ObjectKind::Health).unwrap();
    b.define(1, ObjectKind::Health).unwrap();
    for pid in [1, 2] {
        b.grant(pid, h, Operation::HeartbeatOwn).unwrap();
    }
    b.grant(2, h, Operation::WatchdogFeed).unwrap();
    assert!(!SPEC.validate(&b.finish(), 6));
}
fn snapshot() -> HealthSnapshot {
    HealthSnapshot {
        uptime_ticks: u32::MAX,
        live_tasks: 3,
        registered_heartbeats: 2,
        stale_tasks: 1,
        stack_warning_tasks: 0,
        reset_reason: 4,
        watchdog_enabled: true,
        watchdog_feeds: u32::MAX,
        uart_rx_bytes: 1,
        uart_tx_bytes: 2,
        uart_rx_overflows: 3,
        uart_tx_overflows: 4,
        uart_rx_errors: 5,
    }
}
#[test]
fn health_wire_is_explicit_and_has_no_native_padding() {
    let h = snapshot();
    let bytes = h.encode();
    assert_eq!(bytes.len(), 52);
    assert_eq!(HealthSnapshot::decode(&bytes), Some(h));
    assert_eq!(bytes[20..24], 4u32.to_le_bytes());
    assert_eq!(bytes[24..28], 1u32.to_le_bytes());
    assert_eq!(HealthSnapshot::decode(&bytes[..51]), None);
}
#[test]
fn health_decoder_rejects_bad_flags_reset_tags_and_impossible_counts() {
    for (offset, value) in [(4, 9u32), (8, 4), (12, 3), (16, 4), (20, 8), (24, 2)] {
        let mut bytes = snapshot().encode();
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        assert_eq!(HealthSnapshot::decode(&bytes), None);
    }
}
fn task() -> TaskInfo {
    TaskInfo {
        pid: 1,
        state: 1,
        protected: true,
        base_priority: 1,
        priority: 1,
        remaining_slice: 9,
        wake_tick: u32::MAX,
        has_timeout: false,
        runtime_ticks: 13,
        stack_size_words: 1016,
        stack_free_low_water_words: 800,
        stack_used_high_water_words: 216,
        heartbeat_registered: true,
        heartbeat_timeout_ticks: 1000,
        heartbeat_age_ticks: 1001,
        heartbeat_stale: true,
    }
}
#[test]
fn task_wire_contains_values_not_stack_or_tcb_addresses() {
    let t = task();
    let bytes = t.encode();
    assert_eq!(bytes.len(), 64);
    assert_eq!(TaskInfo::decode(&bytes), Some(t));
    assert_eq!(decode::<16>(&bytes).unwrap()[12..], [1, 1000, 1001, 1]);
}
#[test]
fn task_decoder_rejects_invalid_state_flags_and_stack_accounting() {
    for (offset, value) in [
        (0, 8u32),
        (4, 4),
        (8, 2),
        (28, 2),
        (40, 1017),
        (44, 215),
        (48, 0),
        (60, 2),
    ] {
        let mut bytes = task().encode();
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        assert_eq!(TaskInfo::decode(&bytes), None);
    }
}
#[test]
fn trace_and_list_encoding_are_fixed_word_sequences() {
    let words = [u32::MAX, 1, 2, 3, 4, 5, 6, 7, 8];
    let bytes = encode::<36>(&words);
    assert_eq!(decode::<9>(&bytes), Some(words));
    assert_eq!(decode::<8>(&bytes), None);
}
