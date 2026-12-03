#[path="../../tests/qemu_mpu/src/queue_wrap_case.rs"]
mod cases;
#[path="../../tests/qemu_mpu/src/queue_pressure_case.rs"]
mod pressure;

#[test]
fn queue_pressure_conserves_four_operation_classes_and_all_boundary_pairs(){
    let(mut started,mut grants,mut timeouts,mut filled,mut consumed,mut messages,mut deferred)=(0,0,0,0,0,0,0);
    let mut edges=[0;3];
    let mut class_waits=[0;4];
    for index in 0..cases::COUNT{
        let c=cases::Case(index);
        for _ in 0..pressure::REPEATS{
            for round in 0..2{started+=1;class_waits[index/3]+=1;grants+=usize::from(c.success(round));timeouts+=usize::from(!c.success(round));edges[(c.edge(round)+1)as usize]+=1;}
            filled+=if c.kind()==cases::Kind::Send{16}else{0};
            consumed+=if c.kind()==cases::Kind::Send{c.totals()as usize-2}else{c.timed_out()as usize};
            messages+=c.totals()as usize;
            deferred+=usize::from(index%3==1);
        }
    }
    assert_eq!((pressure::REPEATS,pressure::PHASES,pressure::CYCLES),(2000,4000,160_000));
    assert_eq!((started,grants,timeouts,edges),(48000,32000,16000,[32000,8000,8000]));
    assert_eq!(class_waits,[12000;4]);
    assert!(class_waits.into_iter().all(|count|count>=10000));
    assert_eq!((filled,consumed,messages,deferred),(96000,104000,140000,8000));
    assert_eq!(cases::COUNT*(pressure::REPEATS-1),23988);
}

#[test]
fn each_pair_keeps_distinct_filler_primary_and_recovery_payloads(){
    for index in 0..cases::COUNT{
        let c=cases::Case(index);
        for round in 0..2{
            for rank in 0..cases::DEPTH{
                assert_ne!(cases::Case::filler_tag(round,rank),c.tag(round));
                assert_ne!(cases::Case::filler(round,rank),c.payload(round));
            }
        }
        assert_ne!(c.tag(0),c.tag(1));
        assert_ne!(c.payload(0),c.payload(1));
    }
}
