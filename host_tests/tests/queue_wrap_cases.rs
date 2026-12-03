#[path="../../tests/qemu_mpu/src/queue_wrap_case.rs"]
mod cases;
use cases::{Case,Kind};
#[test]
fn canonical_selectors_cover_four_real_operations_and_same_kind_recovery(){
    for index in 0..12{
        let case=Case::parse(format!("queue-wrap {index}").as_bytes()).unwrap();assert_eq!(case,Case::new(index).unwrap());
        assert_eq!(case.operation(),[6,7,22,20][index/3]);assert_eq!(case.edge(0),index as i32%3-1);assert_eq!(case.edge(1),-1);
        assert_eq!(case.slot(),usize::from(case.kind()==Kind::Log));assert!(!case.name().is_empty());
    }
    assert!(Case::new(12).is_none());assert!(Case::new(usize::MAX).is_none());
    for input in ["queue-wrap","queue-wrap ","queue-wrap 12","queue-wrap 00","queue-wrap 01","queue-wrap +1","queue-wrap -1","queue-wrap 1 ","queue-wrap 1\n","queue-wrap 1\0","uart-wrap 1"]{
        assert!(Case::parse(input.as_bytes()).is_none(),"{input:?}");
    }
}
#[test]
fn deadlines_status_values_and_queue_conservation_are_operation_specific(){
    assert_eq!((cases::DEPTH,cases::MAX_PAYLOAD,cases::WAIT_TICKS),(8,512,20));
    for setup in 0..=15{
        let registered=cases::WRAP_SEED+setup;let deadline=registered.wrapping_add(cases::WAIT_TICKS);assert!((1..20).contains(&deadline));
        for index in 0..12{let case=Case(index);for round in 0..2{
            assert_eq!(case.status(round),if case.success(round){0}else if case.kind()==Kind::Send{15}else{8});
            assert_eq!(case.value(round),if case.success(round)&&case.kind()!=Kind::Send{3}else{0});
            assert_eq!(case.queued_after(round),if case.kind()==Kind::Send{7+u32::from(case.success(round))}else{u32::from(!case.success(round))});
            let event=deadline.wrapping_add(case.edge(round)as u32);assert_eq!(event,deadline-1+(case.edge(round)+1)as u32);
        }}
    }
    for index in 0..12{let case=Case(index);assert_eq!(case.timed_out(),u32::from(index%3!=0));assert_eq!(case.totals(),if index<3{18-u32::from(index%3!=0)}else{2});}
}
#[test]
fn filler_order_and_recovery_payloads_cannot_alias_expired_primary(){
    for round in 0..2{for rank in 0..8{
        assert_eq!(Case::filler(round,rank),[0xF0,round as u8,rank as u8]);assert_eq!(Case::filler_tag(round,rank),0xF000+round as u32*16+rank as u32);
        for index in 0..12{assert_ne!(Case::filler_tag(round,rank),Case(index).tag(round));assert_ne!(Case::filler(round,rank),Case(index).payload(round));}
    }}
    assert_ne!(Case(0).payload(0),Case(0).payload(1));assert_ne!(Case(0).tag(0),Case(0).tag(1));
}
