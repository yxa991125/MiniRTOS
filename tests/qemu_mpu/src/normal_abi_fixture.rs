//! Adversarial actors with the unchanged normal Manifest, never APP acceptance.
use crate::{health_io, normal_abi_cases::{Case,RequestCase,QueueCase,COUNT,REQUEST_COUNT,QUEUE_COUNT,ROLES}, protected_app_config::*,
    task::{diagnostics::{TraceCounters,TraceEvent,TraceEventKind}, domain::{Domain,Region,F411_DOMAINS,TaskPrivilege},
        image::BootImage, protection as gate, scheduler, syscall_abi::{self as abi,Operation,Reply}, user_buffer, wait::{Wait,WaitStats}}, uart_io};
use core::cell::RefCell;
use cortex_m::interrupt::{free,Mutex};
use cortex_m_semihosting::hprintln;

#[repr(C)]
struct Actor {buffer:[u8;200]}
#[repr(C)]
struct TxActor {actor:Actor,record:[u8;524]}
static LARGE_A:[u8;512]=[0xA5;512];
static LARGE_B:[u8;512]=[0x5A;512];
struct State {
    ids:Option<TaskIds>,steps:[usize;5],replies:[[Reply;10];5],done:u32,aliases:u32,
    blocked:usize,delivered:bool,selected:bool,
    request_steps:[usize;5],request_replies:[Reply;REQUEST_COUNT],
    queue_steps:[usize;5],queue_replies:[Reply;QUEUE_COUNT],queue_positive:u32,
    inner_blocked:usize,inner_delivered:bool,inner_selected:bool,
    queue_targets:[(u32,u32);8],
}
static STATE:Mutex<RefCell<State>>=Mutex::new(RefCell::new(State {
    ids:None,steps:[0;5],replies:[[Reply {status:0,value:0};10];5],done:0,aliases:0,
    blocked:0,delivered:false,selected:false,
    request_steps:[0;5],request_replies:[Reply {status:0,value:0};REQUEST_COUNT],
    queue_steps:[0;5],queue_replies:[Reply {status:0,value:0};QUEUE_COUNT],queue_positive:0,
    inner_blocked:0,inner_delivered:false,inner_selected:false,
    queue_targets:[(0,0);8],
}));
pub(crate) fn ids()->TaskIds {free(|cs|STATE.borrow(cs).borrow().ids.unwrap())}
fn role(pid:usize)->usize {ids().as_array().iter().position(|p|*p==pid).unwrap()}
#[derive(Debug,PartialEq,Eq)]
struct Snapshot {
    trace:TraceCounters,wait:WaitStats,pending:usize,queues:[u32;7],uart:[u32;8],
    devices:(u32,u32,u8,u32,u32),drains:u32,pendsv:u32,
    io_calls:[u32;4],log:crate::task::message::ChannelStats,
}
fn snapshot()->Snapshot {
    gate::assert_deny_storage();
    let (wait,pending)=gate::probe_wait_snapshot();let app=uart_io::app_stats();
    let cnc=uart_io::kernel::stats(uart_io::UartRole::CncUart);
    let queues=gate::queue_counts();
    Snapshot {trace:scheduler::trace_counters(),wait,pending,queues,
        uart:[app.rx_bytes,app.tx_bytes,app.rx_pending as u32,app.tx_pending as u32,
            cnc.rx_bytes,cnc.tx_bytes,cnc.rx_pending as u32,cnc.tx_pending as u32],
        devices:health_io::app_stats(),drains:uart_io::drain_calls(),
        io_calls:uart_io::normal_calls(),log:crate::normal_message_model::log_stats(),
        pendsv:unsafe {(0xE000_ED04 as *const u32).read_volatile()} & (1<<28)}
}
#[derive(Clone, Copy)]
enum Rejection { Denial(Case), Request(RequestCase), Queue(QueueCase), Snapshot(crate::normal_snapshot_cases::Case), Rpc(crate::normal_rpc_cases::Case), Io(crate::normal_io_cases::Case), Scalar(crate::normal_scalar_cases::Case) }
pub struct Observation {role:usize,selector:u32,handle:u32,rejected:Option<(Rejection,Snapshot)>,positive:u32,target:Option<(usize,u32)>,rpc:Option<crate::normal_rpc_fixture::Call>,io:Option<crate::normal_io_fixture::Call>,scalar:Option<crate::normal_scalar_fixture::Call>}
fn word(sp:usize,index:usize)->u32 {unsafe {((sp as *const u32).add(index)).read_volatile()}}
fn request_word(address:usize,index:usize)->u32 {unsafe {((address as *const u8).add(index*4) as *const u32).read_unaligned()}}
fn validate_frame(sp:usize,exc:u32)->Domain {
    let Some(TaskPrivilege::Protected(domain))=scheduler::current_privilege() else {panic!("normal ABI trusted caller")};
    assert_eq!(domain.permissions,0);assert_eq!(exc,0xFFFF_FFFD);
    assert_eq!(sp&7,0);assert!(domain.stack_contains(sp,32));
    domain
}
pub fn before(sp:*mut u32,exc:u32)->Observation {
    let address=sp as usize;let domain=validate_frame(address,exc);
    let r=role(scheduler::current_pid().unwrap());let selector=word(address,0);let handle=word(address,1);
    let case=free(|cs|Case::new(r,STATE.borrow(cs).borrow().steps[r]));
    let mut rejected=case.filter(|c|c.selector()==selector && c.handle()==handle).map(|c|{
        assert_eq!(word(address,2),if c.request_bytes()==0 {0}else{1});
        assert_eq!(word(address,3),c.request_bytes() as u32);(Rejection::Denial(c),snapshot())
    });
    let request=free(|cs|RequestCase::for_role(r,STATE.borrow(cs).borrow().request_steps[r]));
    if let Some(c)=request.filter(|c| c.selector()==selector && c.handle()==handle &&
        word(address,2)==1 && word(address,3)==c.supplied_bytes() as u32) {
        assert!(rejected.is_none());rejected=Some((Rejection::Request(c),snapshot()));
    }
    let mut positive=0;let mut target=None;
    let sending=selector==Operation::QueueSend.selector();
    let packet=selector==Operation::QueueReceive.selector();
    let raw=selector==Operation::QueueReceiveBytes.selector();
    let len=if sending {20}else{16};let pointer=word(address,2) as usize;
    if rejected.is_none() && (sending || packet || raw) && word(address,3)==len as u32 &&
        user_buffer::validate(domain,gate::flash(),Region {start:address,size:32},pointer,len,user_buffer::Access::Read,1).is_ok() {
        let buffer=request_word(pointer,0) as usize;let capacity=request_word(pointer,1) as usize;
        let wait=if sending {3}else{2};
        let poll=request_word(pointer,wait)==0 && request_word(pointer,wait+1)==0;
        for group in 0..5 {
            let c=free(|cs|QueueCase::for_group(group,STATE.borrow(cs).borrow().queue_steps[group]));
            if let Some(c)=c.filter(|c|c.role()==r && c.selector()==selector && c.handle()==handle && poll &&
                capacity==c.length() && (!sending || request_word(pointer,2)==c.tag()) &&
                buffer==c.address(domain.arena.start,domain.arena.size,domain.guard().start,buffer,address)) {
                if c.local(){assert!(domain.writable(buffer,capacity));}
                if c.frame_offset().is_some() {
                    let index=if group<2 {group}else{2+(group-2)*2+usize::from(c.kind()==10)};
                    target=Some((index,buffer as u32));
                }
                rejected=Some((Rejection::Queue(c),snapshot()));break;
            }
        }
        if rejected.is_none() {
            if sending && r==0 && handle==OUT.raw() && capacity==512 {
                assert!(gate::flash().contains(buffer,512));
                positive=match request_word(pointer,2) {0x4141=>1,0x4242=>2,_=>0};
            }
            if sending && r==1 && handle==COMMANDS.raw() && capacity==192 && request_word(pointer,2)==0xC0DE {positive=4;}
            if packet && r==0 && handle==COMMANDS.raw() && capacity==200 {positive=8;}
            if raw && r==2 && handle==OUT.raw() && capacity==512 {positive=16;}
            if packet && r==2 && handle==OUT.raw() && capacity==520 {positive=32;}
        }
    }
    if rejected.is_none(){
        if let Some(found)=crate::normal_snapshot_fixture::before(r,domain,address,selector,handle,pointer,word(address,3)as usize){
            match found{
                crate::normal_snapshot_fixture::Match::Error(c,t)=>{rejected=Some((Rejection::Snapshot(c),snapshot()));target=t;}
                crate::normal_snapshot_fixture::Match::Positive{group,offset,address:buffer}=>{positive=0x100+(group*2+offset)as u32;target=Some((group*2+offset,buffer as u32));}
            }
        }
    }
    let mut rpc=None;
    if rejected.is_none(){
        if let Some(found)=crate::normal_rpc_fixture::before(r,domain,address,selector,handle,pointer,word(address,3)as usize){match found{
            crate::normal_rpc_fixture::Match::Error(c,t)=>{rejected=Some((Rejection::Rpc(c),snapshot()));target=t;},
            crate::normal_rpc_fixture::Match::Call(call)=>rpc=Some(call),
        }}
    }
    let mut io=None;
    if rejected.is_none(){if let Some(found)=crate::normal_io_fixture::before(r,domain,address,selector,handle,pointer,word(address,3)as usize){match found{
        crate::normal_io_fixture::Match::Error(c,t)=>{rejected=Some((Rejection::Io(c),snapshot()));target=t;},
        crate::normal_io_fixture::Match::Call(call)=>io=Some(call),
    }}}
    let mut scalar=None;
    if rejected.is_none(){if let Some(found)=crate::normal_scalar_fixture::before(r,domain,address,selector,handle,pointer,word(address,3)as usize){match found{
        crate::normal_scalar_fixture::Match::Error(c)=>rejected=Some((Rejection::Scalar(c),snapshot())),
        crate::normal_scalar_fixture::Match::Call(call)=>scalar=Some(call),
    }}}
    Observation {role:r,selector,handle,rejected,positive,target,rpc,io,scalar}
}
pub fn after(observed:Observation,sp:*mut u32) {
    let reply=Reply {status:word(sp as usize,0),value:word(sp as usize,1)};
    if let Some((rejected,before))=observed.rejected {
        let expected=match rejected {
            Rejection::Denial(c)=>(c.status(),0),Rejection::Request(c)=>(c.status(),c.detail()),
            Rejection::Queue(c)=>(c.status(),c.detail()),
            Rejection::Snapshot(c)=>(c.status(),c.detail()),
            Rejection::Rpc(c)=>(c.status(),c.detail()),
            Rejection::Io(c)=>(c.status(),c.detail()),
            Rejection::Scalar(c)=>(c.status(),c.detail()),
        };
        assert_eq!((reply.status,reply.value),expected);assert_eq!(snapshot(),before);
        if let Rejection::Snapshot(c)=rejected{crate::normal_snapshot_fixture::rejected(c,reply,sp as u32,observed.target);return;}
        if let Rejection::Rpc(c)=rejected{crate::normal_rpc_fixture::rejected(c,reply,sp as u32,observed.target);return;}
        if let Rejection::Io(c)=rejected{crate::normal_io_fixture::rejected(c,reply,sp as u32,observed.target);return;}
        if let Rejection::Scalar(c)=rejected{crate::normal_scalar_fixture::rejected(c,reply);return;}
        free(|cs| {let mut s=STATE.borrow(cs).borrow_mut();
            if let Some((index,buffer))=observed.target {s.queue_targets[index]=(sp as u32,buffer);}
            match rejected {
                Rejection::Denial(c)=>{s.replies[c.role][c.index]=reply;s.steps[c.role]+=1;},
                Rejection::Request(c)=>{s.request_replies[c.index]=reply;s.request_steps[c.role()]+=1;},
                Rejection::Queue(c)=>{s.queue_replies[c.index]=reply;s.queue_steps[c.group()]+=1;},
                Rejection::Snapshot(_)=>unreachable!(),
                Rejection::Rpc(_)=>unreachable!(),
                Rejection::Io(_)=>unreachable!(),
                Rejection::Scalar(_)=>unreachable!(),
            }});
        return;
    }
    if let Some(call)=observed.rpc{crate::normal_rpc_fixture::after(call,reply);return;}
    if let Some(call)=observed.io{crate::normal_io_fixture::after(call,reply);return;}
    if let Some(call)=observed.scalar{crate::normal_scalar_fixture::after(call,reply);return;}
    if observed.positive>=0x100{
        let index=(observed.positive-0x100)as usize;let(target,address)=observed.target.unwrap();assert_eq!(index,target);
        crate::normal_snapshot_fixture::positive(index/2,index%2,address as usize,reply);return;
    }
    if observed.positive!=0 {
        let value=match observed.positive {8=>192,16|32=>512,_=>0};
        assert_eq!((reply.status,reply.value),(0,value));
        free(|cs|STATE.borrow(cs).borrow_mut().queue_positive |= observed.positive);return;
    }
    if observed.selector==Operation::StackSample.selector() && reply.status==0 {
        assert_eq!(reply.value,32);assert!(observed.role==0 || observed.role==3);
        free(|cs|STATE.borrow(cs).borrow_mut().aliases |= if observed.role==0 {1}else{2});
    }
    if observed.selector==Operation::QueueReceiveBytes.selector() && observed.role==2 && observed.handle==OUT.raw() {
        assert_eq!((reply.status,reply.value),(0,3));
        free(|cs|STATE.borrow(cs).borrow_mut().aliases |= 4);
    }
    if observed.selector==Operation::ClockSleep.selector() {
        assert_eq!(reply.status,0);
        crate::normal_snapshot_fixture::assert_done(observed.role);
        crate::normal_rpc_fixture::assert_done(observed.role);
        crate::normal_io_fixture::assert_done(observed.role);
        crate::normal_scalar_fixture::assert_done(observed.role);
        free(|cs|{let mut s=STATE.borrow(cs).borrow_mut();
            assert!(Case::new(observed.role,s.steps[observed.role]).is_none());
            assert!(RequestCase::for_role(observed.role,s.request_steps[observed.role]).is_none());
            for group in 0..5 {if QueueCase::for_group(group,0).unwrap().role()==observed.role {
                assert!(QueueCase::for_group(group,s.queue_steps[group]).is_none(),
                    "unfinished queue group={} ordinal={}",group,s.queue_steps[group]);
            }}
            s.done |=1<<observed.role;});
    }
}
fn trace(e:TraceEvent) {
    crate::normal_scalar_fixture::trace(e);
    if crate::normal_io_fixture::trace(e){return;}
    if crate::normal_rpc_fixture::trace(e){return;}
    if e.pid!=ids().command(){return;}
    free(|cs|{
        let mut s=STATE.borrow(cs).borrow_mut();
        if e.kind==TraceEventKind::TaskBlock {
            let frame=cortex_m::register::psp::read() as usize;
            validate_frame(frame,0xFFFF_FFFD);
            assert_eq!(word(frame,1),COMMANDS.raw());
            if word(frame,0)==Operation::QueueReceiveBytes.selector() {
                assert_eq!(s.blocked,0);s.blocked=frame;
            } else {
                assert_eq!(word(frame,0),Operation::QueueReceive.selector());assert!(s.delivered && s.selected);
                assert_eq!(s.inner_blocked,0);s.inner_blocked=frame;
            }
        }
        if e.kind==TraceEventKind::TaskUnblock {
            if !s.delivered {
                assert!(s.blocked!=0);assert_eq!((word(s.blocked,0),word(s.blocked,1)),(0,5));
                s.delivered=true;s.aliases |=8;
            } else {
                assert!(s.inner_blocked!=0 && !s.inner_delivered);
                assert_eq!((word(s.inner_blocked,0),word(s.inner_blocked,1)),(14,200));
                s.inner_delivered=true;s.queue_positive |=64;
            }
        }
        if e.kind==TraceEventKind::ContextSwitch && s.delivered{s.selected=true;}
        if e.kind==TraceEventKind::ContextSwitch && s.inner_delivered{s.inner_selected=true;}
    });
}
#[inline(never)]
pub fn register() {
    let images=unsafe {[
        BootImage::zeroed::<Actor>(F411_DOMAINS[1],1,command).unwrap(),
        BootImage::zeroed::<Actor>(F411_DOMAINS[3],2,rx).unwrap(),
        BootImage::zeroed::<TxActor>(F411_DOMAINS[4],3,tx).unwrap(),
        BootImage::zeroed::<Actor>(F411_DOMAINS[2],4,health).unwrap(),
        BootImage::zeroed::<Actor>(F411_DOMAINS[0],5,sender).unwrap(),
    ]};
    assert!(images.iter().all(|i|i.domain.permissions==0));
    let pids=scheduler::preview_boot_images(&images).unwrap();let ids=TaskIds::new(pids).unwrap();
    let m=Manifest::new(ids);let policy=m.policy().unwrap();
    for slot in 0..12 {assert!(policy.kind_at(slot).is_some());}
    assert!((0..12).all(|slot|policy.kind_at(slot)!=Some(crate::task::service_policy::ObjectKind::Signal)));
    gate::create_boot_system_with_health(&images,&pids,policy,&CHANNELS,&m.rpcs,&UARTS,Some(m.health)).unwrap();
    free(|cs|STATE.borrow(cs).borrow_mut().ids=Some(ids));scheduler::set_trace_hook(Some(trace));
}
fn reject(state:&mut Actor,r:usize,index:usize) {
    assert!(gate::is_unprivileged_thread());let case=Case::new(r,index).unwrap();state.buffer.fill(0xCC);
    let reply=gate::call_versioned(case.selector(),case.handle(),if case.request_bytes()==0 {0}else{1},case.request_bytes());
    assert_eq!((reply.status,reply.value),(case.status(),0));
    assert!(state.buffer.iter().all(|b|*b==0xCC));
}
fn rejects(state:&mut Actor,r:usize){for i in 0..8 {reject(state,r,i)}}
fn request_errors(state:&mut Actor,r:usize) {
    for ordinal in 0..REQUEST_COUNT {
        let Some(c)=RequestCase::for_role(r,ordinal) else {break};
        assert!(gate::is_unprivileged_thread());state.buffer.fill(0xCC);
        let reply=gate::call_versioned(c.selector(),c.handle(),1,c.supplied_bytes());
        assert_eq!((reply.status,reply.value),(c.status(),c.detail()));
        assert!(state.buffer.iter().all(|b|*b==0xCC));
    }
}
fn queue_errors(buffer:&mut [u8],group:usize,first:usize,last:usize) {
    let domain=F411_DOMAINS[[1,3,1,4,4][group]];
    for ordinal in first..last {
        let c=QueueCase::for_group(group,ordinal).unwrap();buffer.fill(0xCC);
        let address=if c.frame_offset().is_some(){0}else{
            c.address(domain.arena.start,domain.arena.size,domain.guard().start,buffer.as_ptr() as usize,0)
        };
        let mut request=[0u8;20];
        if c.sending(){request=abi::encode_send(address,c.length(),c.tag(),Wait::Poll).unwrap();}
        else{request[..16].copy_from_slice(&abi::encode_receive(address,c.length(),Wait::Poll).unwrap());}
        let reply=if let Some(offset)=c.frame_offset() {
            let (status,value):(u32,u32);
            // Unprivileged MRS PSP reads zero. R13 is the active Thread stack;
            // form the target at SVC, then the observer checks the actual frame.
            unsafe {core::arch::asm!("mov r12, sp","sub r12, r12, {offset}","str r12, [r2]","svc 1",
                offset=in(reg) offset,inout("r0") c.selector()=>status,inout("r1") c.handle()=>value,
                in("r2") request.as_mut_ptr(),in("r3") c.request_bytes(),out("r12") _,options(nostack));}
            Reply {status,value}
        } else {gate::call_versioned(c.selector(),c.handle(),request.as_ptr() as usize,c.request_bytes())};
        assert_eq!((reply.status,reply.value),(c.status(),c.detail()));
        assert!(buffer.iter().all(|b|*b==0xCC));
    }
}
fn sample(){let s=gate::health_sample_stack(HEALTH,0).unwrap();assert_eq!(s.pid,0);assert!(s.words_read<=32);}
fn park()->! {
    gate::heartbeat_own(HEALTH).unwrap();gate::clock_now(CLOCK).unwrap();
    gate::clock_sleep(CLOCK,100_000).unwrap();panic!("normal ABI actor unexpectedly resumed")
}
fn command(state:&'static mut Actor)->! {
    rejects(state,0);request_errors(state,0);queue_errors(&mut state.buffer,0,0,10);
    queue_errors(&mut state.buffer,2,0,13);crate::normal_scalar_fixture::errors(&mut state.buffer,0);crate::normal_scalar_fixture::command();crate::normal_snapshot_fixture::run(&mut state.buffer,0);crate::normal_rpc_fixture::run_errors(&mut state.buffer,0);crate::normal_io_fixture::errors(&mut state.buffer,0);crate::normal_io_fixture::command();sample();gate::queue_send(OUT,0,b"out",Wait::Poll).unwrap();
    gate::queue_send(OUT,0x4141,&LARGE_A,Wait::Poll).unwrap();
    gate::queue_send(OUT,0x4242,&LARGE_B,Wait::Poll).unwrap();
    state.buffer.fill(0xCC);
    assert_eq!(gate::queue_receive_bytes(COMMANDS,&mut state.buffer,Wait::For(20)),Ok(5));
    assert_eq!(&state.buffer[..5],b"alias");assert!(state.buffer[5..].iter().all(|b|*b==0xCC));
    assert_eq!(gate::queue_inspect(COMMANDS),Ok(0));state.buffer.fill(0xCC);
    let error=gate::queue_receive(COMMANDS,&mut state.buffer[..199],Wait::Forever).unwrap_err();
    assert_eq!((error.code as u32,error.detail),(14,200));assert!(state.buffer.iter().all(|b|*b==0xCC));
    queue_errors(&mut state.buffer,2,13,14);
    let message=gate::queue_receive(COMMANDS,&mut state.buffer,Wait::Poll).unwrap();
    assert_eq!((message.tag,message.len),(0xC0DE,192));
    for (i,b) in message.payload(&state.buffer).unwrap().iter().enumerate(){assert_eq!(*b,i as u8^0x5A);}
    assert_eq!(gate::queue_inspect(COMMANDS),Ok(0));crate::normal_rpc_fixture::client(&mut state.buffer,0);crate::normal_rpc_fixture::client(&mut state.buffer,2);crate::normal_scalar_fixture::finish()
}
fn rx(state:&'static mut Actor)->! {
    rejects(state,1);gate::queue_send(COMMANDS,0,b"alias",Wait::Poll).unwrap();
    // Deliver the original message before adding work to RX's 20-tick window.
    request_errors(state,1);queue_errors(&mut state.buffer,1,0,10);
    for (i,b) in state.buffer[..192].iter_mut().enumerate(){*b=i as u8^0x5A;}
    gate::queue_send(COMMANDS,0xC0DE,&state.buffer[..192],Wait::Poll).unwrap();
    crate::normal_scalar_fixture::errors(&mut state.buffer,1);crate::normal_io_fixture::errors(&mut state.buffer,1);crate::normal_io_fixture::rx(&mut state.buffer);
    crate::normal_rpc_fixture::run_errors(&mut state.buffer,1);crate::normal_rpc_fixture::server(&mut state.buffer,1);crate::normal_io_fixture::rx_later();crate::normal_rpc_fixture::server(&mut state.buffer,2);park()
}
#[inline(never)]
fn tx_original(state:&mut TxActor) {
    rejects(&mut state.actor,2);request_errors(&mut state.actor,2);queue_errors(&mut state.record,3,0,13);
    state.actor.buffer.fill(0xCC);
    assert_eq!(gate::queue_receive_bytes(OUT,&mut state.actor.buffer,Wait::Poll),Ok(3));
    assert_eq!(&state.actor.buffer[..3],b"out");assert!(state.actor.buffer[3..].iter().all(|b|*b==0xCC));
    queue_errors(&mut state.record,3,13,14);
    assert_eq!(gate::queue_receive_bytes(OUT,&mut state.record[..512],Wait::Poll),Ok(512));
    assert!(state.record[..512].iter().all(|b|*b==0xA5));assert!(state.record[512..].iter().all(|b|*b==0xCC));
    queue_errors(&mut state.record,4,0,14);
    let message=gate::queue_receive(OUT,&mut state.record[..520],Wait::Poll).unwrap();
    assert_eq!((message.tag,message.len),(0x4242,512));
    assert!(message.payload(&state.record[..520]).unwrap().iter().all(|b|*b==0x5A));
    assert!(state.record[520..].iter().all(|b|*b==0xCC));
    reject(&mut state.actor,2,8);reject(&mut state.actor,2,9);
}
fn tx(state:&'static mut TxActor)->! {tx_original(state);crate::normal_scalar_fixture::errors(&mut state.record,2);crate::normal_scalar_fixture::tx();crate::normal_io_fixture::errors(&mut state.record,2);crate::normal_io_fixture::tx(&mut state.record);park()}
fn health(state:&'static mut Actor)->! {rejects(state,3);request_errors(state,3);crate::normal_scalar_fixture::errors(&mut state.buffer,3);crate::normal_snapshot_fixture::run(&mut state.buffer,3);crate::normal_rpc_fixture::run_errors(&mut state.buffer,3);crate::normal_io_fixture::errors(&mut state.buffer,3);sample();assert!(gate::watchdog_feed(HEALTH).unwrap());crate::normal_io_fixture::health();crate::normal_rpc_fixture::client(&mut state.buffer,1);park()}
fn sender(state:&'static mut Actor)->! {rejects(state,4);crate::normal_scalar_fixture::errors(&mut state.buffer,4);crate::normal_rpc_fixture::run_errors(&mut state.buffer,4);crate::normal_io_fixture::errors(&mut state.buffer,4);crate::normal_io_fixture::sender(&mut state.buffer);let mut packet=[0u8;208];crate::normal_rpc_fixture::server(&mut packet,0);park()}
pub fn on_tick(now:u32) {
    assert!(now<200,"normal ABI fixture deadline");
    let complete=free(|cs|STATE.borrow(cs).borrow().done==31);if !complete {return;}
    let (stats,pending)=gate::probe_wait_snapshot();assert_eq!((stats.started,stats.granted,pending),(11,6,0));
    assert_eq!((stats.timed_out,stats.cancelled,stats.failed),(0,0,5));
    assert_eq!(gate::queue_counts(),[0;7]);gate::assert_deny_storage();
    let device=health_io::app_stats();assert_eq!(device,(3,3,0,1,1));assert!(!health_io::normal_led());assert_eq!(uart_io::drain_calls(),0);
    free(|cs| {
        let s=STATE.borrow(cs).borrow();assert_eq!(s.aliases,15);assert!(s.delivered && s.selected);
        let mut rows=0;
        for r in 0..5 {for i in 0..s.steps[r] {let c=Case::new(r,i).unwrap();let reply=s.replies[r][i];rows+=1;
            hprintln!("NORMAL_ABI_DENIAL role={} index={} kind={} status={} value={} unchanged=true",
                ROLES[r],i,c.name(),reply.status,reply.value);}}
        assert_eq!(rows,COUNT);
        for index in 0..REQUEST_COUNT {
            let c=RequestCase::new(index).unwrap();let reply=s.request_replies[index];
            assert_eq!((reply.status,reply.value),(c.status(),c.detail()));
            hprintln!("NORMAL_ABI_REQUEST_ERROR index={} role={} operation={} kind={} bytes={} status={} detail={} unchanged=true",
                index,ROLES[c.role()],c.operation(),c.name(),c.supplied_bytes(),reply.status,reply.value);
        }
        assert_eq!(s.queue_positive,127);assert!(s.inner_delivered && s.inner_selected);
        for index in 0..QUEUE_COUNT {
            let c=QueueCase::new(index).unwrap();let reply=s.queue_replies[index];
            assert_eq!((reply.status,reply.value),(c.status(),c.detail()));
            hprintln!("NORMAL_QUEUE_ERROR index={} role={} operation={} kind={} bytes={} status={} detail={} unchanged=true",
                index,ROLES[c.role()],c.operation(),c.name(),c.length(),reply.status,reply.value);
        }
        for (target,index) in [8,18,29,30,43,44,57,58].into_iter().enumerate() {
            let c=QueueCase::new(index).unwrap();let (frame,address)=s.queue_targets[target];assert_ne!(frame,0);
            let relative=if c.frame_offset()==Some(8){24}else{-104};
            assert_eq!(address as i64-frame as i64,relative as i64);
            hprintln!("NORMAL_QUEUE_TARGET index={} frame={} address={} relative={} valid=true",index,frame,address,relative);
        }
    });
    assert_eq!(unsafe {(0xE000_ED28 as *const u32).read_volatile()},0);
    crate::normal_snapshot_fixture::report();
    crate::normal_rpc_fixture::report();
    crate::normal_io_fixture::report();
    crate::normal_scalar_fixture::report();
    hprintln!("NORMAL_QUEUE_SUMMARY errors=62 bad_address=51 invalid_argument=5 short=6 positive_mask=127 started=2 granted=1 failed=1 pending=0 preserved=true");
    hprintln!("NORMAL_ABI_SUMMARY denials=42 request_errors=46 invalid_argument=27 bad_address=19 roles=5 alias_mask=15 blocked=1 resumed=1 started=11 granted=6 pending=0 watchdog_starts=1 feeds=1 valid=true");
    hprintln!("PASS MPU case=normal-abi result=0");crate::finish(true)
}
