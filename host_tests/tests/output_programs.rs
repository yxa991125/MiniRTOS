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
