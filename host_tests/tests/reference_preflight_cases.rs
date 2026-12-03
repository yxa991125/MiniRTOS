#[path = "../../tests/qemu_mpu/src/reference_preflight_cases.rs"]
mod cases;

#[test]
fn reference_preflight_has_eight_unique_bounded_cases() {
    assert_eq!(cases::NAMES.len(), 8);
    let mut seen = std::collections::BTreeSet::new();
    for (index, expected) in cases::NAMES.into_iter().enumerate() {
        assert_eq!(cases::name(index), Some(expected));
        assert!(seen.insert(expected));
    }
    assert_eq!(cases::name(8), None);
    assert_eq!(cases::name(usize::MAX), None);
}
