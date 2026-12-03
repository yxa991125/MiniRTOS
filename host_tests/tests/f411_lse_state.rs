#[path = "../../src/bsp/f411_lse_state.rs"]
mod lse;

use lse::*;

fn feed(capture: &mut Capture, start: u32, step: u32, count: u32) {
    for i in 0..count {
        capture.record(16, start.wrapping_add(i.wrapping_mul(step)), 0).unwrap();
    }
}

fn conserved(s: Snapshot) -> bool {
    s.captures == 0 && s.windows == 0 && s.in_window == 0
        || u64::from(s.captures) - 1 == u64::from(s.windows) * 128 + u64::from(s.in_window) - 1
}

#[test]
fn initial_state_has_no_valid_frequency_window() {
    let s = Capture::new().snapshot();
    assert_eq!((s.captures, s.windows, s.in_window, s.error), (0, 0, 0, 0));
    assert_eq!(s.minimum_window_ticks, 0);
    assert!(conserved(s));
    assert_eq!(REFERENCE_PERIODS, 1024);
    assert_eq!(core::mem::size_of::<Capture>(), 56);
}

#[test]
fn exactly_129_events_cover_1024_periods() {
    let mut capture = Capture::new();
    feed(&mut capture, 100, 20840, 128);
    assert_eq!(capture.snapshot().windows, 0);
    assert_eq!(capture.record(16, 100 + 128 * 20840, 0), Ok(true));
    let s = capture.snapshot();
    assert_eq!((s.captures, s.windows, s.in_window), (129, 1, 1));
    assert_eq!(s.minimum_window_ticks, 128 * 20840);
    assert_eq!(s.total_ticks(), u64::from(s.minimum_window_ticks));
    assert!(conserved(s));
}

#[test]
fn adjacent_windows_share_an_endpoint_without_losing_intervals() {
    let mut capture = Capture::new();
    for i in 0..10000u32 {
        capture.record(16, i.wrapping_mul(20840), 0).unwrap();
        let s = capture.snapshot();
        assert_eq!(s.windows, i / 128);
        assert_eq!(s.in_window, i % 128 + 1);
        assert!(conserved(s));
    }
}

#[test]
fn partial_final_window_does_not_claim_extra_reference_periods() {
    let mut capture = Capture::new();
    feed(&mut capture, 500, 20800, 192);
    let s = capture.snapshot();
    assert_eq!((s.windows, s.in_window), (1, 64));
    assert_eq!(s.minimum_window_ticks, 128 * 20800);
    assert!(conserved(s));
}

#[test]
fn minimum_witness_matches_the_slowest_complete_window() {
    let mut capture = Capture::new();
    feed(&mut capture, 100, 20900, 129);
    let first = capture.snapshot();
    feed(&mut capture, first.last + 20800, 20800, 128);
    let s = capture.snapshot();
    assert_eq!((s.windows, s.minimum_window_ticks, s.maximum_window_ticks),
               (2, 128 * 20800, 128 * 20900));
    assert_eq!(s.total_ticks(), 128 * (20800 + 20900));
    assert_eq!((s.minimum_interval_ticks, s.maximum_interval_ticks), (20800, 20900));
    assert!(conserved(s));
}

#[test]
fn counter_wrap_preserves_intervals_and_complete_windows() {
    let mut capture = Capture::new();
    feed(&mut capture, u32::MAX - 10000, 20840, 257);
    let s = capture.snapshot();
    assert_eq!(s.windows, 2);
    assert_eq!(s.minimum_window_ticks, 128 * 20840);
    assert_eq!(s.minimum_interval_ticks, 20840);
    assert!(conserved(s));
}

#[test]
fn total_ticks_accumulates_across_u32_rollovers() {
    let mut capture = Capture::new();
    feed(&mut capture, u32::MAX - 10000, 20840, 300_000);
    let s = capture.snapshot();
    assert_eq!(s.total_ticks(), 299_999 * 20840u64);
    assert!(s.total_ticks_hi > 0);
    assert_eq!(core::mem::offset_of!(Snapshot, total_ticks_lo), 36);
    assert_eq!(core::mem::offset_of!(Snapshot, total_ticks_hi), 40);
    assert!(conserved(s));
}

#[test]
fn update_flag_and_pending_next_capture_are_allowed() {
    let mut capture = Capture::new();
    assert_eq!(capture.record(17, 0, 17), Ok(false));
    assert_eq!(capture.record(16, 20840, 16), Ok(false));
    assert_eq!(capture.snapshot().error, 0);
}

#[test]
fn actual_0x1010_overcapture_is_rejected_before_acknowledgement() {
    let mut capture = Capture::new();
    assert_eq!(capture.check_before(0x1010), Err(Error::StatusBefore));
    let s = capture.snapshot();
    assert_eq!((s.captures, s.rejected_before, s.rejected_after), (0, 0x1010, 0));
}

#[test]
fn all_unexpected_status_bits_are_rejected() {
    for bit in 0..32 {
        if bit == 0 || bit == 4 { continue; }
        let mut before = Capture::new();
        assert_eq!(before.record(16 | (1 << bit), 0, 0), Err(Error::StatusBefore));
        let mut after = Capture::new();
        assert_eq!(after.record(16, 0, 1 << bit), Err(Error::StatusAfter));
        assert_eq!(after.snapshot().captures, 0);
        assert_eq!(after.snapshot().rejected_after, 1 << bit);
    }
}

#[test]
fn missing_capture_flag_does_not_create_a_sample() {
    for sr in [0, 1] {
        let mut capture = Capture::new();
        assert_eq!(capture.check_before(sr), Err(Error::MissingCapture));
        assert_eq!(capture.snapshot().captures, 0);
    }
}

#[test]
fn repeated_and_reversed_counters_are_rejected() {
    for (next, expected) in [(100, Error::CounterStopped), (99, Error::IntervalTooLong)] {
        let mut capture = Capture::new();
        capture.record(16, 100, 0).unwrap();
        assert_eq!(capture.record(16, next, 0), Err(expected));
        assert_eq!((capture.snapshot().captures, capture.snapshot().last), (1, 100));
    }
}

#[test]
fn exact_interval_limit_is_rejected() {
    let mut capture = Capture::new();
    capture.record(16, 0, 0).unwrap();
    assert_eq!(capture.record(16, WINDOW_LIMIT_TICKS, 0), Err(Error::IntervalTooLong));
    assert_eq!(capture.snapshot().captures, 1);
}

#[test]
fn exact_accumulated_window_limit_is_rejected_without_partial_commit() {
    let mut capture = Capture::new();
    capture.record(16, 0, 0).unwrap();
    capture.record(16, WINDOW_LIMIT_TICKS - 1, 0).unwrap();
    let old = capture.snapshot();
    assert_eq!(capture.record(16, WINDOW_LIMIT_TICKS, 0), Err(Error::WindowTooLong));
    let s = capture.snapshot();
    assert_eq!((s.captures, s.last, s.in_window), (old.captures, old.last, old.in_window));
    assert_eq!(s.minimum_interval_ticks, old.minimum_interval_ticks);
}

#[test]
fn first_error_is_sticky_and_keeps_earlier_witnesses() {
    let mut capture = Capture::new();
    feed(&mut capture, 100, 20840, 129);
    let good = capture.snapshot();
    assert_eq!(capture.record(16, good.last + 20840, 0x1000), Err(Error::StatusAfter));
    let failed = capture.snapshot();
    assert_eq!(capture.record(16, good.last + 20840, 0), Err(Error::Stopped));
    assert_eq!(capture.check_before(0x1010), Err(Error::Stopped));
    assert_eq!(capture.snapshot(), failed);
    assert_eq!(failed.minimum_window_ticks, good.minimum_window_ticks);
    assert_eq!(failed.total_ticks(), good.total_ticks());
}

#[test]
fn only_tim5_in_the_active_window_can_mutate_reference_state() {
    for publication in [UNSTARTED, ACTIVE, CLOSING, FINALIZED, FROZEN, FAILED, u32::MAX] {
        for phase in [0, 1, 2, 3, 4, 5, u32::MAX] {
            for exception in [0, 11, 15, 54, 66, u32::MAX] {
                assert_eq!(irq_admitted(publication, phase, exception),
                    exception == 66 && ((publication == UNSTARTED && matches!(phase, 0 | 2))
                        || (publication == ACTIVE && phase <= 4) || (publication == CLOSING && phase == 4)));
                assert_eq!(arm_admitted(publication, phase, exception),
                    exception == 0 && phase == 0 && publication == UNSTARTED);
                assert_eq!(closing_admitted(publication, phase, exception),
                    exception == 15 && phase == 4 && publication == ACTIVE);
            }
        }
    }
}

#[test]
fn only_systick_after_capture_can_publish_the_stopped_record() {
    for publication in [UNSTARTED, ACTIVE, CLOSING, FINALIZED, FROZEN, FAILED, u32::MAX] {
        for phase in [0, 1, 2, 3, 4, 5, u32::MAX] {
            for exception in [0, 11, 15, 54, 66, u32::MAX] {
                assert_eq!(finish_admitted(publication, phase, exception),
                    exception == 15 && phase == 4 && publication == FINALIZED);
            }
        }
    }
}

#[test]
fn fault_between_finish_check_and_publication_cannot_be_overwritten() {
    use core::sync::atomic::{AtomicU32, Ordering};
    let publication = AtomicU32::new(FINALIZED);
    assert!(finish_admitted(publication.load(Ordering::Acquire), 4, 15));
    mark_failed(&publication, Error::StatusBefore as u32);
    assert!(!publish_frozen(&publication));
    assert_eq!(publication.load(Ordering::Acquire), FAILED | Error::StatusBefore as u32);
}

#[test]
fn repeated_fault_publications_preserve_the_first_code() {
    use core::sync::atomic::{AtomicU32, Ordering};
    let publication = AtomicU32::new(ACTIVE);
    mark_failed(&publication, Error::StatusAfter as u32);
    mark_failed(&publication, 0x100);
    assert_eq!(publication.load(Ordering::Acquire), FAILED | Error::StatusAfter as u32);
}

#[test]
fn only_active_records_publish_once_and_stop_errors_remain_failures() {
    use core::sync::atomic::{AtomicU32, Ordering};
    for initial in [UNSTARTED, ACTIVE, CLOSING, FINALIZED, FROZEN, FAILED | 2] {
        let publication = AtomicU32::new(initial);
        assert_eq!(begin_closing(&publication), initial == ACTIVE);
        assert_eq!(publication.load(Ordering::Acquire), if initial == ACTIVE { CLOSING } else { initial });
        let publication = AtomicU32::new(initial);
        assert_eq!(publish_finalized(&publication), initial == CLOSING);
        assert_eq!(publication.load(Ordering::Acquire), if initial == CLOSING { FINALIZED } else { initial });
        let publication = AtomicU32::new(initial);
        assert_eq!(publish_frozen(&publication), initial == FINALIZED);
        assert_eq!(publication.load(Ordering::Acquire), if initial == FINALIZED { FROZEN } else { initial });
    }
    let publication = AtomicU32::new(ACTIVE);
    assert!(begin_closing(&publication));
    assert!(!begin_closing(&publication));
    assert!(publish_finalized(&publication));
    assert!(!publish_finalized(&publication));
    assert!(publish_frozen(&publication));
    assert!(!publish_frozen(&publication));
    mark_failed(&publication, 0x100);
    assert_eq!(publication.load(Ordering::Acquire), FAILED | 0x100);
    assert!(!begin_closing(&publication));
    assert!(!publish_finalized(&publication));
}

