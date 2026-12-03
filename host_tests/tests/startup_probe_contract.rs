#[path="../../tests/fixtures/startup_probe/src/contract.rs"] mod native;
#[path="../../tests/qemu_mpu/src/startup_case.rs"] mod qemu;
#[test]
fn native_startup_cases_are_explicit_and_do_not_alias_existing_qemu_meanings() {
    for variant in 0..=256 {assert_eq!(native::Case::decode(variant).is_some(),(1..=10).contains(&variant));}
    for (i,name) in native::CASES.into_iter().enumerate() {
        let c=native::Case::named(name).unwrap();assert_eq!(c.0,i as u32+1);
        assert_eq!(native::Case::decode(c.0),Some(c));
        if i>0 {let q=qemu::Case::from_index(i as u8+6).unwrap();assert_eq!(q.name(),name);assert!(q.is_late());}
    }
    for bad in ["","Normal","late-irq ","normal 0","core"] {assert_eq!(native::Case::named(bad),None);}
}
#[test]
fn native_startup_rejection_reasons_and_publication_extent_are_fixed() {
    for (i,reason) in [0,1,1,1,2,3,3,4,4,5].into_iter().enumerate() {
        let c=native::Case(i as u32+1);assert_eq!(c.error(),reason);
        if i>0 {assert!(c.message().starts_with("startup state changed after preparation: "));}
    }
    assert_eq!(native::WORDS,320);
    assert_eq!(288+32,native::WORDS);
}
