#![allow(dead_code)]
#[path="../../tests/qemu_mpu/src/snapshot_context_case.rs"] mod cases;
#[path="../../src/task/domain.rs"] mod domain;
#[path="../../src/task/user_buffer.rs"] mod user_buffer;
#[path="../../src/task/syscall_abi.rs"] mod syscall_abi;
#[path="../../src/task/service_policy.rs"] mod service_policy;
#[path="../../src/task/wait.rs"] mod wait;
use cases::*;

#[test]
fn snapshot_context_selectors_are_canonical_and_cover_four_actual_frame_layouts(){
    for index in 0..4{
        let command=format!("snapshot-context {index}");let c=Case::parse(command.as_bytes()).unwrap();assert_eq!(c.0,index);
        assert_eq!((c.hardware(),c.padding(),c.control(),c.exc_return()),
            [(32,0,3,0xFFFFFFFD),(32,4,3,0xFFFFFFFD),(104,0,7,0xFFFFFFED),(104,4,7,0xFFFFFFED)][index as usize]);
    }
    for bad in ["","snapshot-context","snapshot-context 4","snapshot-context 00","snapshot-context +1","snapshot-context 1 ","snapshot-context -1","irq-context 1"]{
        assert_eq!(Case::parse(bad.as_bytes()),None);
    }
}

#[test]
fn snapshot_context_packet_matches_every_assembly_offset(){
    use core::mem::{size_of,offset_of};
    assert_eq!(size_of::<Packet>(),228);
    assert_eq!([offset_of!(Packet,context),offset_of!(Packet,index),offset_of!(Packet,floating),offset_of!(Packet,padding),
        offset_of!(Packet,selector),offset_of!(Packet,handle),offset_of!(Packet,bytes),offset_of!(Packet,field),offset_of!(Packet,argument),
        offset_of!(Packet,request),offset_of!(Packet,output),offset_of!(Packet,status),offset_of!(Packet,value),offset_of!(Packet,control),
        offset_of!(Packet,sp),offset_of!(Packet,gpr),offset_of!(Packet,fp)],
        [0,4,8,12,16,20,24,28,32,36,44,48,52,56,60,64,96]);
    for index in 0..8{assert_eq!(GPR[index],0x41000000+index as u32*0x10101);}
    assert_eq!(fp(0),0x3F100000);assert_eq!(fp(31),0x3F2F1F1F);
}

#[test]
fn snapshot_context_edges_follow_production_output_range_contract(){
    use domain::Region;
    let d=domain::F411_DOMAINS[1];let flash=Region{start:0x08000000,size:0x80000};let frame=d.stack.start+2048;
    assert_eq!(ROWS,24);assert_eq!(BYTES,[40,52,36,64,32,32]);assert_eq!(OPERATIONS,[17,25,25,26,26,29]);
    for context in 0..4{let c=Case(context);for index in 0..ROWS{
        let address=target(c,frame,index).unwrap();let len=BYTES[index/4];assert!(d.writable(address-1,len+2));
        let live=Region{start:frame,size:c.hardware()+c.padding()};
        let result=user_buffer::validate(d,flash,live,address,len,user_buffer::Access::Write,1);
        assert_eq!(result.is_ok(),index%2==0,"context={context} index={index}");
        if let Err(e)=result{assert_eq!(e.code,syscall_abi::ErrorCode::BadAddress);}
    }assert_eq!(target(c,frame,ROWS),None);}
}
