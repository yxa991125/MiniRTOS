#[path = "../../tests/qemu_mpu/src/joint_load_program.rs"]
mod plan;

#[test]
fn joint_load_has_ten_fixed_hold_windows_and_a_separate_bounded_drain() {
    let mut held = 0;
    for tick in 0..plan::DURATION {
        assert_eq!(plan::held(tick), tick % plan::WINDOW_TICKS < plan::HOLD_TICKS);
        held += u32::from(plan::held(tick));
    }
    assert_eq!(held, plan::WINDOWS * plan::HOLD_TICKS);
    assert!(!plan::held(plan::DURATION));
    assert_eq!(plan::DURATION, 10000);
    assert_eq!(plan::DRAIN_TICKS, 2000);
    assert_eq!((plan::PERIOD, plan::MAX_OUTSTANDING), (40, 8));
    assert_eq!(plan::BAD_BYTES, 193 + 1);
}
#[test]
fn joint_commands_are_bounded_unique_and_keep_sender_requests_in_each_burst() {
    let mut values = std::collections::BTreeSet::new();
    for index in 0..256 {
        let mut bytes = [0; plan::COMMAND_BYTES];
        let n = plan::command(index, &mut bytes);
        assert!(n <= 192 && bytes[n-1] == b'\n');
        if plan::snapshot(index) {
            assert_eq!(&bytes[..n], b"CNC STAT\n");
        } else {
            let mut body = [0; plan::PAYLOAD_BYTES];
            plan::payload(index, &mut body);
            assert_eq!(&bytes[..5], b"ECHO ");
            assert_eq!(&bytes[5..n-1], &body);
            assert!(values.insert(body));
        }
    }
    assert_eq!(values.len(), 224);
    for start in (0..256).step_by(8) {
        assert_eq!((start..start+8).filter(|i| plan::snapshot(*i)).count(), 1);
    }
}

#[test]
fn joint_background_health_families_do_not_consume_a_command_reply() {
    for line in [
        "health: uptime=1000ms reset=software",
        "health_sample: known=6 unknown=0",
        "health_task pid=1 state=Ready",
        "diag: health uptime=9893 stale=1",
        "diag: health unavailable",
        "diag: trace create=6 ctxsw=10",
        "diag: trace unavailable",
        "diag: task pid=1 state=Ready",
        "diag: task pid=7 unavailable",
    ] {
        assert!(plan::background_health_line(line), "{line}");
    }
}

#[test]
fn joint_background_classifier_keeps_business_errors_and_unknown_lines_visible() {
    for line in [
        "health", "healthwhatever", "health_task", "diag:", "diag: health", "diag: arbitrary",
        "ERR line_drop", "ERR outcome_unknown", "CNC state=completed machine=idle",
        "CNC lines=2 sent=2 acked=2", "CNC errors=0 last_error=0", "JOINT_0000002Dxxxxxxxx",
    ] {
        assert!(!plan::background_health_line(line), "{line}");
    }
    for index in 0..256 {
        let mut bytes=[0;plan::PAYLOAD_BYTES];
        plan::payload(index,&mut bytes);
        assert!(!plan::background_health_line(core::str::from_utf8(&bytes).unwrap()));
    }
}

#[test]
fn joint_drain_waits_for_accepted_server_work_after_client_timeout() {
    assert!(plan::server_replies_pending(0,0,1));
    assert!(!plan::server_replies_pending(1,0,1));
    assert!(plan::server_replies_pending(21,17,5));
    assert!(!plan::server_replies_pending(22,17,5));
    assert!(plan::server_replies_pending(0,1,0));
    assert!(!plan::server_replies_pending(1,1,0));
}

#[test]
fn joint_drain_does_not_defer_excess_counts_or_hide_overflow() {
    for snapshots in 0..16 {
        for unknown in 0..16 {
            let expected=snapshots+unknown;
            assert!(!plan::server_replies_pending(expected,snapshots,unknown));
            assert!(!plan::server_replies_pending(expected+1,snapshots,unknown));
            if expected>0 {assert!(plan::server_replies_pending(expected-1,snapshots,unknown));}
        }
    }
    assert!(std::panic::catch_unwind(||plan::server_replies_pending(0,usize::MAX,1)).is_err());
}
