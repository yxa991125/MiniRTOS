#[path = "../../tests/qemu_mpu/src/rpc_accept_case.rs"]
mod cases;
use cases::{Case,Mode};

#[test]
fn only_six_canonical_accept_selectors_are_accepted() {
    assert_eq!(cases::COUNT,6);
    for i in 0..cases::COUNT {
        assert_eq!(Case::parse(format!("rpc-accept {i}").as_bytes()),Case::new(i));
    }
    assert!(Case::new(6).is_none());assert!(Case::new(usize::MAX).is_none());
    for text in ["rpc-accept", "rpc-accept ", "rpc-accept 6", "rpc-accept 00", "rpc-accept -1", "rpc-accept +1", "rpc-accept 1 ", "rpc-accept 1\n", "rpc-accept 1\0", "rpc-wrap 1"] {
        assert!(Case::parse(text.as_bytes()).is_none(),"{text:?}");
    }
}

#[test]
fn modes_keep_poll_zero_forever_and_finite_waits_distinct() {
    let modes=[Mode::Finite,Mode::Finite,Mode::Finite,Mode::Forever,Mode::Poll,Mode::Zero];
    for (i,mode) in modes.into_iter().enumerate() {
        let case=Case::new(i).unwrap();assert_eq!(case.mode(),mode);
        assert_eq!(case.phases(),if i<4{2}else{1});
        assert_eq!(case.started(),case.phases() as u32*2);
        assert_eq!(case.stale(),if i<4{3}else{1});
        assert_eq!(case.timed_out(),u32::from(matches!(i,1|2)));
        assert_eq!(case.deferred(),usize::from(i==1));
        assert_eq!(case.empty(),if i==5{3}else{2});
        for round in 0..case.phases() {
            assert_eq!(case.recovery(round),i>=4||round==1);
            assert_eq!(case.finite(round),i!=3||round==1);
            assert_eq!(case.status(round),if round==0 && matches!(i,1|2){8}else{0});
        }
    }
}

#[test]
fn every_first_blocked_accept_crosses_the_seed_without_fabricating_a_forever_deadline() {
    let seed=u32::MAX-10;
    for i in 0..6 {
        let case=Case::new(i).unwrap();assert!(seed.wrapping_add(case.offset(0))<40);
        if i<3 {assert_eq!(case.edge(0),i as i32-1);}
        if i==3 {assert_eq!(case.offset(0),35);assert!(case.offset(0)>cases::WAIT_TICKS);assert!(!case.finite(0));}
        let recovery=case.phases()-1;assert!(case.recovery(recovery));
        assert_eq!(case.offset(recovery),cases::WAIT_TICKS-1);
        assert_eq!(case.status(recovery),0);
    }
}
