//! Production RPC SVCs, actual Thread replies and explicitly deferred scanning.
use crate::{app_state::CommandPrivate,cnc_state::SenderPrivate,
    task::{diagnostics::{TraceEvent,TraceEventKind},domain::{Domain,F411_DOMAINS,TaskPrivilege,TaskSpec,reached},
        image::BootImage,protection as gate,scheduler,service_policy::{Handle,MAX_SERVICE_OBJECTS,ObjectKind,Operation,PolicyBuilder},
        syscall_abi::{self as abi,Error,ErrorCode,Operation as Call},wait::Wait},
    rpc_deadline_case::{Case,Program,COUNT,WAIT_TICKS}};
use core::{cell::RefCell,sync::atomic::{AtomicU32,Ordering}};
use cortex_m::interrupt::{Mutex,free};
use cortex_m_semihosting::hprintln;
const REQUEST:Handle=Handle::from_raw(0xC001_0200);
const REPLY:Handle=Handle::from_raw(0xC001_0201);
const CLOCK:Handle=Handle::from_raw(0xC001_0702);
const UNKNOWN:u32=u32::MAX;
static RELEASE:AtomicU32=AtomicU32::new(0);
static BLOCKER_STACK:crate::trusted_stack::OnceStack<512>=crate::trusted_stack::OnceStack::new();
#[derive(Clone,Copy)]
struct Plan {
    id:u32,frame:usize,output:usize,registered:u32,deadline:u32,event:u32,
    delivered:u32,selected:u32,status:u32,value:u32,reply_tick:u32,reply_status:u32,
    pending_before:usize,main:usize,duplicate:usize,old:usize,unblocks:usize,deferred:bool,woken:bool,
    #[cfg(feature="rpc-reply-pressure")]
    cross_old:usize,
    #[cfg(feature="rpc-reply-pressure")]
    cross_woken:bool,
}
impl Plan {
    const fn new()->Self {Self {id:0,frame:0,output:0,registered:UNKNOWN,deadline:UNKNOWN,event:UNKNOWN,
        delivered:UNKNOWN,selected:UNKNOWN,status:UNKNOWN,value:UNKNOWN,reply_tick:UNKNOWN,reply_status:UNKNOWN,
        pending_before:usize::MAX,main:0,duplicate:0,old:0,unblocks:0,deferred:false,woken:false,
        #[cfg(feature="rpc-reply-pressure")]
        cross_old:0,
        #[cfg(feature="rpc-reply-pressure")]
        cross_woken:false}}
}
#[cfg(feature="rpc-reply-pressure")]
struct Pressure {pairs:usize,previous:u32,cross_old:usize,deferred:usize,stale:u32,first:Option<(u32,u32)>}
struct State {
    plans:[Plan;COUNT],program:Program,registered:usize,deferred:usize,stale:u32,
    #[cfg(cortexos_case = "rpc-wrap")]
    clock:crate::rpc_deadline_case::TickAudit,
    #[cfg(feature="rpc-reply-pressure")]
    pressure:Pressure,
}
static STATE:Mutex<RefCell<State>>=Mutex::new(RefCell::new(State {
    plans:[Plan::new();COUNT],program:Program::full(),registered:0,deferred:0,stale:UNKNOWN,
    #[cfg(cortexos_case = "rpc-wrap")]
    clock:crate::rpc_deadline_case::TickAudit::new(),
    #[cfg(feature="rpc-reply-pressure")]
    pressure:Pressure{pairs:0,previous:0,cross_old:0,deferred:0,stale:0,first:None},
}));
#[cfg(cortexos_case = "rpc-wrap")]
pub fn select_wrap() {
    let mut buffer=[0xA5u8;128];
    let mut block=[buffer.as_mut_ptr() as usize,buffer.len()];
    let result=unsafe {cortex_m_semihosting::syscall1(
        cortex_m_semihosting::nr::GET_CMDLINE,block.as_mut_ptr() as usize)};
    assert_eq!(result,0);assert_eq!(block[0],buffer.as_mut_ptr() as usize);
    assert!(block[1]<buffer.len() && buffer[block[1]]==0);
    let program=Program::parse_wrap(&buffer[..block[1]]).expect("invalid RPC wrap selector");
    free(|cs|{let mut state=STATE.borrow(cs).borrow_mut();assert_eq!(state.registered,0);state.program=program;});
    #[cfg(not(feature="rpc-reply-pressure"))]
    hprintln!("RPC_WRAP_START selector={} first={} seed={}",program.first/2,program.first,crate::rpc_deadline_case::WRAP_SEED);
    #[cfg(feature="rpc-reply-pressure")]
    hprintln!("RPC_REPLY_PRESSURE_START selector={} first={} repeats={} phases={} seed={} cycles={} request_depth=8 reply_depth=1 payload=192",
        program.first/2,program.first,crate::rpc_reply_pressure_case::REPEATS,crate::rpc_reply_pressure_case::PHASES,
        crate::rpc_deadline_case::WRAP_SEED,crate::rpc_reply_pressure_case::CYCLES);
}
fn task_program(first:usize)->Program {
    if cfg!(cortexos_case = "rpc-wrap") {Program::wrapping(first/2).unwrap()}
    else {assert_eq!(first,0);Program::full()}
}
fn now()->u32 {crate::timer::systick::now()}
fn word(address:usize)->u32 {
    let mut bytes=[0;4];
    for (i,byte) in bytes.iter_mut().enumerate(){*byte=unsafe{((address+i) as *const u8).read_volatile()};}
    u32::from_le_bytes(bytes)
}
fn arguments(frame:usize,pid:usize,operation:Call)->abi::Request {
    let Some(TaskPrivilege::Protected(domain))=scheduler::task_privilege(pid) else {panic!("RPC observer caller");};
    assert!(!domain.allows_fpu() && frame&7==0 && domain.stack_contains(frame,32));
    assert_eq!(word(frame),operation.selector()); assert_eq!(word(frame+4),REPLY.raw());
    let len=operation.request_bytes(); let address=word(frame+8) as usize;
    assert_eq!(word(frame+12) as usize,len);
    assert!(domain.writable(address,len));
    let mut bytes=[0;abi::MAX_REQUEST_BYTES];
    for (i,byte) in bytes[..len].iter_mut().enumerate(){*byte=unsafe{((address+i) as *const u8).read_volatile()};}
    abi::Request::decode(operation,&bytes[..len]).unwrap()
}
pub fn register() {
    let mut server_domain=F411_DOMAINS[0];server_domain.permissions=Domain::PROBE;
    let mut client_domain=F411_DOMAINS[1];client_domain.permissions=Domain::PROBE;
    let images=unsafe{[
        BootImage::zeroed(server_domain,0,server).unwrap(),
        BootImage::zeroed(client_domain,2,client).unwrap(),
    ]};
    let pids=scheduler::preview_boot_images(&images).unwrap();assert_eq!(pids,[1,2]);
    let mut b=PolicyBuilder::<MAX_SERVICE_OBJECTS,8>::new();
    for (slot,kind) in [(0,ObjectKind::MessageQueue),(1,ObjectKind::MessageQueue),(2,ObjectKind::Clock)] {b.define(slot,kind).unwrap();}
    b.grant(1,REQUEST,Operation::RpcAccept).unwrap();b.grant(1,REPLY,Operation::RpcReply).unwrap();
    b.grant(1,CLOCK,Operation::ClockSleep).unwrap();
    b.grant(2,REQUEST,Operation::RpcSubmit).unwrap();b.grant(2,REPLY,Operation::RpcWait).unwrap();
    #[cfg(feature="rpc-reply-pressure")]
    b.grant(2,CLOCK,Operation::ClockNow).unwrap();
    gate::create_boot_system_with_rpc(&images,&pids,b.finish(),&[
        gate::ChannelSpec{slot:0,depth:8,max_payload:192},gate::ChannelSpec{slot:1,depth:1,max_payload:192},
    ],&[gate::RpcSpec{request:0,reply:1,server:1,clients:1<<2}]).unwrap();
    // Copy the selector into each arena before either protected entry can run.
    // Task-side code must not read the trusted observer's kernel-RAM state.
    let first=free(|cs|STATE.borrow(cs).borrow().program.first) as u32;
    unsafe {
        core::ptr::addr_of_mut!((*(images[0].layout().state.start as *mut SenderPrivate)).bridge_sequence).write(first);
        core::ptr::addr_of_mut!((*(images[1].layout().state.start as *mut CommandPrivate)).request_sequence).write(first);
    }
    assert_eq!(scheduler::create_task_spec(TaskSpec::trusted(blocker,0,BLOCKER_STACK.claim().unwrap(),1)).unwrap(),3);
    scheduler::set_trace_hook(Some(trace));
}
fn blocker(_:usize)->! {
    loop {
        scheduler::block_current(None);
        while !reached(now(),RELEASE.load(Ordering::Relaxed)){
            #[cfg(feature="rpc-reply-pressure")]
            cortex_m::asm::wfi();
            #[cfg(not(feature="rpc-reply-pressure"))]
            core::hint::spin_loop();
        }
    }
}
fn trace(event:TraceEvent) {
    if event.pid!=2{return;}
    free(|cs|{
        let mut state=STATE.borrow(cs).borrow_mut();
        if event.kind==TraceEventKind::TaskBlock {
            assert!(state.registered<state.program.phases());
            let index=state.program.first+state.registered;let case=Case::new(index).unwrap();
            let frame=cortex_m::register::psp::read() as usize;
            let abi::Request::RpcWait{id,address,capacity,wait}=arguments(frame,2,Call::RpcWait) else {unreachable!()};
            assert_eq!((capacity,wait),(200,Wait::For(WAIT_TICKS)));
            let Some(TaskPrivilege::Protected(domain))=scheduler::task_privilege(2) else {unreachable!()};
            let output=address;assert!(domain.writable(output,200));
            if index>state.program.first {assert!(id>state.plans[index-1].id && state.plans[index-1].selected!=UNKNOWN);}
            #[cfg(feature="rpc-reply-pressure")]
            assert_eq!(id,crate::rpc_reply_pressure_case::id(state.pressure.pairs,state.registered));
            let p=&mut state.plans[index];
            p.id=id;p.frame=frame;p.output=output;p.registered=event.tick;
            p.deadline=event.tick.wrapping_add(WAIT_TICKS);p.event=case.event(p.deadline);
            RELEASE.store(p.deadline.wrapping_add(5),Ordering::Relaxed);state.registered+=1;
        } else if state.registered!=0 {
            let index=state.program.first+state.registered-1;let p=&mut state.plans[index];
            if event.kind==TraceEventKind::TaskUnblock {
                p.unblocks+=1;assert_eq!(p.unblocks,1);assert_eq!(p.delivered,UNKNOWN);
                p.delivered=event.tick;p.status=word(p.frame);p.value=word(p.frame+4);
            }
            if event.kind==TraceEventKind::ContextSwitch && p.delivered!=UNKNOWN && p.selected==UNKNOWN {p.selected=event.tick;}
        }
    });
}
pub fn on_tick(tick:u32) {
    #[cfg(cortexos_case = "rpc-wrap")]
    {
        let exception:u32;
        unsafe {core::arch::asm!("mrs {0}, ipsr",out(reg) exception,options(nostack));}
        assert_eq!(exception,15);
        free(|cs|STATE.borrow(cs).borrow_mut().clock.observe(tick));
    }
    let (block,server)=free(|cs|{
        let mut state=STATE.borrow(cs).borrow_mut();if state.registered==0{return(false,false);}
        let i=state.program.first+state.registered-1;
        #[cfg(feature="rpc-reply-pressure")]
        let cross=state.pressure.pairs!=0&&i==state.program.first;
        let p=&mut state.plans[i];
        let block=tick==p.deadline.wrapping_sub(1);
        let server=tick==p.event&&!p.woken;if server{p.woken=true;}
        #[cfg(feature="rpc-reply-pressure")]
        let server=server||if cross&&tick==p.deadline.wrapping_sub(2){assert!(!p.cross_woken);p.cross_woken=true;true}else{false};
        (block,server)
    });
    if block {assert!(scheduler::unblock_deferred(3));}
    if server {assert!(scheduler::unblock_deferred(1));}
    if block||server {scheduler::request_preemption_if_needed();}
}
pub fn defer_tick(tick:u32)->bool {
    free(|cs|{
        let mut state=STATE.borrow(cs).borrow_mut();if state.registered==0{return false;}
        let i=state.program.first+state.registered-1;let p=&mut state.plans[i];
        if Case::new(i).unwrap().edge()!=0 || tick!=p.deadline{return false;}
        assert!(!p.deferred);assert_eq!(gate::probe_wait_snapshot().1,1);
        p.deferred=true;state.deferred+=1;
        #[cfg(not(feature="rpc-reply-pressure"))]
        hprintln!("RPC_DEADLINE_DEFER index={} tick={} pending=1",i,tick);
        #[cfg(feature="rpc-reply-pressure")]
        hprintln!("RPC_REPLY_PRESSURE_DEFER pair={} index={} tick={} pending=1",state.pressure.pairs,i,tick);
        true
    })
}
enum ObservedKind {Main,Duplicate,Old,Counter,
    #[cfg(feature="rpc-reply-pressure")]
    CrossOld,
    #[cfg(feature="rpc-reply-pressure")]
    Checkpoint,
}
pub struct Observed {frame:usize,index:usize,kind:ObservedKind,tick:u32,pending:usize,
    #[cfg(feature="rpc-reply-pressure")]
    saved:Option<[u32;8]>,
}
pub fn before(sp:*mut u32,exc_return:u32)->Option<Observed> {
    let pid=scheduler::current_pid()?;
    let frame=sp as usize;
    let Some(TaskPrivilege::Protected(domain))=scheduler::task_privilege(pid) else {return None;};
    if exc_return!=0xFFFF_FFFD || frame&7!=0 || !domain.stack_contains(frame,32){return None;}
    if pid==2 && word(frame)==gate::PROBE_WAIT_STATS && word(frame+4)==7 {
        return Some(Observed{frame,index:0,kind:ObservedKind::Counter,tick:now(),pending:0,
            #[cfg(feature="rpc-reply-pressure")]
            saved:None});
    }
    #[cfg(feature="rpc-reply-pressure")]
    if pid==2 && word(frame)==Call::ClockNow.selector(){
        assert_eq!((word(frame+4),word(frame+8),word(frame+12)),(CLOCK.raw(),0,0));
        return Some(Observed{frame,index:0,kind:ObservedKind::Checkpoint,tick:now(),pending:0,saved:None});
    }
    if pid!=1 || word(frame)!=Call::RpcReply.selector(){return None;}
    let abi::Request::RpcReply{id,..}=arguments(frame,1,Call::RpcReply) else {unreachable!()};
    let pending=gate::probe_wait_snapshot().1;
    free(|cs|{
        let state=STATE.borrow(cs).borrow();assert!(state.registered>0);
        let index=state.program.first+state.registered-1;let p=state.plans[index];
        let kind=if id==p.id {if p.main==0 {ObservedKind::Main}else{ObservedKind::Duplicate}} else {
            if Case::new(index).unwrap().recovery() && id==state.plans[index-1].id {ObservedKind::Old}
            else {
                #[cfg(feature="rpc-reply-pressure")]
                {
                    assert!(index==state.program.first&&state.pressure.previous!=0&&id==state.pressure.previous);
                    cross_unchanged(&state,p);ObservedKind::CrossOld
                }
                #[cfg(not(feature="rpc-reply-pressure"))]
                {panic!("unexpected old RPC reply");}
            }
        };
        #[cfg(feature="rpc-reply-pressure")]
        let saved=if matches!(kind,ObservedKind::CrossOld){Some(core::array::from_fn(|i|word(p.frame+4*i)))}else{None};
        Some(Observed{frame,index,kind,tick:now(),pending,
            #[cfg(feature="rpc-reply-pressure")]
            saved})
    })
}
pub fn after(observed:Option<Observed>) {
    let Some(o)=observed else {return;};let status=word(o.frame);
    if matches!(o.kind,ObservedKind::Counter) {free(|cs|STATE.borrow(cs).borrow_mut().stale=status);return;}
    #[cfg(feature="rpc-reply-pressure")]
    if matches!(o.kind,ObservedKind::Checkpoint){
        assert_eq!((status,word(o.frame+4)),(0,o.tick));
        free(|cs|checkpoint(&mut STATE.borrow(cs).borrow_mut()));return;
    }
    free(|cs|{
        let mut state=STATE.borrow(cs).borrow_mut();let p=&mut state.plans[o.index];
        match o.kind {
            ObservedKind::Main=>{p.main+=1;p.reply_tick=o.tick;p.reply_status=status;p.pending_before=o.pending;}
            ObservedKind::Duplicate=>{assert_eq!(status,18);p.duplicate+=1;}
            ObservedKind::Old=>{
                assert_eq!(status,18);assert_eq!(o.pending,1);assert_eq!(gate::probe_wait_snapshot().1,1);
                assert_eq!(p.delivered,UNKNOWN);
                for i in 0..200 {assert_eq!(unsafe{((p.output+i) as *const u8).read_volatile()},0xCC);}
                p.old+=1;
            }
            ObservedKind::Counter=>unreachable!(),
            #[cfg(feature="rpc-reply-pressure")]
            ObservedKind::CrossOld=>{
                assert_eq!(status,18);assert_eq!(o.pending,1);assert_eq!(gate::probe_wait_snapshot().1,1);
                assert_eq!(p.delivered,UNKNOWN);
                for i in 0..200 {assert_eq!(unsafe{((p.output+i) as *const u8).read_volatile()},0xCC);}
                p.cross_old+=1;state.pressure.cross_old+=1;
                cross_unchanged(&state,state.plans[o.index]);
                assert_eq!(o.saved,Some(core::array::from_fn(|i|word(state.plans[o.index].frame+4*i))));
            }
            #[cfg(feature="rpc-reply-pressure")]
            ObservedKind::Checkpoint=>unreachable!(),
        }
    });
}
fn server(state:&'static mut SenderPrivate)->! {
    let program=task_program(state.bridge_sequence as usize);
    let mut packet=[0;204];let mut previous=None;
    #[cfg(feature="rpc-reply-pressure")]
    let mut previous_pair=None;
    for _ in 0..repeats(){
    for index in program.first..program.end {
        let case=Case::new(index).unwrap();
        let request=gate::rpc_accept(REQUEST,&mut packet,Wait::Forever).unwrap();
        assert_eq!(request.opcode,64+index as u32);assert_eq!(request.payload(&packet).unwrap(),&[index as u8,0x5C]);
        state.bridge_sequence+=1;
        gate::clock_sleep(CLOCK,1_000_000).unwrap();
        #[cfg(feature="rpc-reply-pressure")]
        if !case.recovery(){if let Some(id)=previous_pair{
            assert_eq!(gate::rpc_reply(REPLY,id,&[0xCE;16]),Err(Error::new(ErrorCode::StaleRequest)));
            gate::clock_sleep(CLOCK,1_000_000).unwrap();
        }}
        if case.recovery(){
            assert_eq!(gate::rpc_reply(REPLY,previous.unwrap(),&[0xED;16]),Err(Error::new(ErrorCode::StaleRequest)));
        } else {previous=Some(request.id);}
        let mut payload=[0;8];let len=crate::rpc_deadline_case::payload(case,state.bridge_sequence,&mut payload);
        let result=gate::rpc_reply(REPLY,request.id,&payload[..len]);
        if case.success(){result.unwrap();}else{assert_eq!(result,Err(Error::new(ErrorCode::StaleRequest)));}
        assert_eq!(gate::rpc_reply(REPLY,request.id,&[0xDD;16]),Err(Error::new(ErrorCode::StaleRequest)));
        #[cfg(feature="rpc-reply-pressure")]
        if case.recovery(){previous_pair=Some(request.id);}
    }
    }
    assert_eq!(state.bridge_sequence,(program.first+program.phases()*repeats()) as u32);
    loop {gate::clock_sleep(CLOCK,1_000_000).unwrap();}
}
fn client(state:&'static mut CommandPrivate)->! {
    let program=task_program(state.request_sequence as usize);
    let mut previous=0;
    for pair in 0..repeats(){
    for index in program.first..program.end {
        let case=Case::new(index).unwrap();state.incoming.fill(0xCC);
        let id=gate::rpc_submit(REQUEST,64+index as u32,&[index as u8,0x5C],Wait::Poll).unwrap();
        assert!(id.raw()>previous);previous=id.raw();
        let result=gate::rpc_wait_reply(REPLY,id,&mut state.incoming,Wait::For(WAIT_TICKS));
        if case.success(){
            let reply=result.unwrap();assert_eq!(reply.tag,id.raw());
            let mut expected=[0;8];let len=crate::rpc_deadline_case::payload(case,(index+pair*program.phases()+1) as u32,&mut expected);
            assert_eq!(reply.payload(&state.incoming).unwrap(),&expected[..len]);
            assert!(state.incoming[8+len..].iter().all(|b|*b==0xCC));
        } else {
            assert_eq!(result,Err(Error::detail(ErrorCode::OutcomeUnknown,id.raw())));
            assert!(state.incoming.iter().all(|b|*b==0xCC));
        }
        state.incoming.fill(0xCC);
        assert_eq!(gate::rpc_wait_reply(REPLY,id,&mut state.incoming,Wait::Poll).map_err(|e|e.code),Err(ErrorCode::StaleRequest));
        assert!(state.incoming.iter().all(|b|*b==0xCC));
    }
    #[cfg(feature="rpc-reply-pressure")]
    {
        assert_eq!(gate::call(gate::PROBE_WAIT_STATS,7,0,0),crate::rpc_reply_pressure_case::stale(pair,program.timed_out()));
        gate::clock_now(CLOCK).unwrap();
    }
    }
    #[cfg(not(feature="rpc-reply-pressure"))]
    assert_eq!(gate::call(gate::PROBE_WAIT_STATS,7,0,0),program.stale());
    let _=gate::call(gate::PROBE_RESULT,0,0,0);
    loop{core::hint::spin_loop();}
}
pub fn verified()->bool {
    #[cfg(feature="rpc-reply-pressure")]
    return pressure_verified();
    #[cfg(not(feature="rpc-reply-pressure"))]
    {
    let valid=free(|cs|{
        let state=STATE.borrow(cs).borrow();let program=state.program;
        let mut all=state.registered==program.phases()&&state.deferred==program.deferred();
        #[cfg(cortexos_case = "rpc-wrap")]
        {
            let clock=state.clock;let p=state.plans[program.first];
            let seeds=crate::timer::systick::seed_count();
            let valid=seeds==1&&clock.valid&&clock.wraps==1&&clock.ticks>10
                &&clock.last==now()&&p.registered>=crate::rpc_deadline_case::WRAP_SEED
                &&p.deadline<WAIT_TICKS&&state.plans[program.first+1].registered<crate::rpc_deadline_case::WRAP_SEED;
            hprintln!("RPC_WRAP_CLOCK seed={} ticks={} wraps={} last={} seeds={} valid={}",
                crate::rpc_deadline_case::WRAP_SEED,clock.ticks,clock.wraps,clock.last,seeds,valid);
            hprintln!("RPC_WRAP_COMPLETIONS main={} recovery={}",p.unblocks,state.plans[program.first+1].unblocks);
            all&=valid;
        }
        for index in program.first..program.end {
            let p=&state.plans[index];
            let case=Case::new(index).unwrap();
            let valid=plan_valid(case,*p);
            hprintln!("RPC_REPLY_DEADLINE_RESULT index={} recovery={} edge={} id={} registered={} deadline={} reply={} delivered={} selected={} status={} value={} server_status={} pending_before={} duplicate={} old={} valid={}",
                index,case.recovery(),case.edge(),p.id,p.registered,p.deadline,p.reply_tick,p.delivered,p.selected,p.status,p.value,p.reply_status,p.pending_before,p.duplicate,p.old,valid);
            all&=valid;
        }
        all
    });
    let (stats,pending)=gate::probe_wait_snapshot();
    let (stale,program)=free(|cs|{let state=STATE.borrow(cs).borrow();(state.stale,state.program)});
    let started=program.phases() as u32*2;
    let valid=valid&&stats.started==started&&stats.granted==started-program.timed_out()&&stats.timed_out==program.timed_out()&&stats.failed==0
        &&stats.cancelled==0&&pending==0&&stale==program.stale();
    hprintln!("RPC_REPLY_DEADLINE_SUMMARY phases={} boundaries={} recoveries={} deferred={} started={} granted={} timed_out={} pending={} stale={} valid={}",
        program.phases(),program.boundaries(),program.boundaries(),program.deferred(),stats.started,stats.granted,stats.timed_out,pending,stale,valid);
    valid
    }
}

fn repeats()->usize{
    #[cfg(feature="rpc-reply-pressure")]
    return crate::rpc_reply_pressure_case::REPEATS;
    #[cfg(not(feature="rpc-reply-pressure"))]
    return 1;
}

#[cfg(feature="rpc-reply-pressure")]
fn cross_unchanged(state:&State,p:Plan){
    let n=state.pressure.pairs as u32;let expired=state.program.timed_out();
    let(s,pending)=gate::probe_wait_snapshot();
    assert_eq!((s.started,s.granted,s.timed_out,s.failed,s.cancelled,pending),(4*n+2,(4-expired)*n+1,expired*n,0,0,1));
    assert_eq!(gate::rpc_reply_pressure_storage(),([0,0],true,false,true));
    assert_eq!(p.delivered,UNKNOWN);
    for i in 0..200{assert_eq!(unsafe{((p.output+i) as *const u8).read_volatile()},0xCC);}
}

fn plan_valid(case:Case,p:Plan)->bool{
    p.id!=0&&p.main==1&&p.duplicate==1&&p.old==usize::from(case.recovery())&&p.unblocks==1&&p.woken
        &&p.reply_tick==p.event&&p.reply_status==case.server_status()&&p.status==case.client_status()
        &&p.value==if case.success(){case.length() as u32}else{p.id}
        &&p.delivered==if case.success(){p.deadline.wrapping_sub(1)}else{p.deadline}
        &&p.selected!=UNKNOWN&&reached(p.selected,p.deadline.wrapping_add(5))
        &&p.pending_before==if case.edge()==1{0}else{1}
        &&p.deferred==(case.edge()==0)
}

#[cfg(feature="rpc-reply-pressure")]
fn checkpoint(state:&mut State){
    let program=state.program;let pair=state.pressure.pairs;let count=pair as u32+1;
    assert!(pair<repeats());assert_eq!((state.registered,state.deferred),(2,program.deferred()));
    let pending_accept=pair+1<repeats();let(stats,pending)=gate::probe_wait_snapshot();
    assert_eq!(gate::rpc_reply_pressure_storage(),([0,0],true,pending_accept,false));
    assert_eq!((stats.started,stats.granted,stats.timed_out,stats.failed,stats.cancelled,pending),
        (4*count+u32::from(pending_accept),(4-program.timed_out())*count,program.timed_out()*count,0,0,usize::from(pending_accept)));
    assert_eq!(state.stale,crate::rpc_reply_pressure_case::stale(pair,program.timed_out()));
    assert_eq!(state.pressure.cross_old,pair);
    assert!(state.clock.valid&&state.clock.wraps==1&&state.clock.last==now()&&crate::timer::systick::seed_count()==1);
    if pair==0{
        let first=state.plans[program.first];assert!(first.registered>=crate::rpc_deadline_case::WRAP_SEED&&first.deadline<WAIT_TICKS);
        state.pressure.first=Some((first.registered,first.deadline));
    }
    for index in program.first..program.end{
        let phase=index-program.first;let case=Case::new(index).unwrap();let p=state.plans[index];
        let valid=plan_valid(case,p)&&p.id==crate::rpc_reply_pressure_case::id(pair,phase)
            &&p.cross_old==usize::from(pair!=0&&phase==0)&&p.cross_woken==(pair!=0&&phase==0);
        assert!(valid);
        hprintln!("RPC_REPLY_PRESSURE_RESULT ordinal={} index={} recovery={} edge={} id={} registered={} deadline={} reply={} delivered={} selected={} status={} value={} server_status={} pending_before={} duplicate={} old={} cross_old={} valid={}",
            pair*2+phase,index,case.recovery(),case.edge(),p.id,p.registered,p.deadline,p.reply_tick,p.delivered,p.selected,p.status,p.value,p.reply_status,p.pending_before,p.duplicate,p.old,p.cross_old,valid);
    }
    hprintln!("RPC_REPLY_PRESSURE_PAIR pair={} started={} granted={} timed_out={} pending={} server_pending={} client_pending=false queue=0 mailbox=0 copies_zero=true stale={} cross_old={} last_id={} valid=true",
        pair,stats.started,stats.granted,stats.timed_out,pending,pending_accept,state.stale,state.pressure.cross_old,state.plans[program.end-1].id);
    state.pressure.pairs+=1;state.pressure.previous=state.plans[program.end-1].id;state.pressure.deferred+=state.deferred;state.pressure.stale=state.stale;
    // Only bounded observer records are reused; kernel IDs, waits and counters persist.
    state.plans=[Plan::new();COUNT];state.registered=0;state.deferred=0;state.stale=UNKNOWN;
}

#[cfg(feature="rpc-reply-pressure")]
fn pressure_verified()->bool{
    let(stats,pending)=gate::probe_wait_snapshot();
    free(|cs|{
        let state=STATE.borrow(cs).borrow();let program=state.program;let p=&state.pressure;let n=repeats() as u32;
        let valid=p.pairs==repeats()&&state.registered==0&&state.plans.iter().all(|p|p.frame==0)&&state.stale==UNKNOWN
            &&p.previous==crate::rpc_reply_pressure_case::PHASES as u32&&p.cross_old==repeats()-1&&p.deferred==program.deferred()*repeats()
            &&p.stale==crate::rpc_reply_pressure_case::stale(repeats()-1,program.timed_out())
            &&p.first.is_some_and(|(r,d)|r>=crate::rpc_deadline_case::WRAP_SEED&&d<WAIT_TICKS)
            &&state.clock.valid&&state.clock.wraps==1&&state.clock.last==now()&&crate::timer::systick::seed_count()==1
            &&gate::rpc_reply_pressure_storage()==([0,0],true,false,false)
            &&stats.started==4*n&&stats.granted==(4-program.timed_out())*n&&stats.timed_out==program.timed_out()*n
            &&stats.failed==0&&stats.cancelled==0&&pending==0;
        hprintln!("RPC_WRAP_CLOCK seed={} ticks={} wraps={} last={} seeds={} valid={}",
            crate::rpc_deadline_case::WRAP_SEED,state.clock.ticks,state.clock.wraps,state.clock.last,crate::timer::systick::seed_count(),valid);
        hprintln!("RPC_REPLY_PRESSURE_SUMMARY selector={} pairs={} reply_waits={} accept_grants={} started={} granted={} timed_out={} failed={} cancelled={} pending={} queue=0 mailbox=0 copies_zero=true stale={} cross_old={} deferred={} last_id={} valid={}",
            program.first/2,p.pairs,p.pairs*2,p.pairs*2,stats.started,stats.granted,stats.timed_out,stats.failed,stats.cancelled,pending,
            p.stale,p.cross_old,p.deferred,p.previous,valid);valid
    })
}
