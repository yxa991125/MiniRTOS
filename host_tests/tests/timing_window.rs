#![allow(dead_code)]
#[path = "../../src/task/timing_window.rs"]
mod timing_window;
use timing_window::*;

#[test]
fn reference_completion_owner_is_separate_from_svc_and_blocks_freezing() {
    let w = WindowStorage::<7>::new();
    assert!(w.begin(100,100));
    assert!(w.runtime());
    assert!(w.claim(6));
    assert!(w.svc_started(101,84));
    assert!(w.claim(4));
    assert!(w.svc_result(1,0));
    assert_eq!(w.svc_sample(),Some((101,84,1)));
    w.service(200,0,0,true);
    assert_eq!(w.phase(),DRAIN);
    w.release(6);
    w.service(201,0,0,true);
    assert_eq!(w.phase(),DRAIN);
    w.release(4);
    w.service(202,0,0,true);
    assert_eq!(w.phase(),FROZEN);
    assert!(!w.failed());
    assert_eq!(core::mem::size_of_val(&w),32);
}

fn active() -> Window {
    let w = Window::new();
    assert!(w.begin(100, 100));
    assert!(w.runtime());
    w
}

#[test]
fn svc_owner_retains_full_stamp_and_encoded_result_through_drain() {
    let w=active();assert!(w.claim(6));
    assert!(w.svc_sample().is_none());
    assert!(w.svc_started(0x1234_ffff_ffff,0xfedc_ba98));
    assert!(w.svc_result(29,2));
    w.service(200,0,0,true);assert_eq!(w.phase(),DRAIN);
    assert_eq!(w.svc_sample(),Some((0x1234_ffff_ffff,0xfedc_ba98,29|(2<<8))));
    w.release(6);w.service(201,0,0,true);
    assert_eq!(w.phase(),FROZEN);assert!(!w.failed());
}

#[test]
fn unadmitted_svc_does_not_change_a_frozen_window() {
    let w=active();w.service(200,0,0,true);
    assert!(!w.svc_result(1,0));assert!(w.svc_sample().is_none());
    assert_eq!(w.phase(),FROZEN);assert!(!w.failed());
}

#[test]
fn missing_svc_capture_cannot_be_replaced_by_a_success_reply() {
    let w=active();assert!(w.claim(6));
    assert!(!w.svc_result(1,0));assert!(w.svc_sample().is_none());
    assert!(w.failed());w.release(6);w.service(150,0,0,true);
    assert_eq!(w.phase(),FROZEN);
}

#[test]
fn invalid_svc_report_or_start_without_owner_is_sticky_failure() {
    let w=active();assert!(!w.svc_started(10,84));assert!(w.failed());
    let w=active();assert!(w.claim(6));assert!(w.svc_started(10,84));
    assert!(!w.svc_result(30,0));assert!(!w.svc_result(1,3));assert!(w.failed());
}

#[test]
fn fixed_geometry_and_initial_admission() {
    assert_eq!(std::mem::size_of::<Window>(), 32);
    assert_eq!(std::mem::align_of::<Window>(), 8);
    let w = Window::new();
    assert!(!w.ready_admitted());
    assert!(!w.claim(0));
    assert!(w.begin(u64::from(u32::MAX), 10));
    assert_eq!(w.end(), u64::from(u32::MAX) + 10);
    assert!(w.ready_admitted());
    assert!(!w.claim(6));
    assert!(w.runtime());
}

#[test]
fn before_deadline_cannot_freeze_empty_banks() {
    let w = active();
    w.service(199, 0, 0, true);
    assert_eq!(w.phase(), CAPTURE);
    assert!(!w.failed());
}

#[test]
fn exact_deadline_closes_admission_and_preserves_pending() {
    let w = active();
    w.service(200, 1, 1, true);
    assert_eq!(w.phase(), DRAIN);
    assert!(!w.ready_admitted());
    assert!(!w.claim(6));
    w.service(201, 0, 1, true);
    assert_eq!(w.phase(), DRAIN);
    w.service(202, 0, 0, true);
    assert_eq!(w.phase(), FROZEN);
    assert!(!w.failed());
}

#[test]
fn each_context_owner_prevents_freeze_until_released() {
    for owner in 0..7 {
        let w = active();
        assert!(w.claim(owner));
        w.service(200, 0, 0, true);
        assert_eq!(w.phase(), DRAIN);
        w.release(owner);
        w.service(201, 0, 0, true);
        assert_eq!(w.phase(), FROZEN);
        assert!(!w.failed());
    }
}

#[test]
fn duplicate_owner_is_sticky_failure_not_a_second_sample() {
    let w = active();
    assert!(w.claim(1));
    assert!(!w.claim(1));
    assert!(w.failed());
    assert!(w.owner(1));
    w.service(101, 0, 0, true);
    assert_eq!(w.phase(), DRAIN);
    w.release(1);
    w.service(102, 0, 0, true);
    assert_eq!(w.phase(), FROZEN);
    assert!(w.failed());
}

#[test]
fn failure_can_freeze_with_pending_without_claiming_completion() {
    let w = active();
    w.fail();
    w.service(150, 3, 4, true);
    assert_eq!(w.phase(), FROZEN);
    assert!(w.failed());
    assert_eq!(w.end(), 150);
}

#[test]
fn drain_timeout_is_strictly_after_one_second() {
    let w = active();
    w.service(200, 1, 0, true);
    w.service(200 + DRAIN_US, 1, 0, true);
    assert_eq!(w.phase(), DRAIN);
    assert!(!w.failed());
    w.service(201 + DRAIN_US, 1, 0, true);
    assert_eq!(w.phase(), FROZEN);
    assert!(w.failed());
}

#[test]
fn reversed_drain_clock_is_invalid() {
    let w = active();
    w.service(200, 1, 0, true);
    w.service(199, 1, 0, true);
    assert_eq!(w.phase(), FROZEN);
    assert!(w.failed());
}

#[test]
fn broken_conservation_is_invalid() {
    let w = active();
    w.service(200, 1, 0, false);
    assert_eq!(w.phase(), FROZEN);
    assert!(w.failed());
}

#[test]
fn failure_does_not_freeze_a_still_owned_bank() {
    let w = active();
    assert!(w.claim(6));
    w.fail();
    w.service(150, 1, 1, true);
    assert_eq!(w.phase(), DRAIN);
    w.release(6);
    w.service(151, 1, 1, true);
    assert_eq!(w.phase(), FROZEN);
}

#[test]
fn frozen_results_are_not_changed_by_late_clock_failure_or_service() {
    let w = active();
    w.service(200, 0, 0, true);
    w.fail();
    w.service(0, 99, 99, false);
    assert!(!w.claim(0));
    assert_eq!(w.phase(), FROZEN);
    assert_eq!(w.end(), 200);
    assert!(!w.failed());
}

#[test]
fn duplicate_boot_cannot_replace_epoch() {
    let w = active();
    assert!(!w.begin(1000, 1000));
    assert_eq!(w.end(), 200);
    assert!(w.failed());
}

#[test]
fn runtime_without_boot_is_invalid() {
    let w = Window::new();
    assert!(!w.runtime());
    assert_eq!(w.phase(), OFF);
    assert!(w.failed());
}

#[test]
fn deadline_overflow_never_wraps_into_valid_capture() {
    let w = Window::new();
    assert!(!w.begin(u64::MAX - 1, 2));
    assert!(w.failed());
    assert_eq!(w.end(), 0);
}
