#![allow(dead_code)]
#[path="../../tests/qemu_mpu/src/data_context_case.rs"] mod data_context_case;
#[path="../../tests/qemu_mpu/src/data_error_case.rs"] mod cases;
#[path="../../src/task/domain.rs"] mod domain;
#[path="../../src/task/user_buffer.rs"] mod user_buffer;
#[path="../../src/task/syscall_abi.rs"] mod syscall_abi;
#[path="../../src/task/service_policy.rs"] mod service_policy;
#[path="../../src/task/wait.rs"] mod wait;
#[path="../../src/task/message.rs"] mod message;
use cases::*;
#[test]
fn data_error_rows_classify_sizes_precedence_and_actual_wait_outcomes(){
    for i in 0..4{let s=format!("data-errors {i}");assert_eq!(data_context_case::Case::parse_kind(s.as_bytes(),true),Some(data_context_case::Case(i)));
        assert_eq!(data_context_case::Case::parse(s.as_bytes()),None);}
    for bad in ["data-errors 4","data-errors 00","data-errors +1","data-context 1","data-errors 1 "]{assert_eq!(data_context_case::Case::parse_kind(bad.as_bytes(),true),None);}
    let all=(0..ROWS).map(|i|Row::new(i).unwrap()).collect::<Vec<_>>();assert_eq!(ROWS,56);assert_eq!(Row::new(ROWS),None);
    for(status,n)in [(7,24),(14,24),(8,4),(6,4)]{assert_eq!(all.iter().filter(|r|r.status()==status).count(),n);}
    assert_eq!(all.iter().filter(|r|r.blocked()).count(),12);assert_eq!(all.iter().filter(|r|r.blocked()&&r.status()==14).count(),10);
    assert_eq!(all.iter().filter(|r|r.blocked()&&r.status()==8).count(),2);
    assert_eq!(all.iter().filter(|r|r.legal()&&r.form()<6).count(),24);
    for r in all{if r.form()==3&&r.phase()==1{assert_eq!(r.mode(),(1,2));}if r.form()==6{assert_eq!(r.phase(),0);assert_eq!(r.value(),24);}}
}
#[test]
fn data_error_requests_and_adjacent_ranges_use_production_abi(){
    let d=domain::F411_DOMAINS[1];let frame=d.stack.start+2048;let flash=domain::Region{start:0x08000000,size:0x80000};
    for context in 0..4{let c=data_context_case::Case(context);for index in 0..ROWS{let r=Row::new(index).unwrap();let address=r.target(c,frame).unwrap();
        assert!(d.writable(address-1,r.bytes()+2));let valid=user_buffer::validate(d,flash,domain::Region{start:frame,size:c.hardware()+c.padding()},address,r.bytes(),user_buffer::Access::Write,1);
        assert_eq!(valid.is_ok(),r.legal());let op=syscall_abi::operation(0x43580100|r.operation()as u32).unwrap();assert_eq!(op.request_bytes(),r.request_bytes());
        let mut words=r.request(19);words[r.field()]=address as u32;let mut b=[0u8;20];for(w,v)in words.into_iter().zip(b.chunks_exact_mut(4)){v.copy_from_slice(&w.to_le_bytes());}
        assert!(syscall_abi::Request::decode(op,&b[..r.request_bytes()]).is_ok());
        if r.form()==6{assert_eq!((r.bytes(),r.status()),if index<52{(23,14)}else{(25,6)});}
    }}
}
#[test]
fn short_recovery_definitions_preserve_the_real_message_head_until_full_retry(){
    for form in [0,1,2,4,5]{let r=Row::new(form*8).unwrap();let mut bank=message::MessageBank::<1,1,3>::new();
        bank.configure(&[message::ChannelSpec{slot:0,depth:1,max_payload:3}]).unwrap();bank.send(0,r.tag(),&r.data()).unwrap();let before=bank.stats(0).unwrap();
        let capacity=if form==4{r.bytes()-4}else if form==1||form==2{r.bytes()+8}else{r.bytes()};
        assert_eq!(bank.front(0,capacity).err(),Some(message::MessageError::Short(11)));assert_eq!(bank.stats(0).unwrap(),before);
        let view=bank.front(0,11).unwrap();assert_eq!((view.tag,view.bytes),(r.tag(),&r.data()[..]));bank.pop(0).unwrap();assert_eq!(bank.front(0,11).err(),Some(message::MessageError::Empty));
        assert_eq!(r.value(),match form{0|5=>11,1|2=>3,_=>15});
    }
}
