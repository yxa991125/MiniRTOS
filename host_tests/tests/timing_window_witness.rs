#![allow(dead_code)]
#[path = "../../src/timing_window_witness.rs"]
mod witness;
use witness::*;

fn snap(now: u64) -> Snapshot {
    Snapshot { phase: CAPTURE, invalid: false, clock_ok: true, now, deadline: SPAN + 100 }
}
fn request(action: Action) -> Request { Request { action, nonce: [1, 2, 3, 4] } }
fn started() -> Session {
    let mut s = Session::default();
    assert_eq!(s.accept(request(Action::Start), snap(100)), Ok(1));
    s
}
fn refuse_unchanged(s: &mut Session, r: Request, v: Snapshot) {
    let old = *s;
    assert!(s.accept(r, v).is_err());
    assert_eq!(*s, old);
}
#[test]
fn exact_room_is_accepted_one_tick_less_is_not() {
    assert_eq!(Session::default().accept(request(Action::Start), snap(SPAN + 100 - LOAD_ROOM)), Ok(1));
    refuse_unchanged(&mut Session::default(), request(Action::Start), snap(SPAN + 101 - LOAD_ROOM));
}
#[test]
fn ordered_session_and_late_drain_timestamp() {
    let mut s = started();
    assert_eq!(s.accept(request(Action::End), snap(SPAN)), Ok(2));
    assert_eq!(s.accept(request(Action::Frozen), Snapshot {
        phase: FROZEN, now: SPAN + 1000, deadline: SPAN + 200, ..snap(0)
    }), Ok(3));
    refuse_unchanged(&mut s, request(Action::Frozen), Snapshot { phase: FROZEN, ..snap(SPAN + 1000) });
}
#[test]
fn reset_cannot_reuse_nonce_for_end_or_frozen() {
    for action in [Action::End, Action::Frozen] {
        refuse_unchanged(&mut Session::default(), request(action), Snapshot {
            phase: if action == Action::End { CAPTURE } else { FROZEN },
            ..snap(if action == Action::End { 1000 } else { SPAN + 1000 })
        });
    }
}
#[test]
fn duplicate_start_and_end_are_refused() {
    let mut s = started();
    refuse_unchanged(&mut s, request(Action::Start), snap(1000));
    assert_eq!(s.accept(request(Action::End), snap(1000)), Ok(2));
    refuse_unchanged(&mut s, request(Action::End), snap(1001));
}
#[test]
fn frozen_cannot_skip_end() {
    refuse_unchanged(&mut started(), request(Action::Frozen), Snapshot { phase: FROZEN, ..snap(SPAN + 1000) });
}
#[test]
fn rejects_zero_and_foreign_nonce() {
    for nonce in [[0; 4], [5; 4]] {
        refuse_unchanged(&mut started(), Request { action: Action::End, nonce }, snap(1000));
    }
}
#[test]
fn expired_capture_flag_cannot_admit_end() {
    refuse_unchanged(&mut started(), request(Action::End), snap(SPAN + 100));
    refuse_unchanged(&mut started(), request(Action::End), snap(SPAN + 101));
}
#[test]
fn failed_clock_or_window_cannot_advance() {
    for s in [Snapshot { clock_ok: false, ..snap(1000) }, Snapshot { invalid: true, ..snap(1000) }] {
        refuse_unchanged(&mut started(), request(Action::End), s);
    }
}
#[test]
fn changed_deadline_and_backwards_time_are_refused() {
    refuse_unchanged(&mut started(), request(Action::End), Snapshot { deadline: SPAN + 101, ..snap(1000) });
    let mut s = Session::default();
    assert_eq!(s.accept(request(Action::Start), snap(1000)), Ok(1));
    refuse_unchanged(&mut s, request(Action::End), snap(999));
}
#[test]
fn unknown_building_drain_or_frozen_phase_cannot_admit_end() {
    for phase in [0, 1, 3, 4, 5, u32::MAX] {
        refuse_unchanged(&mut started(), request(Action::End), Snapshot { phase, ..snap(1000) });
    }
}
#[test]
fn rejects_underflow_and_before_origin() {
    refuse_unchanged(&mut Session::default(), request(Action::Start), Snapshot { deadline: SPAN - 1, ..snap(0) });
    refuse_unchanged(&mut Session::default(), request(Action::Start), snap(99));
}
#[test]
fn full_u64_clock_and_low_word_wrap() {
    for origin in [u32::MAX as u64 - 10, u64::MAX - SPAN] {
        let mut s = Session::default();
        let v = Snapshot { now: origin, deadline: origin + SPAN, ..snap(0) };
        assert_eq!(s.accept(request(Action::Start), v), Ok(1));
        assert_eq!(s.accept(request(Action::End), Snapshot { now: origin + 20, ..v }), Ok(2));
    }
}
#[test]
fn parses_exact_nonce_words() {
    assert_eq!(Request::parse("TIMING START 00000001000000020000000300000004"), Ok(request(Action::Start)));
    assert_eq!(Request::parse("TIMING END abcdef012345678900000000ffffffff").unwrap().nonce,
        [0xabcdef01, 0x23456789, 0, u32::MAX]);
}
#[test]
fn rejects_malformed_serial_commands() {
    for text in ["TIMING", "TIMING START", "TIMING START 00000000000000000000000000000000",
        "TIMING START 123", "TIMING START ABCDEF012345678900000000FFFFFFFF",
        "TIMING START abcdef012345678900000000ffffffff extra",
        "TIMING  START abcdef012345678900000000ffffffff",
        "TIMING END abcdef012345678900000000fffffffg",
        "TIMING WAIT abcdef012345678900000000ffffffff",
        "TIMING\tSTART abcdef012345678900000000ffffffff"] {
        assert_eq!(Request::parse(text), Err(Refusal::Syntax), "{text}");
    }
}
#[test]
fn wire_width_version_flags_and_high_words() {
    let words = [1, 2, 0, 1, 9, 1, 10, 2];
    let s = Snapshot::from_words(words).unwrap();
    assert_eq!((s.now, s.deadline), ((1u64 << 32) + 9, (2u64 << 32) + 10));
    for (index, value) in [(0, 0), (0, 2), (1, 5), (2, 2), (3, 2)] {
        let mut bad = words; bad[index] = value;
        assert_eq!(Snapshot::from_words(bad), None);
    }
    assert_eq!(WIRE_BYTES, words.len() * 4);
    assert_eq!(core::mem::size_of::<Session>(), 40);
}
