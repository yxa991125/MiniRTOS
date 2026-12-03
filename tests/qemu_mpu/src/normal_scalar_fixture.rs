//! Finite scalar classes; no new grants, driver injection, or synthetic ticks.
use crate::{normal_scalar_cases::{Case,Positive,COUNT},normal_abi_cases::ROLES,protected_app_config::*,health_io,
    task::{domain::{Domain,Region},diagnostics::{TraceEvent,TraceEventKind},scheduler,protection as gate,
        syscall_abi::Reply,tcb::TaskState,user_buffer},timer::systick};
use core::cell::RefCell;
use cortex_m::interrupt::{free,Mutex};
use cortex_m_semihosting::hprintln;
#[derive(Clone,Copy)]
pub enum Call{Positive{p:Positive,tick:u32,before_last:u32},Zero}
pub enum Match{Error(Case),Call(Call)}
struct State{seen:[bool;COUNT],next:[Option<Case>;5],replies:[Reply;COUNT],command:usize,tx:usize,positive:u16,values:[u32;14],
    zero:Option<(u32,u32)>,expired:Option<u32>,selected:Option<u32>,returned:Option<u32>,zero_accepted:bool,
    max:Option<(u32,u32)>,late_before:u32,late_after:u32}
static STATE:Mutex<RefCell<State>>=Mutex::new(RefCell::new(State{seen:[false;COUNT],next:[None;5],replies:[Reply{status:0,value:0};COUNT],
    command:0,tx:9,positive:0,values:[0;14],zero:None,expired:None,selected:None,returned:None,zero_accepted:false,max:None,late_before:0,late_after:0}));
fn word(address:usize,index:usize)->u32{unsafe{((address+index*4)as *const u32).read_unaligned()}}
fn readable(d:Domain,frame:usize,pointer:usize,len:usize)->bool{
    if len==0{return pointer==0;}user_buffer::validate(d,gate::flash(),Region{start:frame,size:32},pointer,len,user_buffer::Access::Read,1).is_ok()
}
pub fn prepare(){free(|cs|{let mut s=STATE.borrow(cs).borrow_mut();for role in 0..5{s.next[role]=(0..COUNT).map(|index|Case::new(index).unwrap()).find(|c|c.role()==role);}});}
pub fn before(role:usize,d:Domain,frame:usize,selector:u32,handle:u32,pointer:usize,len:usize)->Option<Match>{
    if selector&0xFFFF_FF00!=0x4358_0100||!matches!(selector&255,1|2|8|16|23|24|27|28){return None;}
    free(|cs|{let mut s=STATE.borrow(cs).borrow_mut();
        if let Some(c)=s.next[role].filter(|c|c.selector()==selector&&c.handle()==handle&&c.request_bytes()==len){
            let matches=if c.bad_request(){pointer==1}else if readable(d,frame,pointer,len){let mut words=[0;3];for(i,w)in words[..len/4].iter_mut().enumerate(){*w=word(pointer,i);}words==c.words()}else{false};
            if matches{scheduler::normal_heartbeat_capture();return Some(Match::Error(c));}
        }
        let expected=if role==0&&s.command<9{Some(s.command)}else if role==2&&s.tx<13{Some(s.tx)}else if role==0&&s.selected.is_some()&&s.positive&(1<<13)==0{Some(13)}else{None};
        if let Some(index)=expected{let p=Positive::new(index).unwrap();if p.selector()==selector&&p.handle()==handle&&p.request_bytes()==len&&readable(d,frame,pointer,len){
            let mut words=[0;3];for(i,w)in words[..len/4].iter_mut().enumerate(){*w=word(pointer,i);}if words==p.words(){
                let tick=systick::now();scheduler::normal_heartbeat_capture();let pid=scheduler::current_pid().unwrap();let before_last=scheduler::normal_heartbeat_saved(pid);
                if index==13{assert!(s.zero_accepted);assert_eq!(scheduler::normal_sleep_state(pid),(TaskState::Running,0,false,false));assert!(tick>=s.selected.unwrap());s.returned=Some(tick);}
                return Some(Match::Call(Call::Positive{p,tick,before_last}));
            }
        }}
        if role==0&&s.command==9&&selector==0x4358_0102&&handle==CLOCK.raw()&&len==4&&readable(d,frame,pointer,len){
            if word(pointer,0)==0&&s.zero.is_none(){scheduler::normal_heartbeat_capture();return Some(Match::Call(Call::Zero));}
            if word(pointer,0)==i32::MAX as u32{assert!(s.positive&(1<<13)!=0);assert!(s.returned.is_some());}
        }
        None
    })
}
pub fn rejected(c:Case,reply:Reply){assert!(scheduler::normal_heartbeats_unchanged(None));free(|cs|{let mut s=STATE.borrow(cs).borrow_mut();assert!(!s.seen[c.index]);assert_eq!(s.next[c.role()],Some(c));s.seen[c.index]=true;s.replies[c.index]=reply;
    s.next[c.role()]=(c.index+1..COUNT).map(|index|Case::new(index).unwrap()).find(|next|next.role()==c.role());
});}
pub fn after(call:Call,reply:Reply){
    match call{
        Call::Zero=>{assert_eq!((reply.status,reply.value),(0,0));assert!(scheduler::normal_heartbeats_unchanged(None));free(|cs|{let mut s=STATE.borrow(cs).borrow_mut();assert!(s.zero.is_some());assert!(!s.zero_accepted);s.zero_accepted=true;});},
        Call::Positive{p,tick,before_last}=>{
            assert_eq!(reply.status,0);if p.operation()==1{assert_eq!(reply.value,tick);}else{assert_eq!(reply.value,0);}
            let pid=scheduler::current_pid().unwrap();assert!(scheduler::normal_heartbeats_unchanged(if p.operation()==23{Some((pid,tick))}else{None}));
            if p.operation()==27{assert_eq!(health_io::normal_led(),p.index==4);assert_eq!(health_io::app_stats().0,(p.index-2)as u32);}
            if p.operation()==28{assert_eq!(health_io::app_stats().1,(p.index-5)as u32);assert_eq!(health_io::app_stats().2,p.words()[0]as u8);}
            free(|cs|{let mut s=STATE.borrow(cs).borrow_mut();assert_eq!(s.positive&(1<<p.index),0);s.positive|=1<<p.index;s.values[p.index]=reply.value;
                if p.index<9{assert_eq!(s.command,p.index);s.command+=1;}else if p.index<13{assert_eq!(s.tx,p.index);s.tx+=1;}else{assert!(tick.wrapping_sub(before_last)>0);s.late_before=before_last;s.late_after=tick;}
            });
        },
    }
}
pub fn trace(e:TraceEvent){if e.pid!=crate::normal_abi_fixture::ids().command(){return;}
    free(|cs|{let mut s=STATE.borrow(cs).borrow_mut();
        if e.kind==TraceEventKind::TaskSleep&&matches!(e.aux,0|0x7FFF_FFFF){
            let delay=if e.aux==0{1}else{i32::MAX as u32};let deadline=e.tick.wrapping_add(delay);
            assert_eq!(scheduler::normal_sleep_state(e.pid),(TaskState::Sleeping,deadline,false,true));
            if e.aux==0{assert_eq!(s.command,9);assert!(s.zero.is_none());s.zero=Some((e.tick,deadline));}
            else{assert!(s.zero_accepted);assert!(s.positive&(1<<13)!=0);assert!(s.max.is_none());s.max=Some((e.tick,deadline));}
        }
        if e.kind==TraceEventKind::TimeoutExpire&&s.zero.is_some()&&s.expired.is_none(){assert_eq!(e.tick,s.zero.unwrap().1);s.expired=Some(e.tick);}
        if e.kind==TraceEventKind::ContextSwitch&&s.expired.is_some()&&s.selected.is_none(){assert!(e.tick>=s.expired.unwrap());s.selected=Some(e.tick);}
    });
}
pub fn errors(buffer:&mut[u8],role:usize){for index in 0..COUNT{let c=Case::new(index).unwrap();if c.role()!=role{continue;}buffer.fill(0xCC);let request=c.wire();
    let reply=gate::call_versioned(c.selector(),c.handle(),if c.bad_request(){1}else{request.as_ptr()as usize},c.request_bytes());
    assert_eq!((reply.status,reply.value),(c.status(),c.detail()));assert!(buffer.iter().all(|b|*b==0xCC));
}}
fn positive(index:usize){let p=Positive::new(index).unwrap();let request=p.wire();let reply=gate::call_versioned(p.selector(),p.handle(),if p.request_bytes()==0{0}else{request.as_ptr()as usize},p.request_bytes());assert_eq!(reply.status,0);if p.operation()!=1{assert_eq!(reply.value,0);}}
pub fn command(){for i in 0..9{positive(i)}}
pub fn tx(){for i in 9..13{positive(i)}}
pub fn finish()->!{gate::clock_sleep(CLOCK,0).unwrap();gate::heartbeat_own(HEALTH).unwrap();gate::clock_sleep(CLOCK,i32::MAX as u32).unwrap();panic!("maximum sleep unexpectedly returned")}
pub fn assert_done(role:usize){free(|cs|{let s=STATE.borrow(cs).borrow();for index in 0..COUNT{if Case::new(index).unwrap().role()==role{assert!(s.seen[index]);}}
    if role==0{assert_eq!(s.command,9);assert!(s.zero_accepted&&s.returned.is_some()&&s.max.is_some());assert!(s.positive&(1<<13)!=0);}if role==2{assert_eq!(s.tx,13);}
});}
pub fn report(){
    let pid=crate::normal_abi_fixture::ids().command();free(|cs|{let s=STATE.borrow(cs).borrow();assert!(s.seen.iter().all(|b|*b));assert_eq!(s.positive,0x3FFF);
        for index in 0..COUNT{let c=Case::new(index).unwrap();let r=s.replies[index];assert_eq!((r.status,r.value),(c.status(),c.detail()));
            hprintln!("NORMAL_SCALAR_ERROR index={} group={} role={} operation={} kind={} handle={} status={} detail={} unchanged=true heartbeats_unchanged=true",index,c.group(),ROLES[c.role()],c.operation(),c.name(),c.handle(),r.status,r.value);
        }
        for index in 0..14{let p=Positive::new(index).unwrap();let w=p.words();hprintln!("NORMAL_SCALAR_POSITIVE index={} role={} operation={} argument={} mode={} ticks={} status=0 value={} verified=true",index,ROLES[p.role()],p.operation(),w[0],w[1],w[2],s.values[index]);}
        let(z,d)=s.zero.unwrap();let(m,md)=s.max.unwrap();assert_eq!(scheduler::normal_sleep_state(pid),(TaskState::Sleeping,md,false,true));
        hprintln!("NORMAL_SCALAR_SLEEP zero_registered={} zero_deadline={} zero_expired={} zero_selected={} zero_returned={} max_registered={} max_deadline={} max_member=true",z,d,s.expired.unwrap(),s.selected.unwrap(),s.returned.unwrap(),m,md);
        hprintln!("NORMAL_SCALAR_HEARTBEAT before={} after={} only_current=true advanced=true",s.late_before,s.late_after);
    });
    hprintln!("NORMAL_SCALAR_SUMMARY errors=48 invalid_handle=16 wrong_type=16 invalid_argument=10 denied=6 positives=14 zero_sleep=1 maximum_registered=1 physical_verified=false valid=true");
}
