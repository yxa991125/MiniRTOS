#[path = "../../tests/fixtures/timing_probe/src/contract.rs"]
mod contract;
use contract::{Case, Sample};

fn sample(elapsed: u32) -> Sample {
    Sample { tick_before: 10, tick_after: 11, timer_before: 5000, timer_after: 5000 + elapsed,
             cycles_before: 0xffff_ff00, cycles_after: 1000, sleep_before: 250, sleep_after: 3 }
}

#[test]
fn sleep_crossing_requires_hardware_sleep_evidence_and_all_sixteen_samples() {
    let mut samples = [sample(1000); 16];
    assert!(contract::valid(Case::Wfi, &samples, 0, 0, 83, 1, 1));
    for item in &mut samples { item.sleep_after = item.sleep_before; }
    assert!(!contract::valid(Case::Wfi, &samples, 0, 0, 83, 1, 1));
    assert!(!contract::valid(Case::Wfi, &[sample(1000); 15], 0, 0, 83, 1, 1));
    assert_eq!(sample(1000).words(), [10, 11, 5000, 6000, 0xffff_ff00, 1000, 250, 3]);
}

#[test]
fn sleep_gate_is_a_rejected_clock_configuration_not_a_valid_sleep_timebase() {
    let samples = [sample(20); 16];
    assert!(contract::valid(Case::SleepGate, &samples, 0, 1, 83, 1, 0));
    assert!(!contract::valid(Case::SleepGate, &samples, 0, 0, 83, 1, 0));
    assert!(!contract::valid(Case::Wfi, &samples, 0, 0, 83, 1, 1));
    assert!(!contract::valid(Case::SleepGate, &[sample(250); 16], 0, 1, 83, 1, 0));
}

#[test]
fn stopped_and_changed_prescaler_need_real_stimulus_and_shared_capture_failure() {
    let mut s = sample(0); s.tick_after = 12;
    assert!(contract::valid(Case::Stopped, &[s], 0, 1, 83, 0, 1));
    assert!(!contract::valid(Case::Stopped, &[s], 0, 0, 83, 0, 1));
    assert!(!contract::valid(Case::Stopped, &[s], 0, 1, 83, 1, 1));
    s.timer_after += 1;
    assert!(!contract::valid(Case::Stopped, &[s], 0, 1, 83, 0, 1));
    assert!(contract::valid(Case::Prescaler, &[s], 0, 1, 84, 1, 1));
    assert!(!contract::valid(Case::Prescaler, &[s], 0, 1, 83, 1, 1));
}

#[test]
fn every_wfi_sample_is_checked_without_filtering_boundary_or_corrupt_values() {
    for index in 0..16 {
        for (elapsed, tick, sleep, cycles) in [(499, 11, 3, 1000), (1501, 11, 3, 1000),
                                               (1000, 10, 3, 1000), (1000, 11, 256, 1000),
                                               (1000, 11, 3, 0xffff_ff00)] {
            let mut samples = [sample(1000); 16];
            samples[index].timer_after = 5000 + elapsed;
            samples[index].tick_after = tick;
            samples[index].sleep_after = sleep;
            samples[index].cycles_after = cycles;
            assert!(!contract::valid(Case::Wfi, &samples, 0, 0, 83, 1, 1));
        }
    }
    assert!(contract::valid(Case::Wfi, &[sample(500); 16], 0, 0, 83, 1, 1));
    assert!(contract::valid(Case::Wfi, &[sample(1500); 16], 0, 0, 83, 1, 1));
    assert!(!contract::valid(Case::Wfi, &[sample(1000); 16], 1, 0, 83, 1, 1));
}
