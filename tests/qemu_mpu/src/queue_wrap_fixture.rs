//! Protected Thread peers arbitrate real full/empty queues across SysTick wrap.
use crate::{app_state::CommandPrivate,cnc_state::SenderPrivate,
    queue_wrap_case::{Case,Kind,DEPTH,MAX_PAYLOAD,WAIT_TICKS,WRAP_SEED},rpc_deadline_case::TickAudit,
    task::{diagnostics::{TraceEvent,TraceEventKind},domain::{Domain,F411_DOMAINS,TaskPrivilege,TaskSpec,reached},
        image::BootImage,protection as gate,scheduler,
        service_policy::{Handle,MAX_SERVICE_OBJECTS,ObjectKind,Operation,PolicyBuilder},
        syscall_abi::{self as abi,Error,ErrorCode,Operation as Call},wait::{Wait,WaitKey,WaitKind,Ticket,WaitStats}}};
use core::{cell::RefCell,sync::atomic::{AtomicU32,Ordering}};
use cortex_m::interrupt::{free,Mutex};
use cortex_m_semihosting::hprintln;
const QUEUE:Handle=Handle::from_raw(0xC001_0200);
const LOG:Handle=Handle::from_raw(0xC001_0601);
const CLOCK:Handle=Handle::from_raw(0xC001_0702);
static RELEASE:AtomicU32=AtomicU32::new(0);
static BLOCKER_STACK:crate::trusted_stack::OnceStack<512>=crate::trusted_stack::OnceStack::new();
#[derive(Clone,Copy)]
struct Plan{
    frame:usize,output:usize,registered:u32,deadline:u32,event:u32,delivered:Option<u32>,selected:Option<u32>,
    status:u32,value:u32,unblocks:usize,ticket:Option<Ticket>,woken:bool,peer:Option<u32>,pending_before:usize,
    queued_after:u32,copied:bool,cleared:bool,duplicates:usize,old:usize,
}
impl Plan{const fn new()->Self{Self{frame:0,output:0,registered:0,deadline:0,event:0,delivered:None,selected:None,
    status:0,value:0,unblocks:0,ticket:None,woken:false,peer:None,pending_before:0,queued_after:0,copied:false,cleared:false,duplicates:0,old:0}}}
#[cfg(feature="queue-pressure")]
struct Pressure{pairs:usize,previous:Option<Ticket>,cross_old:usize,first:Option<(u32,u32)>,filled:usize,consumed:usize,empty:usize,deferred:usize,messages:u32}
#[cfg(feature="queue-pressure")]
impl Pressure{const fn new()->Self{Self{pairs:0,previous:None,cross_old:0,first:None,filled:0,consumed:0,empty:0,deferred:0,messages:0}}}
struct State{case:Case,plans:[Plan;2],registered:usize,clock:TickAudit,deferred:usize,filled:usize,consumed:usize,empty:usize,
    #[cfg(feature="queue-pressure")]pressure:Pressure}
static STATE:Mutex<RefCell<State>>=Mutex::new(RefCell::new(State{case:Case(0),plans:[Plan::new();2],registered:0,
    clock:TickAudit::from_seed(WRAP_SEED),deferred:0,filled:0,consumed:0,empty:0,
    #[cfg(feature="queue-pressure")]pressure:Pressure::new()}));
fn now()->u32{crate::timer::systick::now()}
fn word(address:usize)->u32{unsafe{(address as *const u32).read_volatile()}}
fn untouched(address:usize,len:usize)->bool{(0..len).all(|i|unsafe{((address+i)as *const u8).read_volatile()==0xCC})}
fn domain(pid:usize)->Domain{match scheduler::task_privilege(pid){Some(TaskPrivilege::Protected(domain))=>domain,_=>panic!("queue observer caller")}}
fn operation(case:Case)->Call{match case.kind(){Kind::Send=>Call::QueueSend,Kind::Packet=>Call::QueueReceive,Kind::Raw=>Call::QueueReceiveBytes,Kind::Log=>Call::LogDrain}}
fn handle(case:Case)->Handle{if case.kind()==Kind::Log{LOG}else{QUEUE}}
fn key(case:Case)->WaitKey{WaitKey{object:case.slot(),kind:if case.kind()==Kind::Send{WaitKind::QueueSend}else{WaitKind::QueueReceive}}}
fn request(frame:usize,pid:usize,op:Call)->abi::Request{
    let d=domain(pid);assert!(!d.allows_fpu()&&frame&7==0&&d.stack_contains(frame,32));assert_eq!(word(frame),op.selector());
    let len=op.request_bytes();let address=word(frame+8)as usize;assert_eq!(word(frame+12)as usize,len);assert!(d.writable(address,len));
    let mut bytes=[0;abi::MAX_REQUEST_BYTES];for(i,b)in bytes[..len].iter_mut().enumerate(){*b=unsafe{((address+i)as *const u8).read_volatile()};}
    abi::Request::decode(op,&bytes[..len]).unwrap()
}
fn span(req:abi::Request)->(usize,usize,Wait){match req{
    abi::Request::QueueSend{address,len,wait,..}=>(address,len,wait),
    abi::Request::QueueReceive{address,capacity,wait}|abi::Request::QueueReceiveBytes{address,capacity,wait}|abi::Request::LogDrain{address,capacity,wait}=>(address,capacity,wait),
    abi::Request::LogSubmit{address,len}=>(address,len,Wait::Poll),_=>panic!("queue observer operation"),
}}
pub fn select(){
    let mut buffer=[0xA5u8;128];let mut block=[buffer.as_mut_ptr()as usize,buffer.len()];
    let result=unsafe{cortex_m_semihosting::syscall1(cortex_m_semihosting::nr::GET_CMDLINE,block.as_mut_ptr()as usize)};
    assert_eq!(result,0);assert_eq!(block[0],buffer.as_mut_ptr()as usize);assert!(block[1]<buffer.len()&&buffer[block[1]]==0);
    let case=Case::parse(&buffer[..block[1]]).expect("invalid queue wrap selector");free(|cs|STATE.borrow(cs).borrow_mut().case=case);
    #[cfg(not(feature="queue-pressure"))]
    hprintln!("QUEUE_WRAP_START selector={} kind={} operation={} seed={} depth=8 payload=512",case.0,case.name(),case.operation(),WRAP_SEED);
    #[cfg(feature="queue-pressure")]
    hprintln!("QUEUE_PRESSURE_START selector={} kind={} operation={} repeats={} phases={} seed={} cycles={} depth=8 payload=512",case.0,case.name(),case.operation(),
        crate::queue_pressure_case::REPEATS,crate::queue_pressure_case::PHASES,WRAP_SEED,crate::queue_pressure_case::CYCLES);
}
#[inline(never)]
fn policy()->gate::ServicePolicy{
    let mut b=PolicyBuilder::<MAX_SERVICE_OBJECTS,8>::new();
    for(slot,kind)in [(0,ObjectKind::MessageQueue),(1,ObjectKind::Log),(2,ObjectKind::Clock)]{b.define(slot,kind).unwrap();}
    for pid in 1..=2{
        b.grant(pid,CLOCK,Operation::ClockSleep).unwrap();
        for op in [Operation::QueueSend,Operation::QueueReceive,Operation::QueueInspect]{b.grant(pid,QUEUE,op).unwrap();}
    }
    #[cfg(feature="queue-pressure")]
    b.grant(2,CLOCK,Operation::ClockNow).unwrap();
    b.grant(1,LOG,Operation::LogSubmit).unwrap();b.grant(2,LOG,Operation::LogDrain).unwrap();b.grant(2,LOG,Operation::LogInspect).unwrap();b.finish()
}
#[inline(never)]
fn images(){
    let mut domains=[F411_DOMAINS[0],F411_DOMAINS[1]];for d in &mut domains{d.permissions=Domain::PROBE;}
    let images=unsafe{[BootImage::zeroed(domains[0],0,peer).unwrap(),BootImage::zeroed(domains[1],2,client).unwrap()]};
    let pids=scheduler::preview_boot_images(&images).unwrap();assert_eq!(pids,[1,2]);
    gate::create_boot_system(&images,&pids,policy(),&[
        gate::ChannelSpec{slot:0,depth:DEPTH,max_payload:MAX_PAYLOAD},gate::ChannelSpec{slot:1,depth:DEPTH,max_payload:MAX_PAYLOAD},
    ]).unwrap();
    let index=free(|cs|STATE.borrow(cs).borrow().case.0)as u32;
    unsafe{
        core::ptr::addr_of_mut!((*(images[0].layout().state.start as *mut SenderPrivate)).bridge_sequence).write(index);
        core::ptr::addr_of_mut!((*(images[1].layout().state.start as *mut CommandPrivate)).request_sequence).write(index);
    }
}
pub fn register(){
    let stack=BLOCKER_STACK.claim().unwrap();images();
    assert_eq!(scheduler::create_task_spec(TaskSpec::trusted(blocker,0,stack,1)).unwrap(),3);scheduler::set_trace_hook(Some(trace));
}
fn blocker(_:usize)->!{loop{scheduler::block_current(None);while !reached(now(),RELEASE.load(Ordering::Relaxed)){
    #[cfg(feature="queue-pressure")]
    cortex_m::asm::wfi();
    #[cfg(not(feature="queue-pressure"))]
    core::hint::spin_loop();
}}}
fn trace(event:TraceEvent){
    if event.pid!=2{return;}
    free(|cs|{
        let mut state=STATE.borrow(cs).borrow_mut();let case=state.case;
        if event.kind==TraceEventKind::TaskBlock{
            let round=state.registered;assert!(round<2);let frame=cortex_m::register::psp::read()as usize;
            let req=request(frame,2,operation(case));let(address,len,wait)=span(req);
            assert_eq!(word(frame+4),handle(case).raw());assert_eq!(wait,Wait::For(WAIT_TICKS));
            let copied=if case.kind()==Kind::Send{assert_eq!(len,3);gate::queue_wrap_copy(&case.payload(round))}
                else{assert_eq!(len,64);assert!(domain(2).writable(address,len)&&untouched(address,len));gate::queue_wrap_copy(&[])};
            assert!(copied);let p=&mut state.plans[round];p.frame=frame;p.output=address;p.registered=event.tick;
            p.deadline=event.tick.wrapping_add(WAIT_TICKS);p.event=p.deadline.wrapping_add(case.edge(round)as u32);p.copied=copied;
            RELEASE.store(p.deadline.wrapping_add(5),Ordering::Relaxed);state.registered+=1;
        }else if state.registered!=0{
            let round=state.registered-1;let p=&mut state.plans[round];
            if event.kind==TraceEventKind::TaskUnblock{
                p.unblocks+=1;assert_eq!(p.unblocks,1);assert!(p.delivered.is_none());p.delivered=Some(event.tick);
                p.status=word(p.frame);p.value=word(p.frame+4);p.cleared=gate::queue_wrap_copy(&[]);assert!(p.cleared);
            }
            if event.kind==TraceEventKind::ContextSwitch&&p.delivered.is_some()&&p.selected.is_none(){p.selected=Some(event.tick);}
        }
    });
}
pub fn on_tick(tick:u32){
    let exception:u32;unsafe{core::arch::asm!("mrs {0}, ipsr",out(reg)exception,options(nostack));}assert_eq!(exception,15);
    let(block,peer)=free(|cs|{
        let mut state=STATE.borrow(cs).borrow_mut();state.clock.observe(tick);if state.registered==0{return(false,false);}
        let round=state.registered-1;let p=&mut state.plans[round];let block=tick==p.deadline.wrapping_sub(1);
        let peer=tick==p.event&&!p.woken;if peer{p.woken=true;}(block,peer)
    });
    if block{assert!(scheduler::unblock_deferred(3));}if peer{assert!(scheduler::unblock_deferred(1));}
    if block||peer{scheduler::request_preemption_if_needed();}
}
pub fn defer_tick(tick:u32)->bool{free(|cs|{
    let mut state=STATE.borrow(cs).borrow_mut();if state.case.0%3!=1||state.registered!=1||tick!=state.plans[0].deadline{return false;}
    assert_eq!(state.deferred,0);assert_eq!(gate::probe_wait_snapshot().1,1);state.deferred=1;
    #[cfg(not(feature="queue-pressure"))]
    hprintln!("QUEUE_WRAP_DEFER tick={} pending=1",tick);
    #[cfg(feature="queue-pressure")]
    hprintln!("QUEUE_PRESSURE_DEFER pair={} tick={} pending=1",state.pressure.pairs,tick);
    true
})}
enum ObservedKind{Main,Peer,Fill,Immediate,#[cfg(feature="queue-pressure")]Checkpoint}
pub struct Observed{kind:ObservedKind,frame:usize,address:usize,len:usize,tick:u32,pending:usize,stats:WaitStats,round:usize}
pub fn before(sp:*mut u32,exc_return:u32)->Option<Observed>{
    let pid=scheduler::current_pid()?;if pid!=1&&pid!=2{return None;}
    let frame=sp as usize;let d=domain(pid);if exc_return!=0xFFFF_FFFD||frame&7!=0||!d.stack_contains(frame,32){return None;}
    let op=abi::operation(word(frame)).ok()?;
    #[cfg(feature="queue-pressure")]
    if pid==2&&op==Call::ClockNow{
        assert_eq!(word(frame+4),CLOCK.raw());assert_eq!((word(frame+8),word(frame+12)),(0,0));
        let(stats,pending)=gate::probe_wait_snapshot();
        return Some(Observed{kind:ObservedKind::Checkpoint,frame,address:0,len:0,tick:now(),pending,stats,round:2});
    }
    if !matches!(op,Call::QueueSend|Call::QueueReceive|Call::QueueReceiveBytes|Call::LogDrain|Call::LogSubmit){return None;}
    let req=request(frame,pid,op);let(address,len,wait)=span(req);let(stats,pending)=gate::probe_wait_snapshot();
    let(kind,round)=free(|cs|{
        let state=STATE.borrow(cs).borrow();let case=state.case;
        if pid==1{
            assert_eq!(op,if case.kind()==Kind::Send{Call::QueueReceive}else if case.kind()==Kind::Log{Call::LogSubmit}else{Call::QueueSend});
            assert_eq!(wait,Wait::Poll);assert_eq!(word(frame+4),handle(case).raw());(ObservedKind::Peer,state.registered-1)
        }else if wait==Wait::For(WAIT_TICKS){assert_eq!(op,operation(case));(ObservedKind::Main,state.registered)}
        else if op==Call::QueueSend{
            let abi::Request::QueueSend{tag,..}=req else{unreachable!()};let round=state.filled/DEPTH;let rank=state.filled%DEPTH;
            assert_eq!(case.kind(),Kind::Send);assert_eq!((tag,len,wait),(Case::filler_tag(round,rank),3,Wait::Poll));(ObservedKind::Fill,round)
        }else{assert_eq!(wait,Wait::Poll);assert!(d.writable(address,len));(ObservedKind::Immediate,state.registered-1)}
    });
    Some(Observed{kind,frame,address,len,tick:now(),pending,stats,round})
}
pub fn after(observed:Option<Observed>){
    let Some(o)=observed else{return;};let status=word(o.frame);let value=word(o.frame+4);
    free(|cs|{
        let mut state=STATE.borrow(cs).borrow_mut();let case=state.case;
        match o.kind{
            #[cfg(feature="queue-pressure")]
            ObservedKind::Checkpoint=>{
                assert_eq!((status,value),(0,o.tick));assert_eq!(gate::probe_wait_snapshot(),(o.stats,o.pending));
                checkpoint(&mut state,o.stats,o.pending);
            }
            ObservedKind::Main=>{
                assert_eq!(state.registered,o.round+1);assert_eq!(gate::probe_wait_snapshot().1,1);
                if case.kind()==Kind::Send {
                    assert!(gate::queue_wrap_busy_copy_preserved(
                        crate::task::domain::Region{start:o.frame,size:32},&case.payload(o.round)));
                }
                assert_eq!(gate::queue_wrap_storage().0[case.slot()],if case.kind()==Kind::Send{DEPTH as u32}else{0});
                let ticket=gate::queue_wrap_ticket();state.plans[o.round].ticket=Some(ticket);
                #[cfg(feature="queue-pressure")]
                if o.round==0{
                    if let Some(old)=state.pressure.previous{
                        let snapshot=gate::probe_wait_snapshot();let storage=gate::queue_wrap_storage();
                        assert!(gate::queue_wrap_stale(old,key(case)));
                        assert_eq!(gate::probe_wait_snapshot(),snapshot);assert_eq!(gate::queue_wrap_storage(),storage);
                        assert_eq!([word(o.frame),word(o.frame+4)],[status,value]);
                        if case.kind()==Kind::Send{assert!(gate::queue_wrap_copy(&case.payload(0)));}
                        else{assert!(untouched(o.address,o.len));}
                        state.pressure.cross_old+=1;
                    }
                }
                if o.round==1{
                    let snapshot=gate::probe_wait_snapshot();let storage=gate::queue_wrap_storage();let frame=[status,value];
                    assert!(gate::queue_wrap_stale(state.plans[0].ticket.unwrap(),key(case)));
                    assert_eq!(gate::probe_wait_snapshot(),snapshot);assert_eq!(gate::queue_wrap_storage(),storage);
                    assert_eq!([word(o.frame),word(o.frame+4)],frame);if case.kind()!=Kind::Send{assert!(untouched(o.address,o.len));}
                    state.plans[1].old+=1;
                }
            }
            ObservedKind::Peer=>{
                assert!(gate::queue_wrap_copy_for(1,&[]));
                assert_eq!((status,value),(0,if case.kind()==Kind::Send{3}else if case.kind()==Kind::Log{1}else{0}));
                let p=&mut state.plans[o.round];assert!(p.peer.is_none());assert_eq!(p.unblocks,1);p.peer=Some(o.tick);p.pending_before=o.pending;
                p.queued_after=gate::queue_wrap_storage().0[case.slot()];assert_eq!(p.queued_after,case.queued_after(o.round));
                if !case.success(o.round)&&case.kind()!=Kind::Send{assert!(untouched(p.output,64));}
                let snapshot=gate::probe_wait_snapshot();let storage=gate::queue_wrap_storage();let frame=[word(p.frame),word(p.frame+4)];
                assert!(gate::queue_wrap_stale(p.ticket.unwrap(),key(case)));
                assert_eq!(gate::probe_wait_snapshot(),snapshot);assert_eq!(gate::queue_wrap_storage(),storage);assert_eq!([word(p.frame),word(p.frame+4)],frame);
                p.duplicates+=1;
            }
            ObservedKind::Fill=>{assert_eq!((status,value),(0,0));assert!(gate::queue_wrap_copy(&[]));state.filled+=1;assert_eq!(gate::queue_wrap_storage().0[0],((state.filled-1)%DEPTH+1)as u32);}
            ObservedKind::Immediate=>{
                assert_eq!(gate::probe_wait_snapshot(),(o.stats,o.pending));
                if status==8{assert_eq!(value,0);assert!(untouched(o.address,o.len));state.empty+=1;}
                else{assert_eq!((status,value),(0,3));state.consumed+=1;}
            }
        }
    });
}
fn packet(bytes:&[u8],tag:u32,payload:&[u8]){
    let received=gate::Received::decode(bytes,3).unwrap();assert_eq!(received.tag,tag);assert_eq!(received.payload(bytes).unwrap(),payload);
    assert!(bytes[11..].iter().all(|b|*b==0xCC));
}
fn receive(case:Case,bytes:&mut[u8],wait:Wait)->Result<usize,Error>{match case.kind(){
    Kind::Packet=>gate::queue_receive(QUEUE,bytes,wait).map(|r|r.len),
    Kind::Raw=>gate::queue_receive_bytes(QUEUE,bytes,wait),Kind::Log=>gate::log_drain(LOG,bytes,wait),_=>unreachable!(),
}}
fn received(case:Case,bytes:&[u8],round:usize){
    if case.kind()==Kind::Packet{packet(bytes,case.tag(round),&case.payload(round));}
    else{assert_eq!(&bytes[..3],&case.payload(round));assert!(bytes[3..].iter().all(|b|*b==0xCC));}
}
fn peer(state:&'static mut SenderPrivate)->!{
    let case=Case::new(state.bridge_sequence as usize).unwrap();let mut bytes=[0xCC;64];
    #[cfg(feature="queue-pressure")]
    let repeats=crate::queue_pressure_case::REPEATS;
    #[cfg(not(feature="queue-pressure"))]
    let repeats=1;
    for _ in 0..repeats{
    for round in 0..2{
        gate::clock_sleep(CLOCK,1_000_000).unwrap();
        if case.kind()==Kind::Send{
            bytes.fill(0xCC);let r=gate::queue_receive(QUEUE,&mut bytes,Wait::Poll).unwrap();assert_eq!(r.len,3);packet(&bytes,Case::filler_tag(round,0),&Case::filler(round,0));
        }else if case.kind()==Kind::Log{assert!(gate::log_submit(LOG,&case.payload(round)).unwrap());}
        else{gate::queue_send(QUEUE,case.tag(round),&case.payload(round),Wait::Poll).unwrap();}
    }
    }
    loop{gate::clock_sleep(CLOCK,1_000_000).unwrap();}
}
fn client(state:&'static mut CommandPrivate)->!{
    let control=cortex_m::register::control::read().bits();assert!(control&3==3);
    let case=Case::new(state.request_sequence as usize).unwrap();
    #[cfg(feature="queue-pressure")]
    let repeats=crate::queue_pressure_case::REPEATS;
    #[cfg(not(feature="queue-pressure"))]
    let repeats=1;
    for _ in 0..repeats{
    for round in 0..2{
        state.incoming.fill(0xCC);state.line.fill(0xCC);
        if case.kind()==Kind::Send{
            for rank in 0..DEPTH{gate::queue_send(QUEUE,Case::filler_tag(round,rank),&Case::filler(round,rank),Wait::Poll).unwrap();}
            assert_eq!(gate::queue_inspect(QUEUE).unwrap(),DEPTH as u32);
            let result=gate::queue_send(QUEUE,case.tag(round),&case.payload(round),Wait::For(WAIT_TICKS));
            if case.success(round){result.unwrap();}else{assert_eq!(result,Err(Error::new(ErrorCode::TimeoutNotSubmitted)));}
            assert_eq!(gate::queue_inspect(QUEUE).unwrap(),case.queued_after(round));
            for rank in 1..DEPTH{
                state.incoming.fill(0xCC);let r=gate::queue_receive(QUEUE,&mut state.incoming[..64],Wait::Poll).unwrap();
                assert_eq!(r.len,3);packet(&state.incoming,Case::filler_tag(round,rank),&Case::filler(round,rank));
            }
            if case.success(round){state.incoming.fill(0xCC);let r=gate::queue_receive(QUEUE,&mut state.incoming[..64],Wait::Poll).unwrap();assert_eq!(r.len,3);packet(&state.incoming,case.tag(round),&case.payload(round));}
            state.line.fill(0xCC);assert_eq!(gate::queue_receive(QUEUE,&mut state.line[..64],Wait::Poll),Err(Error::new(ErrorCode::TimedOut)));assert!(state.line.iter().all(|b|*b==0xCC));
        }else{
            let result=receive(case,&mut state.incoming[..64],Wait::For(WAIT_TICKS));
            if case.success(round){assert_eq!(result.unwrap(),3);received(case,&state.incoming,round);}
            else{
                assert_eq!(result,Err(Error::new(ErrorCode::TimedOut)));assert!(state.incoming.iter().all(|b|*b==0xCC));
                assert_eq!(receive(case,&mut state.line[..64],Wait::Poll).unwrap(),3);received(case,&state.line,round);assert!(state.incoming.iter().all(|b|*b==0xCC));
            }
            state.line.fill(0xCC);assert_eq!(receive(case,&mut state.line[..64],Wait::Poll),Err(Error::new(ErrorCode::TimedOut)));assert!(state.line.iter().all(|b|*b==0xCC));
        }
    }
    #[cfg(feature="queue-pressure")]
    gate::clock_now(CLOCK).unwrap();
    }
    if case.kind()==Kind::Log{let stats=gate::log_inspect(LOG).unwrap();assert_eq!((stats.queued,stats.sent,stats.received,stats.dropped),(0,2*repeats as u32,2*repeats as u32,0));}
    let _=gate::call(gate::PROBE_RESULT,0,0,0);loop{core::hint::spin_loop();}
}
pub fn verified()->bool{
    #[cfg(feature="queue-pressure")]
    return pressure_verified();
    #[cfg(not(feature="queue-pressure"))]
    {
    let(stats,pending)=gate::probe_wait_snapshot();let(queues,copies)=gate::queue_wrap_storage();
    free(|cs|{
        let state=STATE.borrow(cs).borrow();let case=state.case;let clock=state.clock;
        let filled=if case.kind()==Kind::Send{DEPTH*2}else{0};let consumed=if case.kind()==Kind::Send{case.totals()as usize-2}else{case.timed_out()as usize};
        let mut valid=state.registered==2&&state.filled==filled&&state.consumed==consumed&&state.empty==2&&state.deferred==usize::from(case.0%3==1)
            &&clock.valid&&clock.wraps==1&&clock.last==now()&&clock.ticks>15&&crate::timer::systick::seed_count()==1
            &&state.plans[0].registered>=WRAP_SEED&&state.plans[0].deadline<WAIT_TICKS&&queues==[0,0]&&copies
            &&stats.started==2&&stats.granted==2-case.timed_out()&&stats.timed_out==case.timed_out()&&stats.failed==0&&stats.cancelled==0&&pending==0;
        hprintln!("QUEUE_WRAP_CLOCK seed={} ticks={} wraps={} last={} seeds={}",WRAP_SEED,clock.ticks,clock.wraps,clock.last,crate::timer::systick::seed_count());
        for round in 0..2{
            let p=state.plans[round];let ok=plan_valid(case,round,p);
            valid&=ok;
            hprintln!("QUEUE_WRAP_RESULT round={} operation={} edge={} registered={} deadline={} event={} peer={} delivered={} selected={} status={} value={} pending_before={} queued_after={} copied={} cleared={} completions={} duplicate={} old={} valid={}",
                round,case.operation(),case.edge(round),p.registered,p.deadline,p.event,p.peer.unwrap_or(0),p.delivered.unwrap_or(0),p.selected.unwrap_or(0),p.status,p.value,p.pending_before,p.queued_after,p.copied,p.cleared,p.unblocks,p.duplicates,p.old,ok);
        }
        hprintln!("QUEUE_WRAP_SUMMARY selector={} phases=2 started={} granted={} timed_out={} failed={} cancelled={} pending={} queue={} log={} copies_zero={} filled={} consumed={} empty={} deferred={} messages={} valid={}",
            case.0,stats.started,stats.granted,stats.timed_out,stats.failed,stats.cancelled,pending,queues[0],queues[1],copies,state.filled,state.consumed,state.empty,state.deferred,case.totals(),valid);valid
    })
    }
}

fn plan_valid(case:Case,round:usize,p:Plan)->bool{
    p.unblocks==1&&p.woken&&p.peer==Some(p.event)&&p.delivered==Some(if case.success(round){p.event}else{p.deadline})
        &&p.selected.is_some_and(|tick|reached(tick,p.deadline.wrapping_add(5)))&&p.status==case.status(round)&&p.value==case.value(round)
        &&p.pending_before==usize::from(case.edge(round)!=1)&&p.queued_after==case.queued_after(round)&&p.copied&&p.cleared&&p.duplicates==1&&p.old==round
}

#[cfg(feature="queue-pressure")]
fn checkpoint(state:&mut State,stats:WaitStats,pending:usize){
    let case=state.case;let pair=state.pressure.pairs;let count=pair as u32+1;
    assert!(pair<crate::queue_pressure_case::REPEATS);
    assert_eq!(gate::queue_wrap_storage(),([0,0],true));
    assert_eq!((stats.started,stats.granted,stats.timed_out,stats.failed,stats.cancelled,pending),
        (2*count,(2-case.timed_out())*count,case.timed_out()*count,0,0,0));
    assert_eq!((state.registered,state.filled,state.consumed,state.empty,state.deferred),
        (2,if case.kind()==Kind::Send{16}else{0},if case.kind()==Kind::Send{case.totals()as usize-2}else{case.timed_out()as usize},2,usize::from(case.0%3==1)));
    assert_eq!(state.pressure.cross_old,pair);
    assert!(state.clock.valid&&state.clock.wraps==1&&state.clock.last==now());
    if pair==0{
        let first=(state.plans[0].registered,state.plans[0].deadline);
        assert!(first.0>=WRAP_SEED&&first.1<WAIT_TICKS);state.pressure.first=Some(first);
    }
    for round in 0..2{
        let p=state.plans[round];let valid=plan_valid(case,round,p);assert!(valid);
        hprintln!("QUEUE_PRESSURE_RESULT round={} operation={} edge={} registered={} deadline={} event={} peer={} delivered={} selected={} status={} value={} pending_before={} queued_after={} copied={} cleared={} completions={} duplicate={} old={} valid={}",
            pair*2+round,case.operation(),case.edge(round),p.registered,p.deadline,p.event,p.peer.unwrap_or(0),p.delivered.unwrap_or(0),p.selected.unwrap_or(0),p.status,p.value,p.pending_before,p.queued_after,p.copied,p.cleared,p.unblocks,p.duplicates,p.old,valid);
    }
    hprintln!("QUEUE_PRESSURE_PAIR pair={} started={} granted={} timed_out={} pending=0 queue=0 log=0 copies_zero=true cross_old={} valid=true",
        pair,stats.started,stats.granted,stats.timed_out,state.pressure.cross_old);
    state.pressure.pairs+=1;state.pressure.previous=state.plans[1].ticket;
    state.pressure.filled+=state.filled;state.pressure.consumed+=state.consumed;state.pressure.empty+=state.empty;
    state.pressure.deferred+=state.deferred;state.pressure.messages+=case.totals();
    // Reset observer records only; kernel identities, waits, queues and clock persist.
    state.plans=[Plan::new();2];state.registered=0;state.filled=0;state.consumed=0;state.empty=0;state.deferred=0;
}

#[cfg(feature="queue-pressure")]
fn pressure_verified()->bool{
    let(stats,pending)=gate::probe_wait_snapshot();let(queues,copies)=gate::queue_wrap_storage();
    free(|cs|{
        let state=STATE.borrow(cs).borrow();let c=state.case;let p=&state.pressure;let n=crate::queue_pressure_case::REPEATS;
        let valid=p.pairs==n&&state.registered==0&&state.plans.iter().all(|p|p.frame==0)&&p.cross_old==n-1
            &&p.first.is_some_and(|(registered,deadline)|registered>=WRAP_SEED&&deadline<WAIT_TICKS)
            &&state.clock.valid&&state.clock.wraps==1&&state.clock.last==now()&&crate::timer::systick::seed_count()==1
            &&stats.started==2*n as u32&&stats.granted==(2-c.timed_out())*n as u32&&stats.timed_out==c.timed_out()*n as u32
            &&stats.failed==0&&stats.cancelled==0&&pending==0&&queues==[0,0]&&copies
            &&p.filled==if c.kind()==Kind::Send{16*n}else{0}
            &&p.consumed==if c.kind()==Kind::Send{(c.totals()as usize-2)*n}else{c.timed_out()as usize*n}
            &&p.empty==2*n&&p.deferred==usize::from(c.0%3==1)*n&&p.messages==c.totals()*n as u32;
        hprintln!("QUEUE_WRAP_CLOCK seed={} ticks={} wraps={} last={} seeds={}",WRAP_SEED,state.clock.ticks,state.clock.wraps,state.clock.last,crate::timer::systick::seed_count());
        hprintln!("QUEUE_PRESSURE_SUMMARY selector={} pairs={} phases={} started={} granted={} timed_out={} failed={} cancelled={} pending={} queue={} log={} copies_zero={} filled={} consumed={} empty={} deferred={} messages={} cross_old={} valid={}",
            c.0,p.pairs,2*p.pairs,stats.started,stats.granted,stats.timed_out,stats.failed,stats.cancelled,pending,queues[0],queues[1],copies,p.filled,p.consumed,p.empty,p.deferred,p.messages,p.cross_old,valid);valid
    })
}
