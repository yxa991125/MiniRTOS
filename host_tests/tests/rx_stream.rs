#[path = "../../src/ipc/rx_stream.rs"]
mod rx_stream;
use rx_stream::{Read, RxStream};
use std::collections::VecDeque;

#[test]
fn every_binary_byte_is_preserved_without_reserved_wire_values() {
    let mut stream = RxStream::<256>::new();
    for byte in 0..=255 { assert!(stream.push(byte)); }
    let mut out = [0; 256];
    assert_eq!(stream.read(&mut out), Read::Bytes(256));
    assert_eq!(out, core::array::from_fn(|i| i as u8));
    assert!(!stream.has_event());
}

#[test]
fn gap_on_empty_stream_is_visible_and_never_changes_output() {
    let mut stream = RxStream::<1>::new();
    stream.mark_gap();
    stream.mark_gap();
    assert_eq!(stream.len(), 0);
    assert!(stream.has_event());
    assert_eq!(stream.read(&mut []), Read::Bytes(0));
    assert!(stream.has_event());
    let mut out = [0xCC; 4];
    assert_eq!(stream.read(&mut out), Read::Gap);
    assert_eq!(out, [0xCC; 4]);
    assert_eq!(stream.read(&mut out), Read::Bytes(0));
}

#[test]
fn clean_prefix_then_gap_then_tail_are_separate_reads() {
    let mut stream = RxStream::<8>::new();
    for byte in b"OK\n" { assert!(stream.push(*byte)); }
    stream.mark_gap();
    for byte in b"bad\n" { assert!(stream.push(*byte)); }
    let mut out = [0xCC; 8];
    assert_eq!(stream.read(&mut out), Read::Bytes(3));
    assert_eq!(&out[..3], b"OK\n");
    assert_eq!(&out[3..], &[0xCC; 5]);
    out.fill(0xCC);
    assert_eq!(stream.read(&mut out), Read::Gap);
    assert_eq!(out, [0xCC; 8]);
    assert_eq!(stream.read(&mut out), Read::Bytes(4));
    assert_eq!(&out[..4], b"bad\n");
}

#[test]
fn overflow_preserves_a_gap_even_when_no_marker_slot_is_available() {
    let mut stream = RxStream::<2>::new();
    assert!(stream.push(b'A'));
    assert!(stream.push(b'B'));
    for _ in 0..32 { assert!(!stream.push(b'X')); }
    let mut byte = [0];
    assert_eq!(stream.read(&mut byte), Read::Bytes(1));
    assert_eq!(byte, [b'A']);
    assert!(stream.push(b'C'));
    assert_eq!(stream.read(&mut byte), Read::Bytes(1));
    assert_eq!(byte, [b'B']);
    assert_eq!(stream.read(&mut byte), Read::Gap);
    assert_eq!(stream.read(&mut byte), Read::Bytes(1));
    assert_eq!(byte, [b'C']);
}

#[test]
fn final_pending_loss_is_delivered_after_queue_drains_without_a_future_byte() {
    let mut stream = RxStream::<1>::new();
    assert!(stream.push(1));
    assert!(!stream.push(2));
    let mut out = [0xCC; 8];
    assert_eq!(stream.read(&mut out), Read::Bytes(1));
    assert_eq!(stream.read(&mut out), Read::Gap);
    assert!(!stream.has_event());
}

#[test]
fn raw_compatibility_adapter_skips_only_metadata_not_wire_bytes() {
    let mut stream = RxStream::<8>::new();
    stream.mark_gap();
    assert!(stream.push_sample(0xFF, true));
    stream.mark_gap();
    assert!(stream.push(0));
    assert_eq!(stream.pop_raw(), Some(0xFF));
    assert_eq!(stream.pop_raw(), Some(0));
    assert_eq!(stream.pop_raw(), None);
}

#[test]
fn damaged_delimiter_is_never_a_tracked_recovery_boundary() {
    let mut stream = RxStream::<8>::new();
    assert!(stream.push_sample(b'\n', true));
    assert!(stream.push(b'O'));
    assert!(stream.push(b'N'));
    assert!(stream.push(b'\n'));
    let mut out = [0xCC; 8];
    assert_eq!(stream.read(&mut out), Read::Gap);
    assert_eq!(out, [0xCC; 8]);
    assert_eq!(stream.read(&mut out), Read::Bytes(3));
    assert_eq!(&out[..3], b"ON\n");
}

#[test]
fn errored_samples_queued_before_consumer_start_keep_their_positions() {
    let mut stream = RxStream::<8>::new();
    for &byte in b"OK\n" { assert!(stream.push(byte)); }
    assert!(stream.push_sample(b'X', true));
    for &byte in b"bad\n" { assert!(stream.push(byte)); }
    let mut out = [0xCC; 8];
    assert_eq!(stream.read(&mut out), Read::Bytes(3));
    assert_eq!(&out[..3], b"OK\n");
    assert_eq!(stream.read(&mut out), Read::Gap);
    assert_eq!(stream.read(&mut out), Read::Bytes(4));
    assert_eq!(&out[..4], b"bad\n");
}

#[test]
fn clear_removes_buffered_and_pending_boundaries() {
    let mut stream = RxStream::<1>::new();
    stream.mark_gap();
    assert!(stream.push(42));
    stream.mark_gap();
    stream.clear();
    assert_eq!(stream.len(), 0);
    assert!(!stream.has_event());
    assert!(stream.push(3));
    assert_eq!(stream.read(&mut [0]), Read::Bytes(1));
}

fn model<const N: usize>() {
    let mut stream = RxStream::<N>::new();
    let mut expected = VecDeque::<Option<u8>>::new();
    let mut seed = 0xABCD1234u32;
    for _ in 0..10000 {
        seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5;
        match seed % 8 {
            0..=2 => {
                let byte = seed as u8;
                let accepted = expected.iter().filter(|event| event.is_some()).count() < N;
                assert_eq!(stream.push(byte), accepted);
                if accepted { expected.push_back(Some(byte)); }
                else if expected.back() != Some(&None) { expected.push_back(None); }
            }
            3 => {
                stream.mark_gap();
                if expected.back() != Some(&None) { expected.push_back(None); }
            }
            7 => { stream.clear(); expected.clear(); }
            _ => {
                let size = (seed >> 8) as usize % 5;
                let mut out = [0xCC; 5];
                let mut bytes = vec![];
                let mut gap = false;
                while bytes.len() < size {
                    match expected.front() {
                        None => break,
                        Some(None) => {
                            if bytes.is_empty() { expected.pop_front(); gap = true; }
                            break;
                        }
                        Some(Some(byte)) => { bytes.push(*byte); expected.pop_front(); }
                    }
                }
                assert_eq!(stream.read(&mut out[..size]), if gap { Read::Gap } else { Read::Bytes(bytes.len()) });
                assert_eq!(&out[..bytes.len()], &bytes);
                assert!(out[bytes.len()..].iter().all(|&byte| byte == 0xCC));
            }
        }
        assert_eq!(stream.len(), expected.iter().filter(|event| event.is_some()).count());
        assert_eq!(stream.has_event(), !expected.is_empty());
    }
}

#[test]
fn tiny_ring_wrap_and_loss_order_match_unbounded_event_model() {
    model::<1>(); model::<2>(); model::<7>();
}
