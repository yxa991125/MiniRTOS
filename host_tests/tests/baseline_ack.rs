#[path = "../../tests/qemu_mpu/src/baseline_ack_program.rs"]
mod plan;
use plan::Confirmation;

#[test]
fn nine_effects_map_to_real_baseline_opcodes_and_read_only_queries() {
    assert_eq!(
        (10..=18)
            .map(|s| plan::opcode(s).unwrap())
            .collect::<Vec<_>>(),
        [10, 1, 3, 3, 4, 6, 11, 11, 11]
    );
    assert_eq!(
        (plan::EFFECTS, plan::QUERY_RETRIES, plan::DELAY_TICKS),
        (9, 8, 110)
    );
    for step in 0..30 {
        assert_eq!(Confirmation::new(step).is_some(), (10..=18).contains(&step));
    }
    assert_eq!(Confirmation::new(10).unwrap().query(), b"CNC LINK STAT\n");
    for step in 11..=18 {
        assert_eq!(Confirmation::new(step).unwrap().query(), b"CNC STAT\n");
    }
}
fn lines(step: usize) -> [String; 3] {
    let (state, machine, loading) = if step <= 14 {
        ("idle", "unknown", u8::from(step < 14))
    } else if step == 18 {
        ("completed", "idle", 0)
    } else {
        ("streaming", "unknown", 0)
    };
    let total = if step == 11 {
        0
    } else if step == 12 {
        1
    } else {
        2
    };
    let acked = if step == 16 {
        1
    } else if step >= 17 {
        2
    } else {
        0
    };
    let sent = if step >= 15 { 2 } else { 0 };
    [
        format!("CNC state={state} machine={machine} loading={loading} runtime=online link=bridge"),
        format!(
            "CNC lines={total} sent={sent} acked={acked} inflight={} inflight_lines={}",
            (sent - acked) * 6,
            sent - acked
        ),
        "CNC errors=0 last_error=0 last_resp_len=17".into(),
    ]
}
#[test]
fn confirmation_requires_all_three_lines_and_exact_effect_not_the_unknown_reply() {
    assert!(
        Confirmation::new(10)
            .unwrap()
            .accept("CNC link=bridge")
            .unwrap()
    );
    for step in 11..=18 {
        let mut c = Confirmation::new(step).unwrap();
        assert!(c.accept("ERR outcome_unknown").is_err());
        for (part, text) in lines(step).into_iter().enumerate() {
            assert_eq!(c.accept(&text), Ok(part == 2));
        }
    }
}
#[test]
fn no_effect_duplicate_load_extra_ack_and_changed_state_are_inconclusive() {
    for step in 11..=18 {
        let valid = lines(step);
        for wrong in [
            valid[0].replace("online", "offline"),
            valid[0].replace("bridge", "uart"),
            valid[0]
                .replace("state=idle", "state=faulted")
                .replace("state=streaming", "state=idle")
                .replace("state=completed", "state=idle"),
        ] {
            assert!(Confirmation::new(step).unwrap().accept(&wrong).is_err());
        }
        for wrong in [
            valid[1]
                .replace("lines=2", "lines=3")
                .replace("lines=1", "lines=2")
                .replace("lines=0", "lines=1"),
            "CNC lines=2 sent=2 acked=3 inflight=0 inflight_lines=0".into(),
            "CNC lines=2 sent=4294967296 acked=0 inflight=0 inflight_lines=0".into(),
        ] {
            let mut c = Confirmation::new(step).unwrap();
            c.accept(&valid[0]).unwrap();
            assert!(c.accept(&wrong).is_err());
        }
    }
}
#[test]
fn malformed_partial_or_error_snapshot_never_confirms_success() {
    for tail in [
        "CNC errors=1 last_error=0 last_resp_len=0",
        "CNC errors=0 last_error=1 last_resp_len=0",
        "CNC errors=0 last_error=0 last_resp_len=97",
        "CNC errors=0 last_error=0 last_resp_len=0 extra=0",
        "ERR outcome_unknown",
    ] {
        let mut c = Confirmation::new(11).unwrap();
        let good = lines(11);
        c.accept(&good[0]).unwrap();
        c.accept(&good[1]).unwrap();
        assert!(c.accept(tail).is_err());
    }
}

#[test]
fn fixed_job_accepts_each_stream_position_and_only_bounded_decimal_response_lengths() {
    for (step, counters) in [
        (15, "CNC lines=2 sent=0 acked=0 inflight=0 inflight_lines=0"),
        (15, "CNC lines=2 sent=1 acked=0 inflight=6 inflight_lines=1"),
        (
            15,
            "CNC lines=2 sent=2 acked=0 inflight=12 inflight_lines=2",
        ),
        (16, "CNC lines=2 sent=1 acked=1 inflight=0 inflight_lines=0"),
        (16, "CNC lines=2 sent=2 acked=1 inflight=6 inflight_lines=1"),
    ] {
        for length in 0..=96 {
            let mut c = Confirmation::new(step).unwrap();
            assert_eq!(c.accept(&lines(step)[0]), Ok(false));
            assert_eq!(c.accept(counters), Ok(false));
            assert_eq!(
                c.accept(&format!("CNC errors=0 last_error=0 last_resp_len={length}")),
                Ok(true)
            );
        }
    }
    for length in [
        "",
        "+0",
        "-0",
        "1x",
        " 1",
        "1 ",
        "97",
        "4294967296",
        "999999999999999999999999999",
    ] {
        let mut c = Confirmation::new(11).unwrap();
        let good = lines(11);
        c.accept(&good[0]).unwrap();
        c.accept(&good[1]).unwrap();
        assert!(
            c.accept(&format!("CNC errors=0 last_error=0 last_resp_len={length}"))
                .is_err()
        );
    }
}
