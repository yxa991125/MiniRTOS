#![allow(dead_code)]
#[path = "../../src/ipc/ringbuf_core.rs"]
mod ringbuf_core;
#[path = "../../src/task/service_policy.rs"]
mod service_policy;
#[path = "../../src/task/uart.rs"]
mod uart;
#[path = "../../tests/qemu_mpu/src/uart_deadline_case.rs"]
mod uart_deadline_case;

#[test]
fn uart_deadline_cases_cover_all_four_operations_and_three_exact_edges() {
    use uart_deadline_case::{Case,Kind,COUNT,WAIT_TICKS};
    assert_eq!((COUNT,WAIT_TICKS),(12,20));
    let mut combinations=std::collections::BTreeSet::new();
    for index in 0..COUNT {
        let c=Case::new(index).unwrap();
        assert!(combinations.insert((c.name(),c.edge())));
        assert_eq!(c.event(100), (99+c.edge()+1) as u32);
        assert_eq!(c.success(),c.edge()==-1);
        assert_eq!(c.status(),if c.success(){0}else if c.kind()==Kind::Write {15}else{8});
        assert_eq!(c.io_after(),if c.tx(){960+if c.kind()==Kind::Write&&c.success(){4}else{0}}else if c.kind()==Kind::Read&&c.success(){0}else{1});
    }
    assert!(Case::new(COUNT).is_none());
}
#[test]
fn uart_deadline_edge_generation_preserves_wrapping_clock_arithmetic() {
    use uart_deadline_case::Case;
    assert_eq!(Case::new(0).unwrap().event(0),u32::MAX);
    assert_eq!(Case::new(1).unwrap().event(0),0);
    assert_eq!(Case::new(2).unwrap().event(u32::MAX),0);
}
use ringbuf_core::{ByteSink, RingBuf};

#[test]
fn uart_rewait_cases_keep_four_operations_and_timeout_semantics() {
    use uart_deadline_case::{RewaitCase,Kind,REWAIT_COUNT,WAIT_TICKS};
    assert_eq!((REWAIT_COUNT,WAIT_TICKS),(4,20));assert!(RewaitCase::new(4).is_none());
    let mut names=std::collections::BTreeSet::new();
    for index in 0..REWAIT_COUNT {
        let c=RewaitCase::new(index).unwrap();assert!(names.insert(c.name()));
        assert_eq!(c.old_status(),if c.kind()==Kind::Write{15}else{8});
        assert_eq!(c.value(),match c.kind(){Kind::Read=>1,Kind::Write=>4,_=>0});
        assert_eq!(c.tx(),matches!(c.kind(),Kind::Write|Kind::TxReady));
    }
}

#[test]
fn uart_rewait_wire_keeps_only_filler_and_new_write_not_expired_copy() {
    use uart_deadline_case::{RewaitCase,REWAIT_COUNT,REWAIT_TX_BYTES,REWAIT_CHECKSUM};
    let mut bytes=0;let mut checksum=0;
    for index in 0..REWAIT_COUNT {
        let c=RewaitCase::new(index).unwrap();
        let wire:Vec<_>=(0..c.wire_bytes()).map(|n|c.wire_byte(n)).collect();
        assert!(!wire.windows(4).any(|b|b==b"OLD!"));
        bytes+=wire.len() as u32;checksum+=wire.iter().map(|b|*b as u32).sum::<u32>();
    }
    assert_eq!((bytes,checksum),(REWAIT_TX_BYTES,REWAIT_CHECKSUM));
}
use service_policy::{MAX_SERVICE_OBJECTS, ObjectKind, PolicyBuilder};
use uart::{Bindings, Port, UartSnapshot, UartSpec};
struct Sink {
    accepted: Vec<u8>,
    limit: usize,
    calls: usize,
}
impl Sink {
    fn new(limit: usize) -> Self {
        Self {
            accepted: vec![],
            limit,
            calls: 0,
        }
    }
}
impl ByteSink for Sink {
    fn try_write(&mut self, byte: u8) -> bool {
        self.calls += 1;
        if self.accepted.len() == self.limit {
            return false;
        }
        self.accepted.push(byte);
        true
    }
}
#[test]
fn exact_record_refusal_keeps_fifo_and_all_bytes() {
    let mut ring = RingBuf::<8>::new();
    ring.push_exact(b"123456").unwrap();
    assert!(ring.push_exact(b"xyz").is_err());
    let mut bytes = [0; 8];
    assert_eq!(ring.pop_slice(&mut bytes), 6);
    assert_eq!(&bytes[..6], b"123456");
    assert!(ring.is_empty());
}
#[test]
fn exact_record_wraps_without_partial_commit() {
    let mut ring = RingBuf::<8>::new();
    ring.push_exact(b"123456").unwrap();
    assert_eq!(ring.pop_slice(&mut [0; 4]), 4);
    ring.push_exact(b"abcdef").unwrap();
    assert!(ring.push_exact(b"x").is_err());
    let mut out = [0; 8];
    assert_eq!(ring.pop_slice(&mut out), 8);
    assert_eq!(&out, b"56abcdef");
}
#[test]
fn permanently_not_ready_sink_does_not_pop_or_spin() {
    let mut ring = RingBuf::<1024>::new();
    ring.push_exact(&[7; 512]).unwrap();
    let mut sink = Sink::new(0);
    assert_eq!(ring.drain_to(&mut sink, 64), 0);
    assert_eq!(sink.calls, 1);
    assert_eq!(ring.len(), 512);
    assert_eq!(ring.pop(), Some(7));
}
#[test]
fn ready_budget_is_fixed_and_failure_keeps_first_unsent_byte() {
    let mut ring = RingBuf::<128>::new();
    let bytes: Vec<u8> = (0..128).collect();
    ring.push_exact(&bytes).unwrap();
    let mut sink = Sink::new(1000);
    assert_eq!(ring.drain_to(&mut sink, 64), 64);
    assert_eq!(sink.calls, 64);
    assert_eq!(&sink.accepted, &bytes[..64]);
    let mut blocked = Sink::new(3);
    assert_eq!(ring.drain_to(&mut blocked, 64), 3);
    assert_eq!(blocked.calls, 4);
    assert_eq!(ring.pop(), Some(67));
}
#[test]
fn zero_budget_and_empty_record_have_no_sink_side_effect() {
    let mut ring = RingBuf::<8>::new();
    ring.push_exact(&[]).unwrap();
    ring.push_exact(b"x").unwrap();
    let mut sink = Sink::new(8);
    assert_eq!(ring.drain_to(&mut sink, 0), 0);
    assert_eq!(sink.calls, 0);
    assert_eq!(ring.len(), 1);
}
#[test]
fn whole_512_byte_records_preserve_1024_byte_tx_budget() {
    let mut ring = RingBuf::<1024>::new();
    ring.push_exact(&[1; 512]).unwrap();
    ring.push_exact(&[2; 512]).unwrap();
    assert!(ring.push_exact(&[3; 1]).is_err());
    let mut sink = Sink::new(32);
    assert_eq!(ring.drain_to(&mut sink, 64), 32);
    assert!(ring.push_exact(&[3; 64]).is_err());
    assert_eq!(ring.len(), 992);
    assert_eq!(ring.drain_to(&mut Sink::new(32), 64), 32);
    ring.push_exact(&[3; 64]).unwrap();
    assert_eq!(ring.len(), 1024);
}

fn check_bulk_states<const N: usize>(exact: bool) {
    for offset in 0..N {
        for occupied in 0..=N {
            for len in 0..=N + 1 {
                let mut ring = RingBuf::<N>::new();
                let prefix = vec![0; offset];
                ring.push_exact(&prefix).unwrap();
                assert_eq!(ring.pop_slice(&mut vec![0; offset]), offset);
                let before: Vec<u8> = (0..occupied).map(|i| i as u8).collect();
                ring.push_exact(&before).unwrap();
                let input: Vec<u8> = (0..len).map(|i| 0x80 + i as u8).collect();
                let free = N - occupied;
                let accepted = if exact && len > free { 0 } else { len.min(free) };
                if exact {
                    assert_eq!(ring.push_exact(&input).is_ok(), len <= free);
                } else {
                    assert_eq!(ring.push_slice(&input), accepted);
                }
                let expected: Vec<u8> = before.into_iter().chain(input[..accepted].iter().copied()).collect();
                assert_eq!(ring.len(), expected.len());
                assert_eq!(ring.is_full(), expected.len() == N);
                let mut out = vec![0xee; N + 1];
                assert_eq!(ring.pop_slice(&mut out), expected.len());
                assert_eq!(&out[..expected.len()], &expected);
                assert!(out[expected.len()..].iter().all(|b| *b == 0xee));
                assert!(ring.is_empty());
            }
        }
    }
}

#[test]
fn bulk_partial_write_matches_all_small_ring_states() {
    check_bulk_states::<1>(false);
    check_bulk_states::<2>(false);
    check_bulk_states::<3>(false);
    check_bulk_states::<7>(false);
}

#[test]
fn bulk_exact_write_is_atomic_in_all_small_ring_states() {
    check_bulk_states::<1>(true);
    check_bulk_states::<2>(true);
    check_bulk_states::<3>(true);
    check_bulk_states::<7>(true);
}

fn check_bulk_trace<const N: usize>() {
    use std::collections::VecDeque;
    let mut ring = RingBuf::<N>::new();
    let mut model = VecDeque::<u8>::new();
    let mut seed = 0x4711_d00du32;
    for step in 0..10_000 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let len = (seed >> 8) as usize % (N.min(512) + 2);
        let input: Vec<u8> = (0..len).map(|i| (i as u8).wrapping_add(step as u8)).collect();
        match seed & 3 {
            0 => {
                let accepted = len.min(N - model.len());
                assert_eq!(ring.push_slice(&input), accepted);
                model.extend(input[..accepted].iter().copied());
            }
            1 => {
                let fits = len <= N - model.len();
                assert_eq!(ring.push_exact(&input).is_ok(), fits);
                if fits { model.extend(input); }
            }
            2 => {
                let mut out = vec![0; len];
                let count = len.min(model.len());
                assert_eq!(ring.pop_slice(&mut out), count);
                for byte in &out[..count] { assert_eq!(Some(*byte), model.pop_front()); }
            }
            _ => {
                if step % 29 == 0 {
                    ring.clear();
                    model.clear();
                } else {
                    assert_eq!(ring.pop(), model.pop_front());
                }
            }
        }
        assert_eq!(ring.len(), model.len());
        assert_eq!(ring.is_empty(), model.is_empty());
        assert_eq!(ring.is_full(), model.len() == N);
    }
    while let Some(byte) = model.pop_front() { assert_eq!(ring.pop(), Some(byte)); }
    assert_eq!(ring.pop(), None);
}

#[test]
fn bulk_mixed_operations_match_model_for_40_000_steps() {
    check_bulk_trace::<1>();
    check_bulk_trace::<3>();
    check_bulk_trace::<7>();
    check_bulk_trace::<1024>();
}

#[test]
fn zero_capacity_bulk_writes_are_bounded_and_exact_refusal_is_atomic() {
    let mut ring = RingBuf::<0>::new();
    assert_eq!(ring.push_slice(b"x"), 0);
    assert_eq!(ring.push_slice(&[]), 0);
    assert!(ring.push_exact(b"x").is_err());
    ring.push_exact(&[]).unwrap();
    assert_eq!(ring.len(), 0);
    assert!(ring.is_empty());
}

fn policy() -> service_policy::Policy<MAX_SERVICE_OBJECTS, 2> {
    let mut p = PolicyBuilder::new();
    p.define(0, ObjectKind::Uart).unwrap();
    p.define(1, ObjectKind::Uart).unwrap();
    p.define(2, ObjectKind::Clock).unwrap();
    p.finish()
}
const SPECS: [UartSpec; 2] = [
    UartSpec {
        slot: 0,
        port: Port::App,
    },
    UartSpec {
        slot: 1,
        port: Port::Cnc,
    },
];
#[test]
fn illegal_last_binding_never_publishes_first_and_can_retry() {
    let mut bindings = Bindings::new();
    let mut bad = SPECS;
    bad[1].slot = 2;
    assert!(!bindings.validate(&bad, &policy()));
    assert_eq!(bindings.get(0), None);
    assert!(bindings.validate(&SPECS, &policy()));
    bindings.install(&SPECS);
    assert_eq!(bindings.slot(Port::Cnc), Some(1));
    assert_eq!(bindings.get(0), Some(Port::App));
    assert!(!bindings.validate(&SPECS, &policy()));
}
#[test]
fn duplicate_port_slot_missing_and_out_of_range_bindings_are_rejected() {
    for specs in [
        vec![SPECS[0]],
        vec![SPECS[0], SPECS[0]],
        vec![
            SPECS[0],
            UartSpec {
                slot: 1,
                port: Port::App,
            },
        ],
        vec![
            SPECS[0],
            UartSpec {
                slot: 16,
                port: Port::Cnc,
            },
        ],
    ] {
        assert!(!Bindings::new().validate(&specs, &policy()));
    }
}
#[test]
fn snapshots_are_explicit_full_width_and_reject_invalid_flags_lengths_counts() {
    let snapshot = UartSnapshot {
        ready: true,
        rx_bytes: u32::MAX,
        tx_bytes: 0x80000000,
        rx_overflows: 1,
        tx_overflows: 2,
        rx_errors: 3,
        tx_errors: 4,
        tx_recovers: 5,
        rx_pending: 256,
        tx_pending: 1024,
    };
    let bytes = snapshot.encode();
    assert_eq!(&bytes[4..8], &[255; 4]);
    assert_eq!(UartSnapshot::decode(&bytes), Some(snapshot));
    assert!(UartSnapshot::decode(&bytes[..39]).is_none());
    for (offset, value) in [(0, 2u32), (32, 257), (36, 1025)] {
        let mut bad = bytes;
        bad[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        assert!(UartSnapshot::decode(&bad).is_none());
    }
    assert_eq!(
        (
            Port::App.write_limit(),
            Port::Cnc.write_limit(),
            uart::READ_BYTES,
            uart::DRAIN_BYTES
        ),
        (512, 192, 64, 64)
    );
}
