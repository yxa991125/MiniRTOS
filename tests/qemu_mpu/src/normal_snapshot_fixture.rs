//! Fixed snapshot outputs under the unchanged normal authorization graph.
use crate::{normal_snapshot_cases::{Case,COUNT,GROUPS},normal_abi_cases::ROLES,
    task::{domain::{Domain,Region},protection as gate,scheduler,syscall_abi::Reply,user_buffer},
    protected_app_config::{HEALTH,TaskIds}};
use core::cell::RefCell;
use cortex_m::interrupt::{free,Mutex};
use cortex_m_semihosting::hprintln;
struct State{steps:[usize;GROUPS],replies:[Reply;COUNT],targets:[(u32,u32);24],positive:u32,addresses:[u32;24],values:[u32;24]}
static STATE:Mutex<RefCell<State>>=Mutex::new(RefCell::new(State{steps:[0;GROUPS],replies:[Reply{status:0,value:0};COUNT],
    targets:[(0,0);24],positive:0,addresses:[0;24],values:[0;24]}));
pub enum Match{Error(Case,Option<(usize,u32)>),Positive{group:usize,offset:usize,address:usize}}
fn word(address:usize,index:usize)->u32{unsafe{((address+index*4)as *const u32).read_unaligned()}}
pub fn before(role:usize,d:Domain,frame:usize,selector:u32,handle:u32,pointer:usize,len:usize)->Option<Match>{
    if len!=8||user_buffer::validate(d,gate::flash(),Region{start:frame,size:32},pointer,len,user_buffer::Access::Read,1).is_err(){return None;}
    free(|cs|{
        let state=STATE.borrow(cs).borrow();
        for group in 0..GROUPS{
            let base=Case::for_group(group,0).unwrap();if base.role()!=role||base.selector()!=selector||base.handle()!=handle{continue;}
            let address=word(pointer,base.field())as usize;let argument=word(pointer,1-base.field());
            if let Some(c)=Case::for_group(group,state.steps[group]){
                if argument!=c.argument()||address!=c.address(d.arena.start,d.arena.size,d.guard().start,address,frame){continue;}
                if c.frame_offset().is_some(){assert!(d.writable(address,c.bytes()));}
                scheduler::normal_sample_capture();
                let target=c.frame_offset().map(|_|(c.index,address as u32));return Some(Match::Error(c,target));
            }
            for offset in 0..2{
                let index=group*2+offset;
                if state.positive&(1<<index)==0&&argument==base.valid_argument()&&address&3==offset&&d.writable(address,base.bytes()){
                    assert!(user_buffer::validate(d,gate::flash(),Region{start:frame,size:32},address,base.bytes(),user_buffer::Access::Write,1).is_ok());
                    scheduler::normal_sample_capture();return Some(Match::Positive{group,offset,address});
                }
            }
        }None
    })
}
pub fn rejected(c:Case,reply:Reply,frame:u32,target:Option<(usize,u32)>){
    assert!(scheduler::normal_samples_unchanged(None));
    free(|cs|{
        let mut state=STATE.borrow(cs).borrow_mut();assert_eq!(Case::for_group(c.group(),state.steps[c.group()]),Some(c));
        state.replies[c.index]=reply;state.steps[c.group()]+=1;
        if let Some((index,address))=target{assert_eq!(index,c.index);state.targets[c.group()*2+usize::from(c.kind()==10)]=(frame,address);}
    });
}
pub fn positive(group:usize,offset:usize,address:usize,reply:Reply){
    let c=Case::for_group(group,0).unwrap();assert_eq!((reply.status,reply.value),(0,if c.form()==4{6}else{c.bytes()as u32}));
    let mut bytes=[0u8;64];for(i,b)in bytes[..c.bytes()].iter_mut().enumerate(){*b=unsafe{((address+i)as *const u8).read_volatile()};}
    let bytes=&bytes[..c.bytes()];
    match c.form(){
        0=>assert!(crate::task::uart::UartSnapshot::decode(bytes).unwrap().ready),
        1=>{let h=crate::task::health::HealthSnapshot::decode(bytes).unwrap();assert_eq!((h.live_tasks,h.registered_heartbeats),(6,5));assert!(h.watchdog_enabled);}
        2=>{crate::task::health::decode::<9>(bytes).unwrap();}
        3=>{let t=crate::task::health::TaskInfo::decode(bytes).unwrap();assert_eq!(t.pid,0);assert!(!t.protected);}
        4=>{let ids=crate::task::health::decode::<8>(bytes).unwrap();assert_eq!(ids[0],0);assert_eq!(&ids[1..6],&crate::normal_abi_fixture::ids().as_array().map(|p|p as u32));assert_eq!(&ids[6..],&[u32::MAX;2]);}
        _=>{let sample=crate::task::stack_sample::Status::decode(bytes).unwrap();assert_eq!(sample.pid,0);assert!(sample.words_read<=32);}
    }
    assert!(scheduler::normal_samples_unchanged(if c.form()==5{Some(0)}else{None}));
    free(|cs|{let mut state=STATE.borrow(cs).borrow_mut();let index=group*2+offset;assert_eq!(state.positive&(1<<index),0);state.positive|=1<<index;state.addresses[index]=address as u32;state.values[index]=reply.value;});
}
fn warm(){
    for pid in 0..=5{
        let mut complete=false;
        for _ in 0..65{if gate::health_sample_stack(HEALTH,pid).unwrap().complete(){complete=true;break;}}
        assert!(complete,"bounded normal snapshot warmup");
    }
}
pub fn run(buffer:&mut[u8],role:usize){
    assert_eq!(buffer.as_ptr()as usize&3,0);if role==0{warm();}
    let d=crate::task::domain::F411_DOMAINS[if role==0{1}else{2}];
    for group in 0..GROUPS{
        let base=Case::for_group(group,0).unwrap();if base.role()!=role{continue;}
        for ordinal in 0..14{
            let Some(c)=Case::for_group(group,ordinal)else{break;};buffer.fill(0xCC);
            let address=if c.frame_offset().is_some(){0}else{c.address(d.arena.start,d.arena.size,d.guard().start,buffer.as_ptr()as usize,0)};
            let mut request=c.wire(address,false);
            let reply=if let Some(offset)=c.frame_offset(){
                let(status,value):(u32,u32);
                unsafe{core::arch::asm!("mov r12, sp","sub r12, r12, {offset}","str r12, [r2, {field}]","svc 1",
                    offset=in(reg)offset,field=in(reg)c.field()*4,
                    inout("r0")c.selector()=>status,inout("r1")c.handle()=>value,in("r2")request.as_mut_ptr(),in("r3")8usize,out("r12")_,options(nostack));}
                Reply{status,value}
            }else{gate::call_versioned(c.selector(),c.handle(),request.as_ptr()as usize,8)};
            assert_eq!((reply.status,reply.value),(c.status(),c.detail()));assert!(buffer.iter().all(|b|*b==0xCC));
        }
        for offset in 0..2{
            buffer.fill(0xCC);let request=base.wire(buffer.as_ptr()as usize+offset,true);
            let reply=gate::call_versioned(base.selector(),base.handle(),request.as_ptr()as usize,8);
            assert_eq!((reply.status,reply.value),(0,if base.form()==4{6}else{base.bytes()as u32}));
            assert!(buffer[..offset].iter().all(|b|*b==0xCC));assert!(buffer[offset+base.bytes()..].iter().all(|b|*b==0xCC));
        }
    }
}
pub fn assert_done(role:usize){free(|cs|{let state=STATE.borrow(cs).borrow();for group in 0..GROUPS{
    let c=Case::for_group(group,0).unwrap();if c.role()==role{assert!(Case::for_group(group,state.steps[group]).is_none());assert_eq!((state.positive>>(group*2))&3,3);}
}});}
pub fn report(){free(|cs|{
    let state=STATE.borrow(cs).borrow();assert_eq!(state.positive,0xFF_FFFF);
    for index in 0..COUNT{let c=Case::new(index).unwrap();let reply=state.replies[index];assert_eq!((reply.status,reply.value),(c.status(),c.detail()));
        hprintln!("NORMAL_SNAPSHOT_ERROR index={} group={} role={} operation={} kind={} bytes={} status={} detail={} unchanged=true samples_unchanged=true",
            index,c.group(),ROLES[c.role()],c.operation(),c.name(),c.bytes(),reply.status,reply.value);
    }
    for group in 0..GROUPS{
        let c=Case::for_group(group,0).unwrap();
        for variant in 0..2{
            let(frame,address)=state.targets[group*2+variant];assert_ne!(frame,0);let relative=if variant==0{24}else{-104};
            assert_eq!(address as i64-frame as i64,relative);
            hprintln!("NORMAL_SNAPSHOT_TARGET group={} variant={} frame={} address={} relative={} bytes={} valid=true",group,variant,frame,address,relative,c.bytes());
            let index=group*2+variant;assert_eq!(state.addresses[index]&3,variant as u32);
            hprintln!("NORMAL_SNAPSHOT_POSITIVE group={} role={} operation={} offset={} address={} bytes={} value={} tail=true decoded=true",
                group,ROLES[c.role()],c.operation(),variant,state.addresses[index],c.bytes(),state.values[index]);
        }
    }
    hprintln!("NORMAL_SNAPSHOT_SUMMARY errors=144 bad_address=132 invalid_argument=12 targets=24 positive=24 samples_preserved=true valid=true");
});}
