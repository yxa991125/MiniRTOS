#![allow(dead_code)]
#[path = "../../src/arch/cortex_m/task_frame.rs"]
mod task_frame;
use task_frame::{Bounds, Layout};

const LOW: usize = 0x20016020;
const HIGH: usize = 0x20018000;

#[test]
fn save_and_restore_agree_for_both_exact_frame_boundaries_and_padding() {
    for (er, software, hardware) in [(0xFFFFFFFD, 40, 32), (0xFFFFFFED, 104, 104)] {
        let p = LOW + software;
        let lower = Bounds::outgoing(p, er, LOW, HIGH).unwrap();
        assert_eq!(lower.saved, LOW);
        assert_eq!(lower.xpsr, p + 28);
        assert_eq!(Bounds::restored(LOW, er, LOW, HIGH), Some(lower));
        assert!(lower.complete(0x01000000));
        assert!(lower.complete(0x01000200));
        assert!(Bounds::outgoing(p - 8, er, LOW, HIGH).is_none());
        let last = HIGH - hardware;
        let upper = Bounds::outgoing(last, er, LOW, HIGH).unwrap();
        assert!(upper.complete(0x01000000));
        assert!(!upper.complete(0x01000200));
        // Same CPU-aligned frame fits with the complete 4-byte tail explicitly reserved.
        assert!(Bounds::outgoing(last, er, LOW, HIGH + 4).unwrap().complete(0x01000200));
        assert!(Bounds::outgoing(last, er, LOW, HIGH - 1).is_none());
        assert!(Bounds::outgoing(last + 8, er, LOW, HIGH).is_none());
    }
}

#[test]
fn malformed_or_overflowing_addresses_are_rejected_without_dereferencing() {
    for er in [0xFFFFFFFD, 0xFFFFFFED] {
        for p in [0, 8, 32, usize::MAX, usize::MAX - 7] {
            assert!(Bounds::outgoing(p, er, LOW, HIGH).is_none());
        }
        for p in LOW + 104..LOW + 112 {
            if p & 7 != 0 { assert!(Bounds::outgoing(p, er, LOW, HIGH).is_none()); }
        }
        assert!(Bounds::restored(usize::MAX - 7, er, LOW, HIGH).is_none());
        assert!(Bounds::outgoing(LOW + 104, er, 0, HIGH).is_none());
        assert!(Bounds::outgoing(LOW + 104, er, HIGH, LOW).is_none());
        assert!(Bounds::outgoing(LOW + 104, er, LOW, LOW).is_none());
        assert!(Bounds::outgoing(usize::MAX - 7, er, 8, usize::MAX).is_none());
    }
    for er in [0, u32::MAX, 0xFFFFFFF9, 0xFFFFFFF1, 0xFFFFFFF5, 0xFFFFFFE5] {
        assert!(Bounds::outgoing(LOW + 104, er, LOW, HIGH).is_none());
        assert!(Bounds::restored(LOW, er, LOW, HIGH).is_none());
    }
}

#[test]
fn writable_arena_is_not_a_registered_context_stack() {
    let p = 0x20012040;
    assert!(Bounds::outgoing(p, 0xFFFFFFFD, LOW, HIGH).is_none());
    assert!(Bounds::restored(p - 40, 0xFFFFFFFD, LOW, HIGH).is_none());
    assert!(Bounds::outgoing(p, 0xFFFFFFFD, 0x20010000, HIGH).is_some());
}

#[test]
fn saved_context_policy_retains_static_protected_fp_and_privilege_checks() {
    for floating in [false, true] {
        let policy = Layout::new(true, floating);
        for control in 0..256 {
            for er in [0xFFFFFFFD, 0xFFFFFFED, 0xFFFFFFF9, 0] {
                assert_eq!(policy.accepts_protected(control, er),
                    matches!(control, 3 | 7) && er == policy.exception_return);
            }
        }
    }
}
