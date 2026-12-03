#![allow(dead_code)]
#[path="../../tests/qemu_mpu/src/data_context_case.rs"] mod cases;
#[path="../../src/task/domain.rs"] mod domain;
#[path="../../src/task/user_buffer.rs"] mod user_buffer;
#[path="../../src/task/syscall_abi.rs"] mod syscall_abi;
#[path="../../src/task/service_policy.rs"] mod service_policy;
#[path="../../src/task/wait.rs"] mod wait;
use cases::*;
#[test]
fn data_context_selectors_rows_and_applicable_wait_modes_are_finite(){
    for i in 0..4{let c=Case::parse(format!("data-context {i}").as_bytes()).unwrap();assert_eq!(c.0,i);
        assert_eq!((c.hardware(),c.padding(),c.control(),c.exc_return()),[(32,0,3,0xFFFFFFFD),(32,4,3,0xFFFFFFFD),(104,0,7,0xFFFFFFED),(104,4,7,0xFFFFFFED)][i as usize]);}
    for bad in ["","data-context 4","data-context 00","data-context +1","data-context 1 ","snapshot-context 1"]{assert_eq!(Case::parse(bad.as_bytes()),None);}
    let rows=(0..ROWS).map(|i|Row::new(i).unwrap()).collect::<Vec<_>>();assert_eq!(ROWS,52);
    assert_eq!(rows.iter().filter(|r|r.legal()).count(),26);assert_eq!(rows.iter().filter(|r|r.blocked()).count(),12);
    for f in 0..FORMS{assert_eq!(rows.iter().filter(|r|r.form()==f).count(),if f==6{4}else{8});}
    assert_eq!(Row::new(ROWS),None);assert_eq!(Row::new(4).unwrap().mode(),(1,100));assert_eq!(Row::new(6).unwrap().mode(),(2,0));
    assert!(rows.iter().filter(|r|r.form()==6).all(|r|r.phase()==0&&r.mode()==(0,0)));
}
#[test]
fn data_context_packet_offsets_match_the_leaf_assembly(){
    use core::mem::{size_of,offset_of};assert_eq!(size_of::<Packet>(),276);assert_eq!(offset_of!(Packet,recoveries),272);
    assert_eq!([offset_of!(Packet,context),offset_of!(Packet,index),offset_of!(Packet,floating),offset_of!(Packet,padding),offset_of!(Packet,selector),
        offset_of!(Packet,handle),offset_of!(Packet,bytes),offset_of!(Packet,field),offset_of!(Packet,request_bytes),offset_of!(Packet,request),offset_of!(Packet,output),
        offset_of!(Packet,status),offset_of!(Packet,value),offset_of!(Packet,control),offset_of!(Packet,sp),offset_of!(Packet,gpr),offset_of!(Packet,fp),offset_of!(Packet,copied)],
        [0,4,8,12,16,20,24,28,32,36,56,60,64,68,72,76,108,240]);
    for i in 0..8{assert_eq!(GPR[i],0x52000000+i as u32*0x10101);}assert_eq!(fp(31),0x3E2F1F1F);
}
#[test]
fn data_context_wire_and_all_edges_use_production_decoding_and_ranges(){
    use domain::Region;let d=domain::F411_DOMAINS[1];let frame=d.stack.start+2048;let flash=Region{start:0x08000000,size:0x80000};
    for context in 0..4{let c=Case(context);for index in 0..ROWS{let r=Row::new(index).unwrap();let address=r.target(c,frame).unwrap();
        assert!(d.writable(address-1,r.bytes()+2));let result=user_buffer::validate(d,flash,Region{start:frame,size:c.hardware()+c.padding()},address,r.bytes(),user_buffer::Access::Write,1);
        assert_eq!(result.is_ok(),r.legal());if let Err(e)=result{assert_eq!(e.code,syscall_abi::ErrorCode::BadAddress);}
        let op=syscall_abi::operation(0x43580100|r.operation()as u32).unwrap();assert_eq!(op.request_bytes(),r.request_bytes());
        let mut words=r.request(19);words[r.field()]=address as u32;let mut bytes=[0u8;20];for(w,b)in words.into_iter().zip(bytes.chunks_exact_mut(4)){b.copy_from_slice(&w.to_le_bytes());}
        assert!(syscall_abi::Request::decode(op,&bytes[..r.request_bytes()]).is_ok());
        assert_eq!(r.data(),[index as u8,0x5A,0xC3]);assert_eq!(r.value(),if !r.legal(){0}else if r.form()==6{24}else{3});
    }}
}
