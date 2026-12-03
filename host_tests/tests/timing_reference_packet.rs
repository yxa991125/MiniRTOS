#[allow(dead_code)]
#[path = "../../tests/fixtures/timing_probe/src/reference_contract.rs"]
mod reference_contract;
#[path = "../../tests/fixtures/timing_probe/src/reference_packet.rs"]
mod packet;
use reference_contract::*;

fn good() -> (Observation, [Sample; COUNT]) {
    let before = Clocks { cr: (1 << 0) | (1 << 1) | (1 << 24) | (1 << 25),
        pllcfgr: 16 | (336 << 6) | (1 << 16) | (7 << 24), cfgr: 10 | (4 << 10),
        ..Clocks::default() };
    let mut o = Observation { before, after: before,
        during: Clocks { cr: before.cr | HSE_ACTIVE, cfgr: before.cfgr | RTCPRE_BITS,
            apb2enr: TIM11_BIT, ..before },
        context: Context { dwt: 1, demcr: 1 << 24, ..Context::default() },
        timer: Timer { cr1: 1, ccmr1: 13, ccer: 1, arr: 65_535, remap: 2, ..Timer::default() },
        window: Window { timer_start_cycles_after: 6, timer_stop_cycles_before: 41_994,
            cycles_stop: 42_000, timer_stop: 500, ..Window::default() },
        completed: 16, phase: 6, ..Observation::default() };
    let mut samples = [Sample::default(); COUNT];
    for (i, s) in samples.iter_mut().enumerate() {
        let ccr = (i as u32 + 1) * 2604;
        *s = Sample { ccr, status_before: CC1IF, polls: 2,
            cycles_before: ccr + 12, cycles_after: ccr + 24,
            timer_before: ccr / 84, timer_after: (ccr + 12) / 84, ..Sample::default() };
    }
    o.ratio = validate(&samples, o.window).unwrap();
    (o, samples)
}

#[test]
fn publishes_distinct_fixed_packet_without_using_legacy_header() {
    let (o, s) = good();
    let w = packet::encode(o, &s, 0);
    assert_eq!(w.len(), 192);
    assert_eq!(&w[..8], &[2, 1, 5, 0, 16, 0, 192, 0]);
    assert_eq!(&w[55..60], &[6, 60_000, 100_000, 84_000_000, 0]);
    assert_eq!(&w[60..64], &[0; 4]);
    assert_eq!(packet::SAMPLE_START + COUNT * 8, packet::WORDS);
    if let Some(path) = std::env::var_os("CORTEXOS_REFERENCE_PACKET_PATH") {
        let bytes: Vec<_> = w.iter().flat_map(|v| v.to_le_bytes()).collect();
        std::fs::write(path, bytes).unwrap();
    }
}

#[test]
fn raw_clock_sample_and_ratio_fields_are_preserved() {
    let (o, s) = good();
    let w = packet::encode(o, &s, 0);
    assert_eq!(w[8], o.before.cr);
    assert_eq!(w[15], o.during.cr);
    assert_eq!(&w[22..29], &w[8..15]);
    assert_eq!(&w[43..45], &[39_060, 3720]);
    assert_eq!(&w[64..72], &[2604, CC1IF, 0, 2, 2616, 2628, 31, 31]);
    assert_eq!(w[184], s[15].ccr);
    assert_eq!(w[191], s[15].timer_after);
}

#[test]
fn partial_capture_and_cleanup_failure_are_not_overwritten_by_success() {
    let (mut o, mut s) = good();
    o.phase = 4; o.completed = 3; o.error = Error::CaptureTimeout as u32;
    o.cleanup_error = Error::Restore as u32;
    s[3].status_before = CC1IF | CC1OF;
    let w = packet::encode(o, &s, 0);
    assert_eq!(&w[..6], &[0x8000_0008, 1, 5, 6, 3, 8]);
    assert_eq!(w[55], 4);
    assert_eq!(w[64 + 3 * 8 + 1], CC1IF | CC1OF);
}

#[test]
fn cleanup_only_failure_keeps_primary_result_unmodified() {
    let (mut o, s) = good();
    o.phase = 5;
    o.cleanup_error = Error::Restore as u32;
    let w = packet::encode(o, &s, 0);
    assert_eq!(&w[..6], &[0x8000_0008, 1, 5, 0, 16, 8]);
}

#[test]
fn missing_phase_count_restore_and_forged_ratio_cannot_publish_success() {
    let (good, s) = good();
    for o in [Observation { phase: 5, ..good }, Observation { completed: 15, ..good },
        Observation { after: Clocks::default(), ..good },
        Observation { ratio: Ratio { counter_ticks: 1, ..good.ratio }, ..good }]
    { assert_eq!(packet::encode(o, &s, 0)[0], 0x8000_0007); }
}

#[test]
fn initialization_failure_remains_a_terminal_failure_with_its_raw_code() {
    let (o, s) = good();
    let w = packet::encode(o, &s, 14);
    assert_eq!(w[0], 0x8000_0002);
    assert_eq!(w[59], 14);
}

#[test]
fn zeroed_or_error_only_record_cannot_become_a_success_packet() {
    let zero = [Sample::default(); COUNT];
    assert_eq!(packet::encode(Observation::default(), &zero, 0)[0], 0x8000_0007);
    let o = Observation { phase: 2, error: Error::ReferenceMissing as u32, ..Observation::default() };
    assert_eq!(packet::encode(o, &zero, 0)[0], 0x8000_0005);
}
