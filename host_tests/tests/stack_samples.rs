#![allow(dead_code)]
#[path = "../../src/task/stack_sample.rs"]
mod stack_sample;
use stack_sample::*;
const CANARY: u32 = 0xA5A5_F00D;
struct Words {
    data: Vec<u32>,
    loads: usize,
}
impl ReadWords for Words {
    fn len(&self) -> usize {
        self.data.len()
    }
    fn word(&mut self, index: usize) -> u32 {
        self.loads += 1;
        self.data[index]
    }
}
fn words(n: usize) -> Words {
    Words {
        data: vec![CANARY; n],
        loads: 0,
    }
}
#[test]
fn a_step_never_reads_more_than_32_words_and_unknown_is_not_a_free_estimate() {
    let mut sample = Sample::new();
    let mut memory = words(200);
    memory.data[150] = 1;
    for expected in [32, 64, 96, 128] {
        let old = memory.loads;
        let status = sample.step(&mut memory, CANARY, 1).unwrap();
        assert_eq!(memory.loads - old, 32);
        assert_eq!(status.words_read, 32);
        assert_eq!(status.cursor, expected);
        assert!(!status.valid());
        assert_eq!(sample.free(), None);
    }
    let status = sample.step(&mut memory, CANARY, 5).unwrap();
    assert!(status.valid() && status.complete());
    assert_eq!(
        (status.free, status.words_read, status.tick, status.passes),
        (150, 23, 5, 1)
    );
}
#[test]
fn growth_detected_between_chunks_is_eventually_caught_and_never_reverses() {
    let mut sample = Sample::new();
    let mut memory = words(200);
    memory.data[160] = 1;
    for _ in 0..6 {
        sample.step(&mut memory, CANARY, 0).unwrap();
    }
    assert_eq!(sample.free(), Some(160));
    sample.step(&mut memory, CANARY, 1).unwrap();
    memory.data[5] = 2;
    while !sample.step(&mut memory, CANARY, 2).unwrap().complete() {}
    assert_eq!(sample.free(), Some(160)); // Earlier chunk is not an instantaneous snapshot.
    let status = sample.step(&mut memory, CANARY, 3).unwrap();
    assert_eq!(status.free, 5);
    assert!(status.complete());
    assert_eq!(status.words_read, 6);
    memory.data[5] = CANARY;
    memory.data[160] = CANARY;
    assert_eq!(sample.step(&mut memory, CANARY, 4).unwrap().free, 5);
}
#[test]
fn all_free_and_zero_free_have_finite_passes_and_no_out_of_range_reads() {
    for n in [1, 31, 32, 33, 128] {
        let mut sample = Sample::new();
        let mut memory = words(n);
        let mut steps = 0;
        loop {
            steps += 1;
            if sample.step(&mut memory, CANARY, 0).unwrap().complete() {
                break;
            }
        }
        assert_eq!(memory.loads, n);
        assert_eq!(steps, n.div_ceil(32));
        assert_eq!(sample.free(), Some(n));
    }
    let mut sample = Sample::new();
    let mut memory = words(40);
    memory.data[0] = 0;
    assert_eq!(sample.step(&mut memory, CANARY, 0).unwrap().words_read, 1);
    assert_eq!(sample.step(&mut memory, CANARY, 1).unwrap().words_read, 0);
    assert_eq!(sample.free(), Some(0));
}
#[test]
fn deleted_and_recreated_identity_must_reset_even_with_identical_storage_size() {
    let mut sample = Sample::new();
    let mut memory = words(40);
    memory.data[1] = 0;
    sample.step(&mut memory, CANARY, 0).unwrap();
    sample = Sample::new();
    memory.data.fill(CANARY);
    assert_eq!(sample.free(), None);
    assert!(!sample.step(&mut memory, CANARY, 1).unwrap().valid());
    assert_eq!(sample.step(&mut memory, CANARY, 2).unwrap().free, 40);
}
#[test]
fn length_change_invalidates_a_prior_pass_and_empty_memory_does_not_read() {
    let mut sample = Sample::new();
    let mut memory = words(10);
    sample.step(&mut memory, CANARY, 0).unwrap();
    memory.data.resize(100, CANARY);
    assert!(!sample.step(&mut memory, CANARY, 1).unwrap().valid());
    let old = memory.loads;
    memory.data.clear();
    assert_eq!(sample.step(&mut memory, CANARY, 2), None);
    assert_eq!(memory.loads, old);
}
#[test]
fn wire_has_explicit_flags_tick_and_load_count_without_addresses() {
    let mut sample = Sample::new();
    let mut memory = words(100);
    let partial = sample.step(&mut memory, CANARY, 0).unwrap();
    assert_eq!(Status::decode(&partial.encode()), Some(partial));
    let mut status = partial;
    for _ in 0..3 {
        status = sample.step(&mut memory, CANARY, u32::MAX).unwrap();
    }
    assert_eq!(Status::decode(&status.encode()), Some(status));
    assert_eq!(status.tick, u32::MAX);
    for (offset, value) in [(0, 8u32), (4, 0), (8, 101), (12, 101), (24, 33), (28, 8)] {
        let mut bytes = status.encode();
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        assert_eq!(Status::decode(&bytes), None);
    }
    assert_eq!(Status::decode(&status.encode()[..31]), None);
}
