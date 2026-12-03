#[path="../../tests/qemu_mpu/src/rpc_submit_case.rs"]
mod rpc_submit_case;
#[path="../../tests/qemu_mpu/src/rpc_submit_pressure_case.rs"]
mod pressure;

#[test]
fn primary_submits_are_not_inflated_by_filler_reply_waits(){
    let(mut submits,mut timeouts,mut filler_waits,mut declined,mut stale,mut deferred)=(0,0,0,0,0,0);
    for i in 0..6{
        let c=rpc_submit_case::Case(i);
        submits+=c.phases()*pressure::REPEATS;timeouts+=c.timed_out()as usize*pressure::REPEATS;
        filler_waits+=c.phases()*2*pressure::REPEATS;declined+=c.declined()*pressure::REPEATS;
        stale+=pressure::stale(c,pressure::REPEATS-1);deferred+=c.deferred()*pressure::REPEATS;
    }
    assert_eq!((pressure::REPEATS,pressure::CYCLES,pressure::PARKED),(1000,160000,26));
    assert_eq!((submits,timeouts,filler_waits,declined,stale,deferred),(10000,2000,20000,5000,42994,1000));
}

#[test]
fn reserved_rejected_and_consumed_ids_never_alias_next_program(){
    for i in 0..6{
        let c=rpc_submit_case::Case(i);let stride=pressure::stride(c);let mut last=0;
        for pair in 0..pressure::REPEATS{
            let base=pressure::base(c,pair);assert_eq!(base,last);
            for round in 0..c.phases(){
                let ids=[base+c.fill_id(round,0),base+c.fill_id(round,1),base+c.primary_id(round)];
                assert!(ids[0]>last&&ids[1]>ids[0]&&ids[2]>ids[1]);last=ids[2];
            }
            assert_eq!(last,stride*(pair as u32+1));
            assert_eq!(pressure::stale(c,pair),c.stale()*(pair as u32+1)+pair as u32);
        }
    }
}
