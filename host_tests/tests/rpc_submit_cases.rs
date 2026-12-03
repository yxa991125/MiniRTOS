#[path = "../../tests/qemu_mpu/src/rpc_submit_case.rs"]
mod cases;
use cases::{Case,Mode};
#[test]
fn canonical_submit_selectors_do_not_alias_accept_or_wrap_cases(){
    assert_eq!(cases::COUNT,6);assert_eq!((cases::REQUEST_DEPTH,cases::REQUEST_BYTES),(2,16));
    for i in 0..6{assert_eq!(Case::parse(format!("rpc-submit {i}").as_bytes()),Case::new(i));}
    assert!(Case::new(6).is_none());assert!(Case::new(usize::MAX).is_none());
    for command in ["rpc-submit", "rpc-submit ", "rpc-submit 6", "rpc-submit 00", "rpc-submit +1", "rpc-submit -1", "rpc-submit 1 ", "rpc-submit 1\0", "rpc-accept 1"]{
        assert!(Case::parse(command.as_bytes()).is_none(),"{command:?}");
    }
}
#[test]
fn fillers_and_reserved_failed_ids_are_not_confused_with_recovery_requests(){
    for i in 0..6{
        let case=Case::new(i).unwrap();assert_eq!(case.phases(),if i>=4{1}else{2});
        assert_eq!(case.declined(),match i{1|2|4=>1,5=>2,_=>0});
        assert_eq!(case.started(),case.phases() as u32*3);assert_eq!(case.timed_out(),u32::from(matches!(i,1|2)));
        assert_eq!(case.stale(),match i{4=>4,5=>5,_=>7});assert_eq!(case.deferred(),usize::from(i==1));
        let mut ids=Vec::new();
        for round in 0..case.phases(){
            for rank in 0..2{ids.push(case.fill_id(round,rank));}
            ids.push(case.primary_id(round));
            assert_eq!(case.opcode(round),0x80+u32::from(case.recovery(round)));
            assert_eq!(case.status(round),if round==0&&matches!(i,1|2){15}else{0});
        }
        assert!(ids.windows(2).all(|w|w[0]<w[1]));
        assert_eq!(case.primary_id(0),match i{4=>4,5=>5,_=>3});
    }
}
#[test]
fn finite_edges_and_forever_35_ticks_cross_the_seed_and_recovery_keeps_20_ticks(){
    for i in 0..6{
        let case=Case::new(i).unwrap();assert!( (u32::MAX-10).wrapping_add(case.offset(0))<40);
        assert_eq!(case.finite(0),i!=3);
        if i==3{assert_eq!(case.mode(),Mode::Forever);assert!(case.offset(0)>cases::WAIT_TICKS);}
        if i==4{assert_eq!(case.mode(),Mode::Poll);}if i==5{assert_eq!(case.mode(),Mode::Zero);}
        let last=case.phases()-1;assert!(case.recovery(last));assert_eq!(case.offset(last),cases::WAIT_TICKS-1);
    }
}
