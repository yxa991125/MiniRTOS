#[path = "../../tests/qemu_mpu/src/rpc_deadline_case.rs"]
mod cases;
use cases::{Case, Program, TickAudit, WAIT_TICKS, WRAP_SEED};

#[test]
fn wrap_selectors_are_canonical_and_preserve_the_original_six_phases() {
    assert_eq!(Program::full(), Program { first: 0, end: 6 });
    for i in 0..3 {
        let program=Program::parse_wrap(format!("rpc-wrap {i}").as_bytes()).unwrap();
        assert_eq!(program,Program::wrapping(i).unwrap());
        assert_eq!((program.first,program.end,program.phases(),program.boundaries()),(i*2,i*2+2,2,1));
        assert_eq!(program.deferred(),usize::from(i==1));
        assert_eq!(program.timed_out(),u32::from(i!=0));
        assert_eq!(program.stale(),if i==0 {3}else{4});
        assert_eq!(Case::new(program.first).unwrap().edge(),i as i32-1);
        assert!(Case::new(program.first+1).unwrap().recovery());
    }
    assert!(Program::wrapping(3).is_none());
    assert!(Program::wrapping(usize::MAX).is_none());
    for command in ["rpc-wrap", "rpc-wrap ", "rpc-wrap 00", "rpc-wrap 3", "rpc-wrap -1", "rpc-wrap +1", "rpc-wrap 1 ", "rpc-wrap 1\n", "rpc-deadline 1", " rpc-wrap 1", "rpc-wrap 1\0"] {
        assert!(Program::parse_wrap(command.as_bytes()).is_none(),"{command:?}");
    }
    assert_eq!((Program::full().timed_out(),Program::full().stale(),Program::full().deferred()),(2,11,1));
    assert!(Case::new(cases::COUNT).is_none());
}

#[test]
fn model_checks_the_tick_observer_but_does_not_claim_cpu_execution() {
    let mut audit=TickAudit::new();
    for i in 1..=40 {audit.observe(WRAP_SEED.wrapping_add(i));}
    assert!(audit.valid);assert_eq!((audit.ticks,audit.wraps,audit.last),(40,1,29));
    let mut skipped=TickAudit::new();skipped.observe(WRAP_SEED+2);assert!(!skipped.valid);
    let mut duplicate=TickAudit::new();duplicate.observe(WRAP_SEED);assert!(!duplicate.valid);
    let mut rewind=audit;rewind.observe(WRAP_SEED);assert!(!rewind.valid);
}

#[test]
fn all_edges_and_payloads_survive_wrapped_deadline_arithmetic() {
    for index in 0..cases::COUNT {
        let case=Case::new(index).unwrap();let deadline=WRAP_SEED.wrapping_add(WAIT_TICKS);
        assert_eq!(deadline,9);assert_eq!(case.event(deadline),if case.recovery(){8}else{8+index as u32/2});
        assert_eq!(case.client_status(),if case.success(){0}else{17});
        assert_eq!(case.server_status(),if case.success(){0}else{18});
        let mut payload=[0;8];let len=cases::payload(case,index as u32+1,&mut payload);
        assert_eq!(len,if case.recovery(){4}else{8});
        assert_eq!(payload,[0xA0+index as u8,index as u8+1,0x11,0x22,0x33,0x44,0x55,0x66]);
    }
}
