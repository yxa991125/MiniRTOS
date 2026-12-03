#[path = "../../tests/qemu_mpu/src/fault_case.rs"]
mod cases;
use cases::{Case,COUNT};
#[test]
fn canonical_fault_selectors_are_unique_and_complete() {
    let mut names=std::collections::BTreeSet::new();
    for index in 0..COUNT {
        let case=Case::from_index(index).unwrap();
        assert_eq!(case as u8,index);assert!(names.insert(case.name()));
        assert_eq!(Case::parse(format!("fault-matrix {index}").as_bytes()),Some(case));
    }
    for index in COUNT..=u8::MAX {assert_eq!(Case::from_index(index),None);}
}
#[test]
fn trusted_faults_are_only_the_explicit_kernel_deep_msp_and_bus_actors() {
    for index in 0..COUNT {assert_eq!(Case::from_index(index).unwrap().trusted(),matches!(index,2|3|6|7|8));}
}
#[test]
fn fault_selector_rejects_foreign_and_noncanonical_commands() {
    for text in [&b""[..],b"fault-matrix",b"fault-matrix ",b"fault-matrix 19",b"fault-matrix 00",
        b"fault-matrix 01",b"fault-matrix 010",b"fault-matrix 99",b"fault-matrix 255",
        b"fault-matrix -1",b"fault-matrix +1",b"fault-matrix 0 ",b"fault-matrix 0\n",
        b"fault-matrix 0\0",b"protected-startup 0",b"fault-matrix \xff"] {
        assert_eq!(Case::parse(text),None);
    }
}

#[test]
fn context_injections_change_only_the_selected_arguments() {
    let (sp,er,end)=(0x20017FE0u32,0xFFFFFFFD,0x20018000u32);
    for index in 0..COUNT {
        let case=Case::from_index(index).unwrap();
        assert_eq!(case.injected(),(10..16).contains(&index));
        if !case.injected() {assert_eq!(case.fault_arguments(sp,er,end),(sp,er));}
        else {assert!(!case.trusted());assert_eq!(case.msp_return(),None);}
    }
    assert_eq!(Case::SpWrap.fault_arguments(sp,er,end),(0xFFFFFFFC,er));
    assert!(0xFFFFFFFCu32.checked_add(32).is_none());
    assert_eq!(Case::SpUnaligned.fault_arguments(sp,er,end),(sp+1,er));
    for (case,bytes) in [(Case::BasicTail,32),(Case::FpTail,104)] {
        let (tail,supplied_er)=case.fault_arguments(sp,er,end);
        assert_eq!(tail+bytes,end+4);
        assert_eq!(tail&3,0);
        assert_eq!(supplied_er,if bytes==32 {er}else{0xFFFFFFED});
    }
    assert_eq!(Case::BadReturnBasic.fault_arguments(sp,er,end),(sp,0xFFFFFFF5));
    assert_eq!(Case::BadReturnFp.fault_arguments(sp,er,end),(sp,0xFFFFFFE5));
}

#[test]
fn pendsv_cases_are_real_execution_not_collector_argument_injections() {
    for index in 0..COUNT {
        let case=Case::from_index(index).unwrap();
        assert_eq!(case.pendsv(),matches!(index,16|17));
        if case.pendsv() {assert!(!case.trusted());assert!(!case.injected());}
    }
}

#[test]
fn published_nmi_case_keeps_authentic_protected_fault_arguments() {
    let case=Case::from_index(18).unwrap();
    assert_eq!(case,Case::NmiPublished);
    assert_eq!(case.name(),"nmi-published");
    assert!(!case.trusted() && !case.injected() && !case.pendsv());
    assert_eq!(case.fault_arguments(0x20017FE0,0xFFFFFFFD,0x20018000),(0x20017FE0,0xFFFFFFFD));
    assert_eq!(Case::parse(b"fault-matrix 18"),Some(case));
    assert_eq!(case.msp_return(),None);
}

#[test]
fn bus_and_stale_address_cases_have_distinct_nonzero_addresses_and_privileges() {
    assert!(Case::BusPrecise.trusted());
    assert!(!Case::StaleAddresses.trusted());
    assert_eq!(Case::BusPrecise.msp_return(),None);
    assert_eq!(Case::StaleAddresses.msp_return(),None);
    assert_eq!(cases::BUS_TARGET,0x60000000);
    assert_ne!(cases::STALE_MMFAR,0);
    assert_ne!(cases::STALE_BFAR,0);
    assert_ne!(cases::STALE_MMFAR,cases::STALE_BFAR);
}

#[test]
fn deep_msp_cases_cover_both_original_stack_return_modes_without_crossing_the_sentinel() {
    assert_eq!(Case::ThreadMsp.msp_return(),Some(0xFFFFFFF9));
    assert_eq!(Case::HandlerMsp.msp_return(),Some(0xFFFFFFF1));
    assert_eq!(cases::DEEP_MSP,0x2001E100);
    assert_eq!(cases::DEEP_FRAME,0x2001E0E0);
    assert!(cases::DEEP_FRAME>=0x2001E080);
    for index in 0..6 {assert_eq!(Case::from_index(index).unwrap().msp_return(),None);}
}
