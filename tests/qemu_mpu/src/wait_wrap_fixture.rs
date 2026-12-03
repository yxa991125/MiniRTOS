//! Signal completion records and scheduler sleep are observed separately.
use crate::{app_state::CommandPrivate,cnc_state::SenderPrivate,wait_wrap_case::{Case,WAIT_TICKS,WRAP_SEED},
    rpc_deadline_case::TickAudit,task::{diagnostics::{TraceEvent,TraceEventKind},
        domain::{Domain,F411_DOMAINS,TaskPrivilege,TaskSpec,reached},image::BootImage,protection as gate,scheduler,
        service_policy::{Handle,MAX_SERVICE_OBJECTS,ObjectKind,Operation,PolicyBuilder},
        syscall_abi::{self as abi,Error,ErrorCode,Operation as Call},tcb::TaskState,
        wait::{Wait,Ticket,WaitKey,WaitKind,WaitStats}}};
use core::{cell::RefCell,sync::atomic::{AtomicU32,Ordering}};
use cortex_m::interrupt::{free,Mutex};
use cortex_m_semihosting::hprintln;
const SIGNAL:Handle=Handle::from_raw(0xC001_0100);
const CLOCK:Handle=Handle::from_raw(0xC001_0701);
static RELEASE:AtomicU32=AtomicU32::new(0);
static BLOCKER_STACK:crate::trusted_stack::OnceStack<512>=crate::trusted_stack::OnceStack::new();
#[derive(Clone,Copy)]
struct Plan{frame:usize,registered:u32,deadline:u32,event:u32,completed:Option<u32>,selected:Option<u32>,
    status:u32,value:u32,wakes:usize,ticket:Option<Ticket>,peer:Option<u32>,last_peer:u32,gives:usize,
    pending_before:usize,token_first:bool,duplicate:usize,old:usize,pre:usize,ready:usize,woken:bool}
impl Plan{const fn new()->Self{Self{frame:0,registered:0,deadline:0,event:0,completed:None,selected:None,status:0,value:0,
    wakes:0,ticket:None,peer:None,last_peer:0,gives:0,pending_before:0,token_first:false,duplicate:0,old:0,pre:0,ready:0,woken:false}}}
#[cfg(feature="wait-pressure")]
struct Pressure{pairs:usize,previous:Option<Ticket>,cross:usize,gives:usize,coalesced:usize,immediate:usize,
    sleep_wakes:usize,pre:usize,ready:usize,deferred:usize,first:Option<(u32,u32)>}
struct State{case:Case,plans:[Plan;2],registered:usize,clock:TickAudit,immediate:usize,deferred:usize,
    #[cfg(feature="wait-pressure")]
    pressure:Pressure,
}
static STATE:Mutex<RefCell<State>>=Mutex::new(RefCell::new(State{case:Case(0),plans:[Plan::new();2],registered:0,
    clock:TickAudit::from_seed(WRAP_SEED),immediate:0,deferred:0,
    #[cfg(feature="wait-pressure")]
    pressure:Pressure{pairs:0,previous:None,cross:0,gives:0,coalesced:0,immediate:0,sleep_wakes:0,pre:0,ready:0,deferred:0,first:None},
}));
fn now()->u32{crate::timer::systick::now()}
fn word(address:usize)->u32{unsafe{(address as *const u32).read_volatile()}}
fn key()->WaitKey{WaitKey{object:0,kind:WaitKind::Signal}}
fn request(frame:usize,pid:usize,op:Call)->abi::Request{
    let Some(TaskPrivilege::Protected(d))=scheduler::task_privilege(pid)else{panic!("wait observer caller")};
    assert!(!d.allows_fpu()&&frame&7==0&&d.stack_contains(frame,32));assert_eq!(word(frame),op.selector());
    let address=word(frame+8)as usize;let len=op.request_bytes();assert_eq!(word(frame+12)as usize,len);
    if len==0{assert_eq!(address,0);}else{assert!(d.writable(address,len));}
    let mut bytes=[0;abi::MAX_REQUEST_BYTES];for(i,b)in bytes[..len].iter_mut().enumerate(){*b=unsafe{((address+i)as *const u8).read_volatile()};}
    abi::Request::decode(op,&bytes[..len]).unwrap()
}
pub fn select(){
    let mut buffer=[0xA5u8;128];let mut block=[buffer.as_mut_ptr()as usize,buffer.len()];
    let result=unsafe{cortex_m_semihosting::syscall1(cortex_m_semihosting::nr::GET_CMDLINE,block.as_mut_ptr()as usize)};
    assert_eq!(result,0);assert_eq!(block[0],buffer.as_mut_ptr()as usize);assert!(block[1]<buffer.len()&&buffer[block[1]]==0);
    let case=Case::parse(&buffer[..block[1]]).expect("invalid wait wrap selector");free(|cs|STATE.borrow(cs).borrow_mut().case=case);
    #[cfg(not(feature="wait-pressure"))]
    hprintln!("WAIT_WRAP_START selector={} kind={} operation={} seed={}",case.0,case.name(),case.operation(),WRAP_SEED);
    #[cfg(feature="wait-pressure")]
    hprintln!("WAIT_PRESSURE_START selector={} kind={} operation={} repeats={} phases={} seed={} cycles={}",
        case.0,case.name(),case.operation(),repeats(),crate::wait_pressure_case::PHASES,WRAP_SEED,crate::wait_pressure_case::CYCLES);
}
#[inline(never)]
fn policy()->gate::ServicePolicy{
    let sleep=free(|cs|STATE.borrow(cs).borrow().case.sleep());let mut b=PolicyBuilder::<MAX_SERVICE_OBJECTS,8>::new();
    b.define(1,ObjectKind::Clock).unwrap();for pid in 1..=2{b.grant(pid,CLOCK,Operation::ClockSleep).unwrap();}
    #[cfg(feature="wait-pressure")]
    b.grant(2,CLOCK,Operation::ClockNow).unwrap();
    if !sleep{b.define(0,ObjectKind::Signal).unwrap();b.grant(1,SIGNAL,Operation::SignalGive).unwrap();b.grant(2,SIGNAL,Operation::SignalWait).unwrap();}
    b.finish()
}
#[inline(never)]
fn images(){
    let mut domains=[F411_DOMAINS[0],F411_DOMAINS[1]];for d in &mut domains{d.permissions=Domain::PROBE;}
    let images=unsafe{[BootImage::zeroed(domains[0],0,peer).unwrap(),BootImage::zeroed(domains[1],2,client).unwrap()]};
    let pids=scheduler::preview_boot_images(&images).unwrap();assert_eq!(pids,[1,2]);gate::create_boot_system(&images,&pids,policy(),&[]).unwrap();
    let index=free(|cs|STATE.borrow(cs).borrow().case.0)as u32;
    unsafe{core::ptr::addr_of_mut!((*(images[0].layout().state.start as *mut SenderPrivate)).bridge_sequence).write(index);
        core::ptr::addr_of_mut!((*(images[1].layout().state.start as *mut CommandPrivate)).request_sequence).write(index);}
}
pub fn register(){let stack=BLOCKER_STACK.claim().unwrap();images();assert_eq!(scheduler::create_task_spec(TaskSpec::trusted(blocker,0,stack,1)).unwrap(),3);scheduler::set_trace_hook(Some(trace));}
fn blocker(_:usize)->!{loop{scheduler::block_current(None);while !reached(now(),RELEASE.load(Ordering::Relaxed)){
    #[cfg(feature="wait-pressure")]
    cortex_m::asm::wfi();
    #[cfg(not(feature="wait-pressure"))]
    core::hint::spin_loop();
}}}
fn trace(event:TraceEvent){
    if event.pid!=2{return;}
    free(|cs|{
        let mut state=STATE.borrow(cs).borrow_mut();let case=state.case;
        if event.kind==if case.sleep(){TraceEventKind::TaskSleep}else{TraceEventKind::TaskBlock}{
            let round=state.registered;assert!(round<2);let frame=cortex_m::register::psp::read()as usize;
            if case.sleep(){assert_eq!(event.aux,WAIT_TICKS as usize);assert_eq!(request(frame,2,Call::ClockSleep),abi::Request::ClockSleep(WAIT_TICKS));assert_eq!(word(frame+4),CLOCK.raw());}
            else{assert_eq!(request(frame,2,Call::SignalWait),abi::Request::SignalWait(Wait::For(WAIT_TICKS)));assert_eq!(word(frame+4),SIGNAL.raw());}
            let p=&mut state.plans[round];p.frame=frame;p.registered=event.tick;p.deadline=event.tick.wrapping_add(WAIT_TICKS);p.event=p.deadline.wrapping_add(case.edge(round)as u32);
            RELEASE.store(p.deadline.wrapping_add(5),Ordering::Relaxed);state.registered+=1;
        }else if state.registered!=0{
            let round=state.registered-1;let p=&mut state.plans[round];
            if event.kind==TraceEventKind::TimeoutExpire||event.kind==TraceEventKind::TaskUnblock{
                assert_eq!(event.kind,if case.sleep(){TraceEventKind::TimeoutExpire}else{TraceEventKind::TaskUnblock});
                if case.sleep(){assert_eq!(event.aux,p.deadline as usize);}
                p.wakes+=1;assert_eq!(p.wakes,1);assert!(p.completed.is_none());p.completed=Some(event.tick);p.status=word(p.frame);p.value=word(p.frame+4);
            }
            if event.kind==TraceEventKind::ContextSwitch&&p.completed.is_some()&&p.selected.is_none(){p.selected=Some(event.tick);}
        }
    });
}
pub fn on_tick(tick:u32){
    let exception:u32;unsafe{core::arch::asm!("mrs {0}, ipsr",out(reg)exception,options(nostack));}assert_eq!(exception,15);
    let(block,peer)=free(|cs|{
        let mut state=STATE.borrow(cs).borrow_mut();state.clock.observe(tick);if state.registered==0{return(false,false);}
        let sleep=state.case.sleep();let round=state.registered-1;let p=&mut state.plans[round];let block=tick==p.deadline.wrapping_sub(1);
        if sleep&&block{assert_eq!(scheduler::wait_wrap_task(),(TaskState::Sleeping,true,false,p.deadline,1,0));p.pre+=1;}
        if sleep&&tick==p.deadline.wrapping_add(1){assert_eq!(scheduler::wait_wrap_task(),(TaskState::Ready,false,true,0,0,1));assert_eq!(p.wakes,1);p.ready+=1;}
        let peer=!sleep&&tick==p.event&&!p.woken;if peer{p.woken=true;}(block,peer)
    });
    if block{assert!(scheduler::unblock_deferred(3));}if peer{assert!(scheduler::unblock_deferred(1));}
    if block||peer{scheduler::request_preemption_if_needed();}
}
pub fn defer_tick(tick:u32)->bool{free(|cs|{
    let mut state=STATE.borrow(cs).borrow_mut();if state.case.0!=1||state.registered!=1||tick!=state.plans[0].deadline{return false;}
    assert_eq!(state.deferred,0);assert_eq!(gate::probe_wait_snapshot().1,1);state.deferred=1;
    #[cfg(not(feature="wait-pressure"))]
    hprintln!("WAIT_WRAP_DEFER tick={} pending=1",tick);
    #[cfg(feature="wait-pressure")]
    hprintln!("WAIT_PRESSURE_DEFER pair={} tick={} pending=1",state.pressure.pairs,tick);
    true
})}
enum Kind{Main,Give,Poll,
    #[cfg(feature="wait-pressure")]
    Checkpoint,
}
pub struct Observed{kind:Kind,frame:usize,round:usize,tick:u32,stats:WaitStats,pending:usize,
    #[cfg(feature="wait-pressure")]
    token:bool,
}
pub fn before(sp:*mut u32,exc_return:u32)->Option<Observed>{
    let pid=scheduler::current_pid()?;if pid!=1&&pid!=2{return None;}let frame=sp as usize;
    let Some(TaskPrivilege::Protected(d))=scheduler::task_privilege(pid)else{return None;};if exc_return!=0xFFFF_FFFD||frame&7!=0||!d.stack_contains(frame,32){return None;}
    let op=abi::operation(word(frame)).ok()?;
    #[cfg(feature="wait-pressure")]
    if pid==2&&op==Call::ClockNow{
        assert_eq!((word(frame+4),word(frame+8),word(frame+12)),(CLOCK.raw(),0,0));
        let(stats,pending)=gate::probe_wait_snapshot();
        return Some(Observed{kind:Kind::Checkpoint,frame,round:0,tick:now(),stats,pending,token:gate::wait_wrap_storage().0});
    }
    let(kind,round)=free(|cs|{
        let state=STATE.borrow(cs).borrow();let case=state.case;
        if pid==1&&op==Call::SignalGive{assert!(!case.sleep());assert_eq!(request(frame,1,op),abi::Request::SignalGive);Some((Kind::Give,state.registered-1))}
        else if pid==2&&op==Call::SignalWait{
            let abi::Request::SignalWait(wait)=request(frame,2,op)else{unreachable!()};assert!(!case.sleep());
            Some(if wait==Wait::For(WAIT_TICKS){(Kind::Main,state.registered)}else{assert_eq!(wait,Wait::Poll);(Kind::Poll,state.registered-1)})
        }else if pid==2&&op==Call::ClockSleep{assert!(case.sleep());Some((Kind::Main,state.registered))}else{None}
    })?;let(stats,pending)=gate::probe_wait_snapshot();Some(Observed{kind,frame,round,tick:now(),stats,pending,
        #[cfg(feature="wait-pressure")]
        token:gate::wait_wrap_storage().0})
}
pub fn after(observed:Option<Observed>){
    let Some(o)=observed else{return;};let result=[word(o.frame),word(o.frame+4)];
    #[cfg(feature="wait-pressure")]
    if matches!(o.kind,Kind::Checkpoint){
        assert_eq!(result,[0,o.tick]);free(|cs|checkpoint(&mut STATE.borrow(cs).borrow_mut()));return;
    }
    free(|cs|{
        let mut state=STATE.borrow(cs).borrow_mut();let case=state.case;
        match o.kind{
            Kind::Main=>{
                assert_eq!(state.registered,o.round+1);
                if case.sleep(){assert_eq!(result,[0,0]);assert_eq!(gate::probe_wait_snapshot(),(o.stats,o.pending));assert_eq!(o.pending,0);assert_eq!(scheduler::wait_wrap_task(),(TaskState::Sleeping,true,false,state.plans[o.round].deadline,1,0));}
                else{
                    assert_eq!(gate::probe_wait_snapshot().1,1);state.plans[o.round].ticket=Some(gate::wait_wrap_ticket());
                    #[cfg(feature="wait-pressure")]
                    if o.round==0{if let Some(old)=state.pressure.previous{
                        let stats=gate::probe_wait_snapshot();let storage=gate::wait_wrap_storage();let task=scheduler::wait_wrap_task();
                        let frame:[u32;8]=core::array::from_fn(|i|word(o.frame+4*i));let ticket=gate::wait_wrap_ticket();assert_ne!(ticket,old);
                        assert!(gate::wait_wrap_stale(old,key()));
                        assert_eq!(gate::probe_wait_snapshot(),stats);assert_eq!(gate::wait_wrap_storage(),storage);assert_eq!(scheduler::wait_wrap_task(),task);
                        assert_eq!(frame,core::array::from_fn(|i|word(o.frame+4*i)));assert_eq!(gate::wait_wrap_ticket(),ticket);state.pressure.cross+=1;
                    }}
                    if o.round==1{
                        let before=gate::probe_wait_snapshot();let storage=gate::wait_wrap_storage();assert!(gate::wait_wrap_stale(state.plans[0].ticket.unwrap(),key()));
                        assert_eq!(gate::probe_wait_snapshot(),before);assert_eq!(gate::wait_wrap_storage(),storage);assert_eq!([word(o.frame),word(o.frame+4)],result);state.plans[1].old+=1;
                    }
                }
            }
            Kind::Give=>{
                assert_eq!(result,[0,0]);let p=&mut state.plans[o.round];assert_eq!(p.wakes,1);assert_eq!(gate::probe_wait_snapshot().1,0);
                let token=gate::wait_wrap_storage().0;
                if p.gives==0{
                    assert!(p.peer.is_none());p.peer=Some(o.tick);p.pending_before=o.pending;p.token_first=token;assert_eq!(token,!case.success(o.round));
                    let before=gate::probe_wait_snapshot();let storage=gate::wait_wrap_storage();let frame=[word(p.frame),word(p.frame+4)];
                    assert!(gate::wait_wrap_stale(p.ticket.unwrap(),key()));assert_eq!(gate::probe_wait_snapshot(),before);assert_eq!(gate::wait_wrap_storage(),storage);assert_eq!([word(p.frame),word(p.frame+4)],frame);p.duplicate+=1;
                }else{assert!(token);assert_eq!(gate::probe_wait_snapshot(),(o.stats,o.pending));}
                p.gives+=1;assert!(p.gives<=3);p.last_peer=o.tick;
                #[cfg(feature="wait-pressure")]
                {state.pressure.gives+=1;state.pressure.coalesced+=usize::from(o.token);}
            }
            Kind::Poll=>{
                assert_eq!(gate::probe_wait_snapshot(),(o.stats,o.pending));assert_eq!(result,if state.immediate%2==0{[0,0]}else{[8,0]});
                assert!(!gate::wait_wrap_storage().0);state.immediate+=1;
            }
            #[cfg(feature="wait-pressure")]
            Kind::Checkpoint=>unreachable!(),
        }
    });
}
fn peer(state:&'static mut SenderPrivate)->!{
    assert!(cortex_m::register::control::read().bits()&3==3);let case=Case::new(state.bridge_sequence as usize).unwrap();
    for _ in 0..if case.sleep(){0}else{2*repeats()}{gate::clock_sleep(CLOCK,1_000_000).unwrap();for _ in 0..3{gate::give_signal(SIGNAL).unwrap();}}
    loop{gate::clock_sleep(CLOCK,1_000_000).unwrap();}
}
fn client(state:&'static mut CommandPrivate)->!{
    assert!(cortex_m::register::control::read().bits()&3==3);let case=Case::new(state.request_sequence as usize).unwrap();
    for _ in 0..repeats(){
    for round in 0..2{
        if case.sleep(){gate::clock_sleep(CLOCK,WAIT_TICKS).unwrap();}
        else{
            let result=gate::wait_signal(SIGNAL,Wait::For(WAIT_TICKS));if case.success(round){result.unwrap();}else{assert_eq!(result,Err(Error::new(ErrorCode::TimedOut)));}
            gate::wait_signal(SIGNAL,Wait::Poll).unwrap();assert_eq!(gate::wait_signal(SIGNAL,Wait::Poll),Err(Error::new(ErrorCode::TimedOut)));
        }
    }
    #[cfg(feature="wait-pressure")]
    gate::clock_now(CLOCK).unwrap();
    }
    let _=gate::call(gate::PROBE_RESULT,0,0,0);loop{core::hint::spin_loop();}
}
pub fn verified()->bool{
    #[cfg(feature="wait-pressure")]
    return pressure_verified();
    #[cfg(not(feature="wait-pressure"))]
    {
    let(stats,pending)=gate::probe_wait_snapshot();let(token,copies)=gate::wait_wrap_storage();
    free(|cs|{
        let state=STATE.borrow(cs).borrow();let case=state.case;let clock=state.clock;let waits=case.waits();
        let mut valid=state.registered==2&&state.immediate==if case.sleep(){0}else{4}&&state.deferred==usize::from(case.0==1)
            &&clock.valid&&clock.wraps==1&&clock.last==now()&&clock.ticks>15&&crate::timer::systick::seed_count()==1
            &&state.plans[0].registered>=WRAP_SEED&&state.plans[0].deadline<WAIT_TICKS
            &&stats.started==waits&&stats.granted==waits-case.timed_out()&&stats.timed_out==case.timed_out()&&stats.failed==0&&stats.cancelled==0&&pending==0&&!token&&copies;
        if case.sleep(){valid&=scheduler::wait_wrap_task()==(TaskState::Running,false,false,0,0,0);}
        hprintln!("WAIT_WRAP_CLOCK seed={} ticks={} wraps={} last={} seeds={}",WRAP_SEED,clock.ticks,clock.wraps,clock.last,crate::timer::systick::seed_count());
        for round in 0..2{
            let p=state.plans[round];let ok=plan_valid(case,round,p);valid&=ok;
            hprintln!("WAIT_WRAP_RESULT round={} operation={} edge={} registered={} deadline={} event={} completed={} selected={} peer={} last_peer={} status={} value={} pending_before={} token_first={} gives={} duplicate={} old={} pre={} ready={} wakes={} valid={}",
                round,case.operation(),case.edge(round),p.registered,p.deadline,p.event,p.completed.unwrap_or(0),p.selected.unwrap_or(0),p.peer.unwrap_or(0),p.last_peer,p.status,p.value,p.pending_before,p.token_first,p.gives,p.duplicate,p.old,p.pre,p.ready,p.wakes,ok);
        }
        hprintln!("WAIT_WRAP_SUMMARY selector={} phases=2 started={} granted={} timed_out={} failed={} cancelled={} pending={} token={} copies_zero={} immediate={} sleep_wakes={} deferred={} valid={}",
            case.0,stats.started,stats.granted,stats.timed_out,stats.failed,stats.cancelled,pending,token,copies,state.immediate,case.wakes(),state.deferred,valid);valid
    })
    }
}

fn repeats()->usize{
    #[cfg(feature="wait-pressure")]
    return crate::wait_pressure_case::REPEATS;
    #[cfg(not(feature="wait-pressure"))]
    return 1;
}
fn plan_valid(case:Case,round:usize,p:Plan)->bool{
    let sleep=case.sleep();let completed=if sleep||!case.success(round){p.deadline}else{p.event};
    p.wakes==1&&p.completed==Some(completed)&&p.selected.is_some_and(|t|reached(t,p.deadline.wrapping_add(5)))&&p.status==case.status(round)&&p.value==0
        &&if sleep{p.pre==1&&p.ready==1&&p.peer.is_none()&&p.gives==0&&p.old==0&&p.duplicate==0}else{
            p.woken&&p.peer==Some(p.event)&&p.last_peer>=p.event&&p.selected.is_some_and(|t|reached(t,p.last_peer))&&p.gives==3
                &&p.pending_before==usize::from(case.edge(round)!=1)&&p.token_first==!case.success(round)&&p.duplicate==1&&p.old==round}
}

#[cfg(feature="wait-pressure")]
fn checkpoint(state:&mut State){
    let c=state.case;let pair=state.pressure.pairs;let count=pair as u32+1;
    assert!(pair<repeats());assert_eq!((state.registered,state.immediate,state.deferred),(2,if c.sleep(){0}else{4},usize::from(c.0==1)));
    let(s,pending)=gate::probe_wait_snapshot();assert_eq!(gate::wait_wrap_storage(),(false,true));
    assert_eq!(scheduler::wait_wrap_task(),(TaskState::Running,false,false,0,0,0));
    assert_eq!((s.started,s.granted,s.timed_out,s.failed,s.cancelled,pending),
        (c.waits()*count,(c.waits()-c.timed_out())*count,c.timed_out()*count,0,0,0));
    assert_eq!(state.pressure.cross,if c.sleep(){0}else{pair});
    assert_eq!((state.pressure.gives,state.pressure.coalesced),(c.gives()*count as usize,if c.sleep(){0}else{(2+c.timed_out()as usize)*count as usize}));
    assert!(state.clock.valid&&state.clock.wraps==1&&state.clock.last==now()&&crate::timer::systick::seed_count()==1);
    if pair==0{let p=state.plans[0];assert!(p.registered>=WRAP_SEED&&p.deadline<WAIT_TICKS);state.pressure.first=Some((p.registered,p.deadline));}
    for round in 0..2{
        let p=state.plans[round];let valid=plan_valid(c,round,p);assert!(valid);
        hprintln!("WAIT_PRESSURE_RESULT ordinal={} operation={} edge={} registered={} deadline={} event={} completed={} selected={} peer={} last_peer={} status={} value={} pending_before={} token_first={} gives={} duplicate={} old={} pre={} ready={} wakes={} valid={}",
            pair*2+round,c.operation(),c.edge(round),p.registered,p.deadline,p.event,p.completed.unwrap_or(0),p.selected.unwrap_or(0),p.peer.unwrap_or(0),p.last_peer,p.status,p.value,p.pending_before,p.token_first,p.gives,p.duplicate,p.old,p.pre,p.ready,p.wakes,valid);
    }
    hprintln!("WAIT_PRESSURE_PAIR pair={} started={} granted={} timed_out={} pending=0 token=false copies_zero=true current_running=true timeout_nodes=0 ready_nodes=0 gives={} coalesced={} cross_old={} valid=true",
        pair,s.started,s.granted,s.timed_out,state.pressure.gives,state.pressure.coalesced,state.pressure.cross);
    state.pressure.pairs+=1;state.pressure.previous=state.plans[1].ticket;state.pressure.immediate+=state.immediate;state.pressure.deferred+=state.deferred;
    for p in state.plans{if c.sleep(){state.pressure.sleep_wakes+=p.wakes;}state.pressure.pre+=p.pre;state.pressure.ready+=p.ready;}
    // Only validated observer records are reused; kernel tickets, timers and statistics persist.
    state.plans=[Plan::new();2];state.registered=0;state.immediate=0;state.deferred=0;
}

#[cfg(feature="wait-pressure")]
fn pressure_verified()->bool{
    let(s,pending)=gate::probe_wait_snapshot();let(token,copies)=gate::wait_wrap_storage();
    free(|cs|{
        let state=STATE.borrow(cs).borrow();let c=state.case;let p=&state.pressure;let n=repeats();
        let valid=p.pairs==n&&state.registered==0&&state.plans.iter().all(|p|p.frame==0)&&p.cross==if c.sleep(){0}else{n-1}
            &&p.first.is_some_and(|(r,d)|r>=WRAP_SEED&&d<WAIT_TICKS)
            &&state.clock.valid&&state.clock.wraps==1&&state.clock.last==now()&&crate::timer::systick::seed_count()==1
            &&s.started==c.waits()*n as u32&&s.granted==(c.waits()-c.timed_out())*n as u32&&s.timed_out==c.timed_out()*n as u32
            &&s.failed==0&&s.cancelled==0&&pending==0&&!token&&copies&&scheduler::wait_wrap_task()==(TaskState::Running,false,false,0,0,0)
            &&p.gives==c.gives()*n&&p.coalesced==if c.sleep(){0}else{(2+c.timed_out()as usize)*n}
            &&p.immediate==if c.sleep(){0}else{4*n}&&p.sleep_wakes==c.wakes()*n&&p.pre==c.wakes()*n&&p.ready==c.wakes()*n&&p.deferred==usize::from(c.0==1)*n;
        hprintln!("WAIT_WRAP_CLOCK seed={} ticks={} wraps={} last={} seeds={}",WRAP_SEED,state.clock.ticks,state.clock.wraps,state.clock.last,crate::timer::systick::seed_count());
        hprintln!("WAIT_PRESSURE_SUMMARY selector={} pairs={} phases={} started={} granted={} timed_out={} failed={} cancelled={} pending={} token={} copies_zero={} immediate={} sleep_wakes={} pre={} ready={} deferred={} gives={} coalesced={} cross_old={} valid={}",
            c.0,p.pairs,2*p.pairs,s.started,s.granted,s.timed_out,s.failed,s.cancelled,pending,token,copies,p.immediate,p.sleep_wakes,p.pre,p.ready,p.deferred,p.gives,p.coalesced,p.cross,valid);valid
    })
}
