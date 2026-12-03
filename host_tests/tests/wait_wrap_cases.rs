#[path="../../tests/qemu_mpu/src/wait_wrap_case.rs"]
mod cases;
use cases::Case;
#[test]
fn selectors_separate_signal_edges_and_real_scheduler_sleep(){
    for index in 0..4{let case=Case::parse(format!("wait-wrap {index}").as_bytes()).unwrap();assert_eq!(case,Case::new(index).unwrap());assert_eq!(case.sleep(),index==3);assert_eq!(case.operation(),if index==3{2}else{4});assert_eq!(case.name(),if index==3{"sleep"}else{"signal"});}
    assert!(Case::new(4).is_none());assert!(Case::new(usize::MAX).is_none());
    for input in ["wait-wrap","wait-wrap ","wait-wrap 4","wait-wrap 00","wait-wrap 01","wait-wrap +1","wait-wrap -1","wait-wrap 1 ","wait-wrap 1\0","wait-wrap 1\n","queue-wrap 1"]{assert!(Case::parse(input.as_bytes()).is_none(),"{input:?}");}
}
#[test]
fn registration_at_seed_and_new_epoch_both_preserve_twenty_tick_deadline(){
    assert_eq!(cases::WAIT_TICKS,20);
    for offset in 0..=15{let registered=cases::WRAP_SEED+offset;let deadline=registered.wrapping_add(20);assert!((4..20).contains(&deadline));for index in 0..4{for round in 0..2{let case=Case(index);assert_eq!(case.status(round),if case.sleep()||case.edge(round)==-1{0}else{8});let event=deadline.wrapping_add(case.edge(round)as u32);assert!((3..=20).contains(&event));}}}
}
#[test]
fn binary_signal_tokens_and_sleep_wakes_have_distinct_resource_counts(){
    for index in 0..4{let case=Case(index);assert_eq!(case.waits(),if index==3{0}else{2});assert_eq!(case.gives(),if index==3{0}else{6});assert_eq!(case.wakes(),if index==3{2}else{0});assert_eq!(case.timed_out(),u32::from(index==1||index==2));for round in 0..2{assert_eq!(case.edge(round),if index==3{0}else if round==0{index as i32-1}else{-1});}}
}
