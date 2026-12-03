#[path = "../../tests/qemu_mpu/src/capacity_program.rs"]
mod capacity_program;
#[path = "../../tests/qemu_mpu/src/bridge_program.rs"]
mod bridge_program;
#[path = "../../tests/qemu_mpu/src/slow_tx_program.rs"]
mod slow_tx_program;
#[path = "../../tests/qemu_mpu/src/output_fairness_program.rs"]
mod output_fairness_program;

#[test]
fn fairness_oracle_rejects_ninth_reliable_and_unsolicited_or_duplicate_diagnostic() {
    use output_fairness_program::Fairness;
    let mut f = Fairness::new();
    assert_eq!(f.commit(true), Err(()));
    f.accepted = 2;
    for _ in 0..8 { assert_eq!(f.commit(false), Ok(())); }
    assert_eq!(f.max_run, 8);
    assert_eq!(f.commit(true), Ok(()));
    for _ in 0..8 { assert_eq!(f.commit(false), Ok(())); }
    assert_eq!(f.commit(true), Ok(()));
    assert_eq!((f.reliable, f.diagnostics), (16,2));
    assert_eq!(f.commit(true), Err(()));
    for _ in 0..16 { assert_eq!(f.commit(false), Ok(())); }
    let mut f = Fairness::new(); f.accepted = 1;
    for _ in 0..8 { assert_eq!(f.commit(false), Ok(())); }
    assert_eq!(f.commit(false), Err(()));
}
#[test]
fn fairness_bad_lines_cross_only_the_line_limit_and_have_a_recoverable_terminator() {
    use output_fairness_program as p;
    let mut bytes = [0;200];
    assert_eq!(p::bad_line(&mut bytes),p::BAD_BYTES);
    assert_eq!(p::BAD_BYTES,194);
    assert_eq!(&bytes[..193],&[b'z';193]);
    assert_eq!(bytes[193],b'\n');
    assert_eq!(p::BAD_LINES-p::DIAGNOSTICS,4);
    assert!(p::JOB_LINES >= 4 && p::JOB_LINES <= bridge_program::LINES);
}

#[test]
fn slow_tx_stimulus_fills_the_real_pipeline_without_overfilling_command_queue() {
    use slow_tx_program as p;
    let mut seen = std::collections::BTreeSet::new();
    for index in 0..p::RECORDS {
        let mut payload = [0; p::PAYLOAD_BYTES];
        p::payload(index, &mut payload);
        assert!(seen.insert(payload));
        assert!(payload.is_ascii() && !payload.contains(&b'\n') && !payload.contains(&b'\r'));
        let mut command = [0; 192];
        let len = p::command(index, &mut command);
        assert_eq!(len, p::COMMAND_BYTES);
        assert!(len <= 192);
        assert_eq!(&command[..5], b"ECHO ");
        assert_eq!(&command[5..len - 1], &payload);
        assert_eq!(command[len - 1], b'\n');
    }
    assert_eq!(p::WIRE_BYTES, 178);
    assert_eq!(p::RECORDS * p::PAYLOAD_BYTES, 2816);
    let uart_records = 1024 / p::WIRE_BYTES;
    assert!(p::RECORDS > uart_records + 1 + 8);
    // Even if diagnostics occupy the UART, eight output slots plus the blocked
    // command and eight input slots suffice for this bounded stimulus.
    assert!(p::RECORDS <= 8 + 1 + 8);
}
#[path = "../../src/cnc_gcode.rs"]
mod cnc_gcode;
use capacity_program::Limit;

#[test]
fn capacity_stimuli_hit_each_frozen_limit_without_hitting_the_other() {
    assert_eq!(cnc_gcode::MAX_JOB_LINES, 128);
    assert_eq!(cnc_gcode::JOB_ARENA_BYTES, 8192);
    assert_eq!(cnc_gcode::MAX_GCODE_LINE_LEN, 120);
    for limit in [Limit::Lines, Limit::Bytes] {
        let mut unique = std::collections::BTreeSet::new();
        let mut total = 0;
        for index in 0..limit.lines() {
            let mut line = [0; 120];
            let len = limit.line(index, &mut line);
            let text = std::str::from_utf8(&line[..len]).unwrap();
            let mut normalized = [0; 120];
            assert_eq!(cnc_gcode::preprocess_line(text, &mut normalized), Ok(len));
            assert_eq!(normalized[..len], line[..len]);
            assert!(unique.insert(text.to_owned()));
            total += len;
        }
        assert_eq!(total, limit.bytes());
    }
    assert!(Limit::Lines.bytes() < cnc_gcode::JOB_ARENA_BYTES);
    assert!(Limit::Bytes.lines() < cnc_gcode::MAX_JOB_LINES);
}

#[test]
fn capacity_load_commands_fit_the_real_command_limit_and_round_trip() {
    for limit in [Limit::Lines, Limit::Bytes] {
        assert!(!limit.name().is_empty());
        for index in 0..limit.lines() {
            let mut command = [0xA5; 192];
            let len = limit.load_command(index, &mut command);
            assert!(len <= 192);
            assert_eq!(command[len - 1], b'\n');
            let payload = &command[b"CNC LOAD LINE ".len()..len - 1];
            let mut expected = [0; 120];
            let n = limit.line(index, &mut expected);
            assert_eq!(payload, &expected[..n]);
            assert!(command[len..].iter().all(|b| *b == 0xA5));
        }
    }
}

#[test]
fn overflow_probe_is_exactly_one_nonempty_normalized_byte() {
    let command = capacity_program::OVERFLOW_COMMAND;
    let payload = command.strip_prefix(b"CNC LOAD LINE ").unwrap().strip_suffix(b"\n").unwrap();
    let mut normalized = [0; 120];
    assert_eq!(cnc_gcode::preprocess_line(std::str::from_utf8(payload).unwrap(), &mut normalized), Ok(1));
    assert_eq!(normalized[0], b'X');
}

#[test]
fn control_job_has_distinct_normalized_lines_and_one_line_per_window() {
    let mut unique = std::collections::BTreeSet::new();
    for index in 0..bridge_program::LINES {
        let mut line = [0;bridge_program::LINE_BYTES];
        bridge_program::line(index,&mut line);
        let mut normalized = [0;120];
        assert_eq!(cnc_gcode::preprocess_line(std::str::from_utf8(&line).unwrap(),&mut normalized),Ok(64));
        assert_eq!(&normalized[..64],&line);
        assert!(unique.insert(line));
        let mut command = [0xA5;192];
        let len = bridge_program::load(index,&mut command);
        assert!(len <= 192 && command[len-1] == b'\n');
        assert_eq!(&command[b"CNC LOAD LINE ".len()..len-1],&line);
        assert!(command[len..].iter().all(|b|*b==0xA5));
    }
    assert_eq!(unique.len(),32);
    assert!(bridge_program::LINE_BYTES+1 < 127);
    assert!(2*(bridge_program::LINE_BYTES+1) >= 127);
}
#[test]
fn ack_confirmation_distinguishes_effect_from_a_failed_preceding_query() {
    use capacity_program::{resolve_ack, AckEffect};
    assert_eq!(resolve_ack(0, 1, 0), Some(AckEffect::NotApplied));
    assert_eq!(resolve_ack(0, 1, 1), Some(AckEffect::Applied));
    assert_eq!(resolve_ack(127, 128, 128), Some(AckEffect::Applied));
}

#[test]
fn ack_confirmation_rejects_skips_duplicates_and_counter_wrap() {
    use capacity_program::resolve_ack;
    for (old, issued, observed) in [(3, 4, 2), (3, 4, 5), (3, 5, 4), (3, 3, 3), (usize::MAX, 0, 0)] {
        assert_eq!(resolve_ack(old, issued, observed), None);
    }
}
