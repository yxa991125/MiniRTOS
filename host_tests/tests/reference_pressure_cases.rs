#[path="../../tests/qemu_mpu/src/reference_pressure_case.rs"]
mod plan;

#[test]
fn reference_load_keeps_the_existing_joint_cadence_without_CNC_commands(){
    assert_eq!((plan::WINDOWS,plan::WINDOW,plan::DURATION,plan::HOLD,plan::PERIOD,plan::DRAIN,plan::OUTSTANDING),(10,1000,10000,400,40,2000,8));
    let(mut slots,mut held_slots,mut stats,mut echoes)=(0,0,0,0);let mut old=None;
    for tick in 0..plan::DURATION{
        if tick%plan::PERIOD!=0{continue;}slots+=1;held_slots+=usize::from(plan::held(tick));
        let mut input=[0;plan::COMMAND_BYTES];let n=plan::command((slots-1)as usize,&mut input);
        assert!(n<=192&&input[n-1]==b'\n'&&!input[..n].starts_with(b"CNC"));
        if plan::stat((slots-1)as usize){assert_eq!(&input[..n],b"STAT\n");stats+=1;}
        else{echoes+=1;let mut payload=[0;plan::PAYLOAD];plan::body((slots-1)as usize,&mut payload);assert_ne!(old,Some(payload));old=Some(payload);assert_eq!(&input[5..n-1],&payload);}
    }
    assert_eq!((slots,held_slots,stats,echoes),(250,100,63,187));assert!(!plan::held(plan::DURATION));
}

#[test]
fn reference_protocol_separates_background_diagnostics_from_reliable_replies(){
    for text in ["health: uptime=1","health_sample: known=5","health_task pid=1","diag: health x","diag: trace x","diag: task x"]{assert!(plan::health_line(text));}
    for text in ["REFLOAD_00000001","STAT wd=true","TASK pid=0","ERR line_drop","ERR unknown","unrecognized"]{assert!(!plan::health_line(text));}
    assert_eq!(plan::BAD_BYTES,193+1);assert_eq!(plan::COMMAND_BYTES,5+128+1);
}

#[test]
fn overflow_witness_has_twelve_extra_inputs_only_during_real_blocked_first_hold(){
    assert_eq!(plan::BURST_LINES,12);let mut lines=0;
    for tick in 0..plan::DURATION{
        if plan::burst_slot(tick,lines,0,true){
            assert!(tick<400&&tick%40!=0&&tick%40!=20);lines+=1;
        }
        assert!(lines<=12);
    }
    assert_eq!(lines,12);assert_eq!(lines*plan::BAD_BYTES,2328);
    for tick in 0..plan::HOLD{
        assert!(!plan::burst_slot(tick,0,1,true));assert!(!plan::burst_slot(tick,0,0,false));
        assert!(!plan::burst_slot(tick,12,0,true));
    }
    for tick in plan::HOLD..plan::DURATION{assert!(!plan::burst_slot(tick,0,0,true));}
}
