#[path = "../../src/task/rx_latency_state.rs"]
mod state;
use state::{Probe, MAGIC, WORDS};
use std::sync::atomic::Ordering;

fn words(probe: &Probe) -> [u32; WORDS] { core::array::from_fn(|index| probe.0[index].load(Ordering::Relaxed)) }

#[test]
fn startup_is_one_shot_and_invalid_frequency_does_not_claim_state() {
    let probe = Probe::new();
    assert!(!probe.begin(0));
    assert_eq!(words(&probe), [0; WORDS]);
    assert!(probe.begin(84_000_000));
    assert!(!probe.begin(84_000_000));
    assert_eq!(&words(&probe)[..5], &[MAGIC, 1, 1, 0, 84_000_000]);
    assert_eq!(core::mem::size_of::<Probe>(), 176);
}

#[test]
fn stages_and_all_thirty_operation_slots_are_independent() {
    let probe = Probe::new();
    assert!(probe.begin(84_000_000));
    for op in 0..30 { probe.record(0, op, 100, 101 + op); }
    probe.record(1, 0, 100, 110);
    probe.record(2, 0, 100, 105);
    probe.record(0, 0, 100, 102);
    let data = words(&probe);
    assert_eq!(&data[5..14], &[31, 1, 1, 30, 10, 5, 2, 10, 5]);
    assert_eq!(data[14], 2);
    for op in 1..30 { assert_eq!(data[14 + op], op as u32 + 1); }
}

#[test]
fn a_single_cycle_counter_wrap_is_handled_but_zero_or_ambiguous_delta_is_invalid() {
    let probe = Probe::new();
    assert!(probe.begin(84_000_000));
    probe.record(0, 13, u32::MAX - 10, 9);
    assert_eq!(words(&probe)[8], 20);
    for (stage, op, start, end) in [(3, 0, 1, 2), (0, 30, 1, 2), (0, 0, 1, 1), (0, 0, 0, 0x8000_0000)] {
        let before = words(&probe);
        probe.record(stage, op, start, end);
        let after = words(&probe);
        assert_eq!(after[3], 1);
        assert_eq!(&before[5..], &after[5..]);
    }
}

#[test]
fn freeze_prevents_all_later_updates_and_prestart_samples_are_ignored() {
    let probe = Probe::new();
    probe.record(0, 13, 1, 100);
    probe.freeze();
    assert_eq!(words(&probe), [0; WORDS]);
    assert!(probe.begin(84_000_000));
    probe.record(0, 13, 1, 100);
    probe.freeze();
    let before = words(&probe);
    assert_eq!(before[2], 2);
    probe.record(0, 13, 1, 1000);
    probe.record(100, 100, 0, u32::MAX);
    probe.freeze();
    assert_eq!(words(&probe), before);
}

#[test]
fn stage_count_saturates_while_max_and_last_remain_distinct() {
    let probe = Probe::new();
    assert!(probe.begin(84_000_000));
    probe.0[5].store(u32::MAX, Ordering::Relaxed);
    probe.record(0, 1, 1, 200);
    probe.record(0, 1, 1, 2);
    let data = words(&probe);
    assert_eq!(data[5], u32::MAX);
    assert_eq!((data[8], data[11], data[15]), (199, 1, 199));
}
