#[path = "../../tests/qemu_mpu/src/startup_case.rs"]
mod startup_case;
use startup_case::{Case, COUNT};

#[test]
fn startup_selectors_cover_twelve_successes_and_fourteen_distinct_failures() {
    let mut names = std::collections::BTreeSet::new();
    let mut successes = Vec::new();
    for index in 0..COUNT {
        let case = Case::from_index(index).unwrap();
        assert_eq!(case as u8, index);
        assert!(names.insert(case.name()));
        assert_eq!(Case::parse(format!("protected-startup {index}").as_bytes()), Some(case));
        if case.failure_stage().is_none() { successes.push(index); }
    }
    assert_eq!(successes, [0, 6, 16, 17, 18, 19, 20, 21, 22, 23, 24,25]);
    for index in COUNT..=u8::MAX { assert!(Case::from_index(index).is_none()); }
}
#[test]
fn startup_failure_stages_do_not_alias_success_or_later_publication() {
    assert_eq!(Case::CoreTaken.failure_stage(), Some(1));
    assert_eq!(Case::BadClock.failure_stage(), Some(4));
    assert_eq!(Case::BadPolicy.failure_stage(), Some(11));
    assert_eq!(Case::MissingUart.failure_stage(), Some(12));
    assert_eq!(Case::MissingLed.failure_stage(), Some(12));
    for index in 7..16 {
        let case = Case::from_index(index).unwrap();
        assert!(case.is_late());
        assert_eq!(case.failure_stage(), Some(14));
    }
    for index in 0..7 { assert!(!Case::from_index(index).unwrap().is_late()); }
    for index in 16..COUNT { assert!(!Case::from_index(index).unwrap().is_late()); }
}
#[test]
fn startup_command_line_rejects_noncanonical_or_foreign_input() {
    for command in [
        &b""[..], b"protected-startup", b"protected-startup ", b"protected-startup 26",
        b"protected-startup -1", b"protected-startup 00", b"protected-startup +1",
        b"protected-startup 1 ", b"protected-startup 1\n", b"protected-startup 1\0",
        b"domain-matrix 1", b"protected-startup \xff", b"protected-startup 01", b"protected-startup 255",
    ] { assert_eq!(Case::parse(command), None, "{command:?}"); }
}
