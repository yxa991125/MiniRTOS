#[path="../../tests/qemu_mpu/src/wait_wrap_case.rs"]
mod cases;
#[path="../../tests/qemu_mpu/src/wait_pressure_case.rs"]
mod pressure;

#[test]
fn signal_gives_conserve_main_grants_poll_consumption_and_binary_coalescing(){
    let(mut waits,mut grants,mut timeouts,mut gives,mut polls,mut coalesced,mut old,mut sleep)=(0,0,0,0,0,0,0,0);
    for index in 0..cases::COUNT{
        let c=cases::Case(index);
        for _ in 0..pressure::REPEATS{
            waits+=c.waits();grants+=c.waits()-c.timed_out();timeouts+=c.timed_out();
            gives+=c.gives();polls+=if c.sleep(){0}else{2};coalesced+=if c.sleep(){0}else{2+c.timed_out()as usize};
            old+=usize::from(!c.sleep());sleep+=c.wakes();
        }
    }
    assert_eq!((pressure::REPEATS,pressure::PHASES,pressure::CYCLES),(5000,10000,160000));
    assert_eq!((waits,grants,timeouts,gives,polls,coalesced,old,sleep),(30000,20000,10000,90000,30000,40000,15000,10000));
    assert_eq!(gives,grants as usize+polls+coalesced);
}

#[test]
fn deadline_repetition_does_not_inflate_sleep_into_wait_table_completions(){
    let mut signal_edges=[0;3];let(mut deferred,mut pre,mut ready,mut cross)=(0,0,0,0);
    for index in 0..cases::COUNT{
        let c=cases::Case(index);
        for pair in 0..pressure::REPEATS{
            for round in 0..2{
                if c.sleep(){pre+=1;ready+=1;}else{signal_edges[(c.edge(round)+1)as usize]+=1;}
            }
            deferred+=usize::from(index==1);cross+=usize::from(!c.sleep()&&pair!=0);
        }
    }
    assert_eq!((signal_edges,deferred,pre,ready,cross),([20000,5000,5000],5000,10000,10000,14997));
    assert_eq!((cases::Case(3).waits(),cases::Case(3).timed_out()),(0,0));
}
