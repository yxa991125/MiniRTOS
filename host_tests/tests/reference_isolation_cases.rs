#[path = "../../tests/qemu_mpu/src/reference_isolation_case.rs"]
mod plan;

#[test]
fn reference_matrix_contains_each_four_role_directed_read_and_write_once() {
    assert_eq!((plan::ROLES, plan::CASES), (4, 24));
    let mut seen = [[[false; 2]; 4]; 4];
    for index in 0..plan::CASES {
        let case = plan::Case::from_index(index).unwrap();
        assert_eq!(case.index, index);
        assert_ne!(case.source, case.target);
        assert!(!seen[case.source][case.target][usize::from(case.write)]);
        seen[case.source][case.target][usize::from(case.write)] = true;
        assert_eq!(plan::Case::parse(format!("reference-isolation {index}").as_bytes()), Some(case));
    }
    for (source, row) in seen.iter().enumerate() {
        for (target, access) in row.iter().enumerate() {
            assert_eq!(*access, [source != target; 2]);
        }
    }
    for index in [24, 40, usize::MAX] { assert_eq!(plan::Case::from_index(index), None); }
    assert_eq!(plan::DEADLINE, 2000);
}

#[test]
fn isolation_selector_rejects_legacy_matrix_and_noncanonical_inputs() {
    for input in ["", "reference-app 0", "domain-matrix 0", "reference-isolation", "reference-isolation ",
        "reference-isolation 00", "reference-isolation 01", "reference-isolation -1", "reference-isolation +1",
        "reference-isolation 24", "reference-isolation 40", "reference-isolation 999", "reference-isolation 0 ",
        "reference-isolation 0\0", "reference-isolation 0\n", "reference-isolation  1"] {
        assert_eq!(plan::Case::parse(input.as_bytes()), None, "{input:?}");
    }
}
