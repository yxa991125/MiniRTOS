//! Actual accept waits and Thread submissions, without synthesized completions.
use crate::{app_state::CommandPrivate, cnc_state::SenderPrivate,
    rpc_accept_case::{Case, Mode, WAIT_TICKS}, rpc_deadline_case::{TickAudit, WRAP_SEED},
    task::{diagnostics::{TraceEvent, TraceEventKind}, domain::{Domain,F411_DOMAINS,TaskPrivilege,TaskSpec,reached},
        image::BootImage, protection as gate, scheduler,
        service_policy::{Handle,MAX_SERVICE_OBJECTS,ObjectKind,Operation,PolicyBuilder},
        syscall_abi::{self as abi,Error,ErrorCode,Operation as Call}, wait::{Wait,WaitStats}}};
use core::{cell::RefCell,sync::atomic::{AtomicU32,Ordering}};
use cortex_m::interrupt::{free,Mutex};
use cortex_m_semihosting::hprintln;
const REQUEST:Handle=Handle::from_raw(0xC001_0200);
const REPLY:Handle=Handle::from_raw(0xC001_0201);
const CLOCK:Handle=Handle::from_raw(0xC001_0702);
static RELEASE:AtomicU32=AtomicU32::new(0);
static BLOCKER_STACK:crate::trusted_stack::OnceStack<512>=crate::trusted_stack::OnceStack::new();
#[derive(Clone,Copy)]
struct Plan {
    frame:usize,output:usize,registered:u32,deadline:u32,event:u32,delivered:Option<u32>,selected:Option<u32>,
    status:u32,value:u32,unblocks:usize,woken:bool,id:u32,submit:Option<u32>,pending_before:usize,queued_after:u32,
    reply_frame:usize,reply_output:usize,reply_pending:[u32;2],replies:usize,duplicates:usize,old:usize,
}
impl Plan {
    const fn new()->Self {Self{frame:0,output:0,registered:0,deadline:0,event:0,delivered:None,selected:None,
        status:0,value:0,unblocks:0,woken:false,id:0,submit:None,pending_before:0,queued_after:0,
        reply_frame:0,reply_output:0,reply_pending:[0;2],replies:0,duplicates:0,old:0}}
}
struct State {case:Case,plans:[Plan;2],registered:usize,clock:TickAudit,deferred:usize,empty:usize,late:usize,immediate:[usize;4]}
static STATE:Mutex<RefCell<State>>=Mutex::new(RefCell::new(State{
    case:Case(0),plans:[Plan::new();2],registered:0,clock:TickAudit::new(),deferred:0,empty:0,late:0,immediate:[0;4],
}));
fn now()->u32 {crate::timer::systick::now()}
fn word(address:usize)->u32 {unsafe{(address as *const u32).read_volatile()}}
fn untouched(address:usize,len:usize)->bool {
    (0..len).all(|i|unsafe{((address+i) as *const u8).read_volatile()==0xCC})
}
fn request(frame:usize,pid:usize,operation:Call)->abi::Request {
    let Some(TaskPrivilege::Protected(domain))=scheduler::task_privilege(pid) else {panic!("accept observer caller");};
    assert!(!domain.allows_fpu() && frame&7==0 && domain.stack_contains(frame,32));
    assert_eq!(word(frame),operation.selector());
    let len=operation.request_bytes();let address=word(frame+8) as usize;
    assert_eq!(word(frame+12) as usize,len);assert!(domain.writable(address,len));
    let mut bytes=[0;abi::MAX_REQUEST_BYTES];
    for (i,b) in bytes[..len].iter_mut().enumerate(){*b=unsafe{((address+i) as *const u8).read_volatile()};}
    abi::Request::decode(operation,&bytes[..len]).unwrap()
}
pub fn select() {
    let mut buffer=[0xA5u8;128];let mut block=[buffer.as_mut_ptr() as usize,buffer.len()];
    let result=unsafe{cortex_m_semihosting::syscall1(cortex_m_semihosting::nr::GET_CMDLINE,block.as_mut_ptr() as usize)};
    assert_eq!(result,0);assert_eq!(block[0],buffer.as_mut_ptr() as usize);
    assert!(block[1]<buffer.len() && buffer[block[1]]==0);
    let case=Case::parse(&buffer[..block[1]]).expect("invalid RPC accept selector");
    free(|cs|STATE.borrow(cs).borrow_mut().case=case);
    hprintln!("RPC_ACCEPT_START selector={} seed={} phases={} immediate={}",case.0,WRAP_SEED,case.phases(),case.immediate());
}
pub fn register() {
    let mut server_domain=F411_DOMAINS[0];server_domain.permissions=Domain::PROBE;
    let mut client_domain=F411_DOMAINS[1];client_domain.permissions=Domain::PROBE;
    let images=unsafe{[BootImage::zeroed(server_domain,2,server).unwrap(),BootImage::zeroed(client_domain,0,client).unwrap()]};
    let pids=scheduler::preview_boot_images(&images).unwrap();assert_eq!(pids,[1,2]);
    let mut b=PolicyBuilder::<MAX_SERVICE_OBJECTS,8>::new();
    for (slot,kind) in [(0,ObjectKind::MessageQueue),(1,ObjectKind::MessageQueue),(2,ObjectKind::Clock)] {b.define(slot,kind).unwrap();}
    b.grant(1,REQUEST,Operation::RpcAccept).unwrap();b.grant(1,REPLY,Operation::RpcReply).unwrap();
    b.grant(1,CLOCK,Operation::ClockSleep).unwrap();
    b.grant(2,REQUEST,Operation::RpcSubmit).unwrap();b.grant(2,REPLY,Operation::RpcWait).unwrap();
    b.grant(2,CLOCK,Operation::ClockSleep).unwrap();
    gate::create_boot_system_with_rpc(&images,&pids,b.finish(),&[
        gate::ChannelSpec{slot:0,depth:8,max_payload:192},gate::ChannelSpec{slot:1,depth:1,max_payload:192},
    ],&[gate::RpcSpec{request:0,reply:1,server:1,clients:1<<2}]).unwrap();
    let index=free(|cs|STATE.borrow(cs).borrow().case.0) as u32;
    unsafe {
        core::ptr::addr_of_mut!((*(images[0].layout().state.start as *mut SenderPrivate)).bridge_sequence).write(index);
        core::ptr::addr_of_mut!((*(images[1].layout().state.start as *mut CommandPrivate)).request_sequence).write(index);
    }
    assert_eq!(scheduler::create_task_spec(TaskSpec::trusted(blocker,0,BLOCKER_STACK.claim().unwrap(),1)).unwrap(),3);
    scheduler::set_trace_hook(Some(trace));
}
fn blocker(_:usize)->! {
    loop{scheduler::block_current(None);while !reached(now(),RELEASE.load(Ordering::Relaxed)){core::hint::spin_loop();}}
}
fn trace(event:TraceEvent) {
    if event.pid!=1 && event.pid!=2{return;}
    free(|cs|{
        let mut state=STATE.borrow(cs).borrow_mut();
        if event.kind==TraceEventKind::TaskBlock {
            let frame=cortex_m::register::psp::read() as usize;
            if event.pid==1 {
                assert!(state.registered<state.case.phases());let i=state.registered;let case=state.case;
                let abi::Request::RpcAccept{address,capacity,wait}=request(frame,1,Call::RpcAccept) else {unreachable!()};
                assert_eq!(word(frame+4),REQUEST.raw());assert_eq!(capacity,204);
                assert_eq!(wait,if case.finite(i){Wait::For(WAIT_TICKS)}else{Wait::Forever});
                let Some(TaskPrivilege::Protected(domain))=scheduler::task_privilege(1) else {unreachable!()};
                assert!(domain.writable(address,capacity));assert!(untouched(address,capacity));
                let p=&mut state.plans[i];p.frame=frame;p.output=address;p.registered=event.tick;
                p.deadline=if case.finite(i){event.tick.wrapping_add(WAIT_TICKS)}else{0};
                p.event=event.tick.wrapping_add(case.offset(i));
                RELEASE.store(if case.finite(i){p.deadline}else{p.event}.wrapping_add(5),Ordering::Relaxed);
                state.registered+=1;
            } else {
                let abi::Request::RpcWait{id,address,capacity,wait}=request(frame,2,Call::RpcWait) else {unreachable!()};
                assert_eq!((word(frame+4),capacity,wait),(REPLY.raw(),200,Wait::Forever));
                let i=state.registered-1;let p=&mut state.plans[i];assert_eq!(id,(i+1) as u32);assert_eq!(p.reply_frame,0);
                let Some(TaskPrivilege::Protected(domain))=scheduler::task_privilege(2) else {unreachable!()};
                assert!(domain.writable(address,capacity));p.reply_frame=frame;p.reply_output=address;
            }
        } else if event.pid==1 && state.registered!=0 {
            let i=state.registered-1;let p=&mut state.plans[i];
            if event.kind==TraceEventKind::TaskUnblock {
                p.unblocks+=1;assert_eq!(p.unblocks,1);assert!(p.delivered.is_none());
                p.delivered=Some(event.tick);p.status=word(p.frame);p.value=word(p.frame+4);
            }
            if event.kind==TraceEventKind::ContextSwitch && p.delivered.is_some() && p.selected.is_none(){p.selected=Some(event.tick);}
        }
    });
}
pub fn on_tick(tick:u32) {
    let exception:u32;unsafe{core::arch::asm!("mrs {0}, ipsr",out(reg) exception,options(nostack));}assert_eq!(exception,15);
    let (block,client)=free(|cs|{
        let mut state=STATE.borrow(cs).borrow_mut();state.clock.observe(tick);
        if state.registered==0{return(false,false);}
        let i=state.registered-1;let finite=state.case.finite(i);let p=&mut state.plans[i];
        let block=tick==if finite{p.deadline}else{p.event}.wrapping_sub(1);
        let client=tick==p.event&&!p.woken;if client{p.woken=true;}(block,client)
    });
    if block{assert!(scheduler::unblock_deferred(3));}
    if client{assert!(scheduler::unblock_deferred(2));}
    if block||client{scheduler::request_preemption_if_needed();}
}
pub fn defer_tick(tick:u32)->bool {
    free(|cs|{
        let mut state=STATE.borrow(cs).borrow_mut();
        if state.case.0!=1 || state.registered!=1 || tick!=state.plans[0].deadline{return false;}
        assert_eq!(state.deferred,0);assert_eq!(gate::probe_wait_snapshot().1,1);
        state.deferred=1;hprintln!("RPC_ACCEPT_DEFER tick={} pending=1",tick);true
    })
}
enum Kind {Submit,ReplyWait,Immediate{address:usize,stats:WaitStats,pending:usize,zero:bool},Reply{id:u32}}
pub struct Observed {frame:usize,round:usize,tick:u32,pending:usize,kind:Kind}
pub fn before(sp:*mut u32,exc_return:u32)->Option<Observed> {
    let pid=scheduler::current_pid()?;let frame=sp as usize;
    let Some(TaskPrivilege::Protected(domain))=scheduler::task_privilege(pid) else {return None;};
    if exc_return!=0xFFFF_FFFD || frame&7!=0 || !domain.stack_contains(frame,32){return None;}
    let operation=word(frame);let pending=gate::probe_wait_snapshot().1;
    if pid==1 && operation==Call::RpcAccept.selector() {
        let abi::Request::RpcAccept{address,capacity,wait}=request(frame,pid,Call::RpcAccept) else {unreachable!()};
        if !matches!(wait,Wait::Poll|Wait::For(0)){return None;}
        assert_eq!(capacity,204);assert!(domain.writable(address,capacity));
        let (stats,pending)=gate::probe_wait_snapshot();
        // Decoding intentionally normalizes both encodings to Poll. Observe the
        // already range-checked wire fields, not a reconstructed task-side mode.
        let bytes=word(frame+8) as usize;let mode=word(bytes+8);assert_eq!(word(bytes+12),0);assert!(mode<=1);
        return Some(Observed{frame,round:0,tick:now(),pending,kind:Kind::Immediate{address,stats,pending,zero:mode==1}});
    }
    let kind=if pid==2 && operation==Call::RpcSubmit.selector(){
        let abi::Request::RpcSubmit{wait,..}=request(frame,pid,Call::RpcSubmit) else {unreachable!()};assert_eq!(wait,Wait::Poll);Kind::Submit
    }else if pid==2 && operation==Call::RpcWait.selector(){
        Kind::ReplyWait
    }else if pid==1 && operation==Call::RpcReply.selector(){
        let abi::Request::RpcReply{id,..}=request(frame,pid,Call::RpcReply) else {unreachable!()};Kind::Reply{id}
    }else{return None;};
    let round=free(|cs|{let state=STATE.borrow(cs).borrow();assert!(state.registered>0);state.registered-1});
    Some(Observed{frame,round,tick:now(),pending,kind})
}
pub fn after(observed:Option<Observed>) {
    let Some(o)=observed else{return;};let status=word(o.frame);let value=word(o.frame+4);
    free(|cs|{
        let mut state=STATE.borrow(cs).borrow_mut();let case=state.case;
        match o.kind {
            Kind::Submit=>{
                assert_eq!(status,0);assert_eq!(value,(o.round+1) as u32);
                let p=&mut state.plans[o.round];assert!(p.submit.is_none());p.submit=Some(o.tick);p.id=value;p.pending_before=o.pending;
                p.queued_after=gate::rpc_accept_queues()[0];
                if case.status(o.round)==8{assert!(untouched(p.output,204));}
            }
            Kind::ReplyWait=>{
                assert_eq!(gate::probe_wait_snapshot().1,1);let p=&mut state.plans[o.round];
                assert_eq!(p.reply_frame,o.frame);p.reply_pending=[status,value];
            }
            Kind::Immediate{address,stats,pending,zero}=>{
                assert_eq!(gate::probe_wait_snapshot(),(stats,pending));
                if status==8 {assert_eq!(value,0);assert!(untouched(address,204));state.empty+=1;state.immediate[usize::from(zero)]+=1;}
                else {
                    assert_eq!((status,value),(0,3));assert_eq!(case.timed_out(),1);assert_eq!(state.registered,1);
                    assert_eq!(gate::rpc_accept_queues()[0],0);assert!(untouched(state.plans[0].output,204));state.late+=1;state.immediate[2+usize::from(zero)]+=1;
                }
            }
            Kind::Reply{id}=>{
                let p=&mut state.plans[o.round];
                if id!=p.id {
                    assert_eq!((o.round,id,status),(1,1,18));assert_eq!(o.pending,1);assert_eq!(gate::probe_wait_snapshot().1,1);
                    assert_eq!(p.old,0);assert!(untouched(p.reply_output,200));assert_eq!([word(p.reply_frame),word(p.reply_frame+4)],p.reply_pending);p.old+=1;
                } else if p.replies==0 {assert_eq!((status,value),(0,0));assert_eq!(o.pending,1);p.replies=1;}
                else {assert_eq!(status,18);assert_eq!(p.duplicates,0);p.duplicates=1;}
            }
        }
    });
}
fn first_wait(case:Case)->Wait {match case.mode(){Mode::Finite=>Wait::For(WAIT_TICKS),Mode::Forever=>Wait::Forever,Mode::Poll=>Wait::Poll,Mode::Zero=>Wait::For(0)}}
fn accept_raw_zero(packet:&mut [u8])->Result<gate::RpcRequest,Error> {
    let mut bytes=abi::encode_receive(packet.as_mut_ptr() as usize,packet.len(),Wait::For(0))?;
    bytes[8..12].copy_from_slice(&1u32.to_le_bytes());
    let len=gate::call_versioned(Call::RpcAccept.selector(),REQUEST.raw(),bytes.as_ptr() as usize,bytes.len()).decode()?;
    gate::RpcRequest::decode(packet,len).ok_or(Error::new(ErrorCode::Protocol))
}
fn server(state:&'static mut SenderPrivate)->! {
    let case=Case::new(state.bridge_sequence as usize).unwrap();let mut packet=[0xCC;204];let mut late=[0xCC;204];
    if case.immediate(){assert_eq!(gate::rpc_accept(REQUEST,&mut packet,first_wait(case)),Err(Error::new(ErrorCode::TimedOut)));assert!(packet.iter().all(|b|*b==0xCC));}
    if case.mode()==Mode::Zero {assert_eq!(accept_raw_zero(&mut packet),Err(Error::new(ErrorCode::TimedOut)));assert!(packet.iter().all(|b|*b==0xCC));}
    let mut previous=None;
    for round in 0..case.phases() {
        packet.fill(0xCC);
        let result=gate::rpc_accept(REQUEST,&mut packet,if case.recovery(round){Wait::For(WAIT_TICKS)}else{first_wait(case)});
        let request=if case.status(round)==8 {
            assert_eq!(result,Err(Error::new(ErrorCode::TimedOut)));assert!(packet.iter().all(|b|*b==0xCC));
            late.fill(0xCC);let request=if case.0==2{accept_raw_zero(&mut late)}else{gate::rpc_accept(REQUEST,&mut late,Wait::Poll)}.unwrap();
            assert_eq!(request.payload(&late).unwrap(),&[0x51,round as u8,0xA3]);assert!(late[15..].iter().all(|b|*b==0xCC));
            assert!(packet.iter().all(|b|*b==0xCC));request
        } else {
            let request=result.unwrap();assert_eq!(request.payload(&packet).unwrap(),&[0x51,round as u8,0xA3]);
            assert!(packet[15..].iter().all(|b|*b==0xCC));request
        };
        assert_eq!((request.id.raw(),request.opcode),(round as u32+1,0x80+round as u32));
        if let Some(old)=previous {assert_eq!(gate::rpc_reply(REPLY,old,&[0xED;16]),Err(Error::new(ErrorCode::StaleRequest)));}
        gate::rpc_reply(REPLY,request.id,&[0xA7,round as u8,0x5C]).unwrap();
        assert_eq!(gate::rpc_reply(REPLY,request.id,&[0xDD;16]),Err(Error::new(ErrorCode::StaleRequest)));previous=Some(request.id);
        late.fill(0xCC);assert_eq!(gate::rpc_accept(REQUEST,&mut late,Wait::Poll),Err(Error::new(ErrorCode::TimedOut)));assert!(late.iter().all(|b|*b==0xCC));
    }
    assert_eq!(gate::call(gate::PROBE_WAIT_STATS,7,0,0),case.stale());
    let _=gate::call(gate::PROBE_RESULT,0,0,0);loop{core::hint::spin_loop();}
}
fn client(state:&'static mut CommandPrivate)->! {
    let case=Case::new(state.request_sequence as usize).unwrap();
    for round in 0..case.phases() {
        gate::clock_sleep(CLOCK,1_000_000).unwrap();
        let id=gate::rpc_submit(REQUEST,0x80+round as u32,&[0x51,round as u8,0xA3],Wait::Poll).unwrap();assert_eq!(id.raw(),round as u32+1);
        state.incoming.fill(0xCC);let reply=gate::rpc_wait_reply(REPLY,id,&mut state.incoming,Wait::Forever).unwrap();
        assert_eq!(reply.payload(&state.incoming).unwrap(),&[0xA7,round as u8,0x5C]);assert!(state.incoming[11..].iter().all(|b|*b==0xCC));
    }
    loop{gate::clock_sleep(CLOCK,1_000_000).unwrap();}
}
pub fn verified()->bool {
    let valid=free(|cs|{
        let state=STATE.borrow(cs).borrow();let case=state.case;let clock=state.clock;let first=state.plans[0];
        let mut all=state.registered==case.phases()&&state.deferred==case.deferred()&&state.empty==case.empty()&&state.late==case.timed_out() as usize
            &&clock.valid&&clock.wraps==1&&clock.last==now()&&clock.ticks>10&&crate::timer::systick::seed_count()==1
            &&first.registered>=WRAP_SEED&&first.event<if case.finite(0){WAIT_TICKS}else{WAIT_TICKS*2};
        hprintln!("RPC_ACCEPT_CLOCK seed={} ticks={} wraps={} last={} seeds={}",WRAP_SEED,clock.ticks,clock.wraps,clock.last,crate::timer::systick::seed_count());
        let expected=[2,usize::from(case.0==5),usize::from(case.0==1),usize::from(case.0==2)];
        all&=state.immediate==expected;
        hprintln!("RPC_ACCEPT_IMMEDIATE poll_empty={} zero_empty={} poll_ready={} zero_ready={} unchanged=true",state.immediate[0],state.immediate[1],state.immediate[2],state.immediate[3]);
        for round in 0..case.phases() {
            let p=state.plans[round];let finite=case.finite(round);let status=case.status(round);
            let expected=if status==8{p.deadline}else{p.event};let release=if finite{p.deadline}else{p.event}.wrapping_add(5);
            let valid=p.unblocks==1&&p.woken&&p.id==round as u32+1&&p.submit==Some(p.event)&&p.delivered==Some(expected)
                &&p.selected.is_some_and(|tick|reached(tick,release))&&p.status==status&&p.value==if status==8{0}else{3}
                &&p.pending_before==if status==8&&case.0==2{0}else{1}&&p.queued_after==u32::from(status==8)
                &&p.reply_frame!=0&&p.replies==1&&p.duplicates==1&&p.old==usize::from(round==1);
            hprintln!("RPC_ACCEPT_RESULT round={} recovery={} finite={} registered={} deadline={} event={} submitted={} delivered={} selected={} status={} value={} pending_before={} queued_after={} completions={} replies={} duplicate={} old={} valid={}",
                round,case.recovery(round),finite,p.registered,p.deadline,p.event,p.submit.unwrap_or(0),p.delivered.unwrap_or(0),p.selected.unwrap_or(0),p.status,p.value,p.pending_before,p.queued_after,p.unblocks,p.replies,p.duplicates,p.old,valid);
            all&=valid;
        }
        all
    });
    let (stats,pending)=gate::probe_wait_snapshot();let queues=gate::rpc_accept_queues();
    let (case,empty,late,deferred)=free(|cs|{let state=STATE.borrow(cs).borrow();(state.case,state.empty,state.late,state.deferred)});
    let valid=valid&&stats.started==case.started()&&stats.granted==case.started()-case.timed_out()&&stats.timed_out==case.timed_out()
        &&stats.failed==0&&stats.cancelled==0&&pending==0&&queues==[0,0];
    hprintln!("RPC_ACCEPT_SUMMARY phases={} started={} granted={} timed_out={} failed={} cancelled={} pending={} requests={} mailbox={} empty={} late={} deferred={} stale={} valid={}",
        case.phases(),stats.started,stats.granted,stats.timed_out,stats.failed,stats.cancelled,pending,queues[0],queues[1],empty,late,deferred,case.stale(),valid);
    valid
}
