#[path="../../tests/qemu_mpu/src/rpc_deadline_case.rs"]
mod cases;
#[path="../../tests/qemu_mpu/src/rpc_reply_pressure_case.rs"]
mod pressure;

#[test]
fn reply_pressure_counts_accept_completions_separately(){
    let(mut replies,mut grants,mut timeouts,mut accepts,mut stale)=(0,0,0,0,0);
    for selector in 0..3{
        let p=cases::Program::wrapping(selector).unwrap();
        for pair in 0..pressure::REPEATS{
            for index in p.first..p.end{
                let c=cases::Case::new(index).unwrap();
                replies+=1;grants+=usize::from(c.success());timeouts+=usize::from(!c.success());accepts+=1;
            }
            assert_eq!(pressure::stale(pair,p.timed_out()),p.stale()*(pair as u32+1)+pair as u32);
        }
        stale+=pressure::stale(pressure::REPEATS-1,p.timed_out());
    }
    assert_eq!((pressure::REPEATS,pressure::PHASES,pressure::CYCLES),(2000,4000,160000));
    assert_eq!((replies,grants,timeouts,accepts,stale),(12000,8000,4000,12000,27997));
}

#[test]
fn reply_ids_and_payload_counts_continue_across_pairs(){
    for selector in 0..3{
        let p=cases::Program::wrapping(selector).unwrap();let mut previous=0;
        for pair in 0..pressure::REPEATS{
            for phase in 0..2{
                let id=pressure::id(pair,phase);assert_eq!(id,previous+1);previous=id;
                let index=p.first+phase;let case=cases::Case::new(index).unwrap();let mut bytes=[0;8];
                let count=(p.first+pair*2+phase+1) as u32;
                assert_eq!(cases::payload(case,count,&mut bytes),case.length());
                assert_eq!((bytes[0],bytes[1]),(0xA0+index as u8,count as u8));
            }
        }
        assert_eq!(previous,pressure::PHASES as u32);
    }
}
