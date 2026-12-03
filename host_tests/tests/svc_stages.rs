#[path = "../../src/task/svc_stage_state.rs"]
mod state;
use state::{Point::*, Record};

#[test]
fn missing_is_not_zero() {
    let mut r = Record::new();
    assert_eq!(r.delta(P1, P7), None);
    r.stamp(P1, 0);
    assert_eq!(r.delta(P1, P7), None);
    r.stamp(P7, 0);
    assert_eq!(r.delta(P1, P7), Some(0));
}
#[test]
fn wrap_and_order() {
    let mut r = Record::new();
    r.stamp(P1, u32::MAX - 10);
    r.stamp(P7, 9);
    assert_eq!(r.delta(P1, P7), Some(20));
    assert_eq!(r.delta(P7, P1), None);
}
#[test]
fn duplicate_is_rejected() {
    let mut r = Record::new();
    r.stamp(P1, 1);
    r.stamp(P1, 2);
    r.stamp(P7, 3);
    assert_eq!(r.delta(P1, P7), None);
}
#[test]
fn correlated_segments_sum_to_the_same_call_only() {
    let mut r = Record::new();
    for (p, t) in [(P1, 10), (P2, 20), (P3, 35), (P4, 50), (P5, 110),
        (P6a, 120), (P6b, 130), (P7, 200)] { r.stamp(p, t); }
    assert_eq!(r.delta(P1, P7), Some(190));
    assert_eq!(r.delta(P4, P5), Some(60));
    assert_eq!(r.delta(P5, P6a), Some(10));
}
#[test]
fn wire_layout_is_fixed_and_small() {
    assert_eq!(core::mem::size_of::<Record>(), 120);
    assert_eq!(state::CAPACITY * core::mem::size_of::<Record>() + 32, 992);
}
