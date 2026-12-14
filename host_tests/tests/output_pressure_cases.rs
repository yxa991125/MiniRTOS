#[path="../../apps/app-protected-ref/src/output.rs"]
mod output;
#[path="../../tests/qemu_mpu/src/output_pressure_case.rs"]
mod plan;

#[test]
fn maximum_records_are_formatted_privately_and_match_the_full_wire_oracle(){
    let mut record=[0xCC;512];
    for (kind,last) in [(b'R',plan::EPOCHS*plan::RELIABLE),(b'D',plan::EPOCHS*plan::ATTEMPTS)]{
        for id in 1..=last{
            let bytes=output::line(&mut record,format_args!("{}",plan::Text{kind,id:id as u32})).unwrap();
            assert_eq!(bytes.len(),512);assert_eq!(plan::header(bytes),Some((kind,id as u32)));
            for (offset,&b)in bytes.iter().enumerate(){assert_eq!(b,plan::byte(kind,id as u32,offset));}
        }
    }
    assert!(output::line(&mut record,format_args!("{}x",plan::Text{kind:b'R',id:1})).is_err());
    assert_eq!((plan::CYCLES,plan::HOLD,plan::OBSERVER_MS),(160000,25,8));
}

#[test]
fn every_epoch_exercises_two_fair_bursts_without_sending_rejected_diagnostics(){
    let(mut reliable,mut diagnostic,mut max_run,mut bursts)=(0,0,0,0);
    for epoch in 0..plan::EPOCHS{
        let(mut run,mut r,mut d)=(0,0,0);
        for position in 0..plan::RECORDS{
            let(kind,id)=plan::expected(epoch,position);
            if kind==b'R'{r+=1;assert_eq!(id,epoch as u32*16+r);run+=1;max_run=max_run.max(run);}
            else{d+=1;assert_eq!(id,epoch as u32*12+d);assert!(run<=8);bursts+=usize::from(run==8);run=0;}
        }
        assert_eq!((r,d),(16,8));reliable+=r;diagnostic+=d;
    }
    assert_eq!((reliable,diagnostic,max_run,bursts),(8192,4096,8,1024));
    assert_eq!((reliable+diagnostic)*512,6291456);
    assert_eq!((plan::ATTEMPTS-plan::ACCEPTED)*plan::EPOCHS,2048);
}
