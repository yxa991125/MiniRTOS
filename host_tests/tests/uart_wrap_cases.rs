#[path="../../tests/qemu_mpu/src/uart_deadline_case.rs"]
mod cases;
#[path="../../tests/qemu_mpu/src/rpc_deadline_case.rs"]
mod clock;
use cases::{Case,Kind,WrapCase};
#[test]
fn twelve_canonical_selectors_preserve_all_operations_and_three_boundaries(){
    for index in 0..12{
        let case=WrapCase::parse(format!("uart-wrap {index}").as_bytes()).unwrap();assert_eq!(case,WrapCase::new(index).unwrap());
        assert_eq!(case.phase(0).unwrap().0,index);assert_eq!(case.phase(1).unwrap().0,index/3*3);assert!(case.phase(2).is_none());
        assert_eq!(case.kind(),Case::new(index).unwrap().kind());assert_eq!(case.timed_out(),u32::from(index%3!=0));
        assert!(case.phase(1).unwrap().success());
    }
    assert!(WrapCase::new(12).is_none());assert!(WrapCase::new(usize::MAX).is_none());
    for command in ["uart-wrap", "uart-wrap ", "uart-wrap 12", "uart-wrap 00", "uart-wrap 01", "uart-wrap +1", "uart-wrap -1", "uart-wrap 1 ", "uart-wrap 1\n", "uart-wrap 1\0", "uart 1"]{
        assert!(WrapCase::parse(command.as_bytes()).is_none(),"{command:?}");
    }
}
#[test]
fn exact_wire_excludes_expired_edge_and_retains_next_before_new_edge(){
    for index in 0..12{
        let case=WrapCase::new(index).unwrap();let bytes:Vec<_>=(0..case.wire_bytes()).map(|i|case.wire_byte(i)).collect();
        assert_eq!(case.checksum(),bytes.iter().map(|b|*b as u32).sum::<u32>());
        match case.kind(){
            Kind::Write=>{
                assert_eq!(bytes.len(),2056);assert!(bytes[..1024].iter().all(|b|*b==0x5A));
                assert_eq!(&bytes[1024..1028],if index%3==0{b"EDGE"}else{b"NEXT"});
                assert!(bytes[1028..2052].iter().all(|b|*b==0x5A));assert_eq!(&bytes[2052..],b"EDGE");
                assert_eq!(case.checksum(),if index%3==0{184874}else{184916});
            }
            Kind::TxReady=>{assert_eq!(bytes.len(),2048);assert!(bytes.iter().all(|b|*b==0x5A));assert_eq!(case.checksum(),184320);}
            _=>{assert!(bytes.is_empty());assert_eq!(case.checksum(),0);}
        }
    }
}
#[test]
fn configurable_tick_audit_preserves_old_rpc_seed_and_checks_uart_seed(){
    assert_eq!(clock::TickAudit::new().last,clock::WRAP_SEED);
    let mut audit=clock::TickAudit::from_seed(cases::WRAP_SEED);
    for i in 1..=50{audit.observe(cases::WRAP_SEED.wrapping_add(i));}
    assert!(audit.valid);assert_eq!((audit.ticks,audit.wraps,audit.last),(50,1,34));
    audit.observe(audit.last);assert!(!audit.valid);
    for setup in 0..=15{
        let registered=cases::WRAP_SEED+setup;let deadline=registered.wrapping_add(cases::WAIT_TICKS);assert!(deadline<20);
        for index in 0..12{let case=Case::new(index).unwrap();assert_eq!(case.event(deadline),deadline.wrapping_add(case.edge() as u32));}
    }
}
