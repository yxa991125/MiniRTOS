//! Full queues are built by actual protected clients, not direct pool writes.
use crate::{app_state::{CommandPrivate,HealthPrivate},cnc_state::SenderPrivate,
    rpc_submit_case::{Case,Mode,WAIT_TICKS,REQUEST_DEPTH,REQUEST_BYTES},rpc_deadline_case::{TickAudit,WRAP_SEED},
    task::{diagnostics::{TraceEvent,TraceEventKind},domain::{Domain,F411_DOMAINS,TaskPrivilege,TaskSpec,reached},
        image::BootImage,protection as gate,scheduler,
        service_policy::{Handle,MAX_SERVICE_OBJECTS,ObjectKind,Operation,PolicyBuilder},
        syscall_abi::{self as abi,Error,ErrorCode,Operation as Call},wait::{Wait,WaitStats}}};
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
    frame:usize,registered:u32,deadline:u32,event:u32,consumed:Option<u32>,delivered:Option<u32>,selected:Option<u32>,
    status:u32,value:u32,unblocks:usize,woken:bool,copied:bool,cleared:bool,pending_before:usize,queued_after:u32,
    accepts:usize,primary_accepted:usize,collected:usize,
    #[cfg(feature="rpc-submit-pressure")]
    cross_woken:bool,
}
impl Plan {const fn new()->Self{Self{frame:0,registered:0,deadline:0,event:0,consumed:None,delivered:None,selected:None,
    status:0,value:0,unblocks:0,woken:false,copied:false,cleared:false,pending_before:0,queued_after:0,
    accepts:0,primary_accepted:0,collected:0,
    #[cfg(feature="rpc-submit-pressure")]
    cross_woken:false}}}
#[cfg(feature="rpc-submit-pressure")]
struct Pressure{pairs:usize,previous:u32,cross:usize,parked:u32,waking:u32,deferred:usize,stale:u32,first:Option<(u32,u32)>}
struct State {
    case:Case,plans:[Plan;2],registered:usize,clock:TickAudit,deferred:usize,
    fill_submits:[usize;2],fill_blocks:[usize;2],fill_unblocks:[usize;2],fill_frames:[usize;2],
    full:[usize;2],ready:[usize;2],client_stale:usize,empty:usize,replies:usize,stale:usize,
    #[cfg(feature="rpc-submit-pressure")]
    pressure:Pressure,
    #[cfg(feature="rpc-submit-pressure")]
    counter:u32,
}
impl State{
    fn pair(&self)->usize{
        #[cfg(feature="rpc-submit-pressure")]
        return self.pressure.pairs;
        #[cfg(not(feature="rpc-submit-pressure"))]
        return 0;
    }
}
static STATE:Mutex<RefCell<State>>=Mutex::new(RefCell::new(State{
    case:Case(0),plans:[Plan::new();2],registered:0,clock:TickAudit::new(),deferred:0,
    fill_submits:[0;2],fill_blocks:[0;2],fill_unblocks:[0;2],fill_frames:[0;2],
    full:[0;2],ready:[0;2],client_stale:0,empty:0,replies:0,stale:0,
    #[cfg(feature="rpc-submit-pressure")]
    pressure:Pressure{pairs:0,previous:0,cross:0,parked:0,waking:0,deferred:0,stale:0,first:None},
    #[cfg(feature="rpc-submit-pressure")]
    counter:u32::MAX,
}));
fn now()->u32{crate::timer::systick::now()}
fn word(address:usize)->u32{unsafe{(address as *const u32).read_volatile()}}
fn untouched(address:usize,len:usize)->bool{(0..len).all(|i|unsafe{((address+i) as *const u8).read_volatile()==0xCC})}
fn domain(pid:usize)->Domain{match scheduler::task_privilege(pid){Some(TaskPrivilege::Protected(domain))=>domain,_=>panic!("submit observer caller")}}
fn request(frame:usize,pid:usize,operation:Call)->abi::Request{
    let domain=domain(pid);assert!(!domain.allows_fpu()&&frame&7==0&&domain.stack_contains(frame,32));
    assert_eq!(word(frame),operation.selector());let len=operation.request_bytes();let address=word(frame+8) as usize;
    assert_eq!(word(frame+12) as usize,len);assert!(domain.writable(address,len));
    let mut bytes=[0;abi::MAX_REQUEST_BYTES];
    for(i,b)in bytes[..len].iter_mut().enumerate(){*b=unsafe{((address+i) as *const u8).read_volatile()};}
    abi::Request::decode(operation,&bytes[..len]).unwrap()
}
pub fn select(){
    let mut buffer=[0xA5u8;128];let mut block=[buffer.as_mut_ptr() as usize,buffer.len()];
    let result=unsafe{cortex_m_semihosting::syscall1(cortex_m_semihosting::nr::GET_CMDLINE,block.as_mut_ptr() as usize)};
    assert_eq!(result,0);assert_eq!(block[0],buffer.as_mut_ptr() as usize);assert!(block[1]<buffer.len()&&buffer[block[1]]==0);
    let case=Case::parse(&buffer[..block[1]]).expect("invalid RPC submit selector");free(|cs|STATE.borrow(cs).borrow_mut().case=case);
    #[cfg(not(feature="rpc-submit-pressure"))]
    hprintln!("RPC_SUBMIT_START selector={} seed={} phases={} depth=2 payload=16 clients=3",case.0,WRAP_SEED,case.phases());
    #[cfg(feature="rpc-submit-pressure")]
    hprintln!("RPC_SUBMIT_PRESSURE_START selector={} repeats={} phases={} seed={} cycles={} depth=2 payload=16 clients=3",
        case.0,repeats(),case.phases()*repeats(),WRAP_SEED,crate::rpc_submit_pressure_case::CYCLES);
}
#[inline(never)]
fn blocker_stack()->&'static mut [u32;512]{
    BLOCKER_STACK.claim().unwrap()
}
#[inline(never)]
fn policy()->gate::ServicePolicy{
    let mut b=PolicyBuilder::<MAX_SERVICE_OBJECTS,8>::new();
    for(slot,kind)in [(0,ObjectKind::MessageQueue),(1,ObjectKind::MessageQueue),(2,ObjectKind::Clock)]{b.define(slot,kind).unwrap();}
    b.grant(1,REQUEST,Operation::RpcAccept).unwrap();b.grant(1,REPLY,Operation::RpcReply).unwrap();
    for pid in 1..=4{b.grant(pid,CLOCK,Operation::ClockSleep).unwrap();}
    for pid in 2..=4{b.grant(pid,REQUEST,Operation::RpcSubmit).unwrap();b.grant(pid,REPLY,Operation::RpcWait).unwrap();}
    #[cfg(feature="rpc-submit-pressure")]
    b.grant(2,CLOCK,Operation::ClockNow).unwrap();
    b.finish()
}
#[inline(never)]
fn register_images(){
    let mut domains=[F411_DOMAINS[0],F411_DOMAINS[1],F411_DOMAINS[2],F411_DOMAINS[3]];
    for domain in &mut domains{domain.permissions=Domain::PROBE;}
    let images=unsafe{[BootImage::zeroed(domains[0],0,server).unwrap(),BootImage::zeroed(domains[1],4,client).unwrap(),
        BootImage::zeroed(domains[2],1,filler).unwrap(),BootImage::zeroed(domains[3],2,filler).unwrap()]};
    let pids=scheduler::preview_boot_images(&images).unwrap();assert_eq!(pids,[1,2,3,4]);
    gate::create_boot_system_with_rpc(&images,&pids,policy(),&[
        gate::ChannelSpec{slot:0,depth:REQUEST_DEPTH,max_payload:REQUEST_BYTES},gate::ChannelSpec{slot:1,depth:3,max_payload:32},
    ],&[gate::RpcSpec{request:0,reply:1,server:1,clients:(1<<2)|(1<<3)|(1<<4)}]).unwrap();
    scheduler::assert_submit_initial(1);
    let index=free(|cs|STATE.borrow(cs).borrow().case.0) as u32;
    unsafe{
        core::ptr::addr_of_mut!((*(images[0].layout().state.start as *mut SenderPrivate)).bridge_sequence).write(index);
        core::ptr::addr_of_mut!((*(images[1].layout().state.start as *mut CommandPrivate)).request_sequence).write(index);
        for rank in 0..2 {
            let state=images[2+rank].layout().state.start as *mut HealthPrivate;
            core::ptr::addr_of_mut!((*state).sample_index).write(index);core::ptr::addr_of_mut!((*state).last_report).write(rank as u32);
        }
    }
}
pub fn register(){
    // Claim static storage without constructing array temporaries on the MSP.
    let stack=blocker_stack();scheduler::assert_submit_initial(0);
    register_images();
    scheduler::assert_submit_initial(2);
    assert_eq!(scheduler::create_task_spec(TaskSpec::trusted(blocker,0,stack,3)).unwrap(),5);
    scheduler::assert_submit_initial(3);
    scheduler::set_trace_hook(Some(trace));
}
fn blocker(_:usize)->!{loop{scheduler::block_current(None);while !reached(now(),RELEASE.load(Ordering::Relaxed)){
    #[cfg(feature="rpc-submit-pressure")]
    cortex_m::asm::wfi();
    #[cfg(not(feature="rpc-submit-pressure"))]
    core::hint::spin_loop();
}}}
fn trace(event:TraceEvent){
    #[cfg(feature="rpc-submit-pressure")]
    if event.kind==TraceEventKind::TaskUnblock{
        let barrier=free(|cs|{let mut state=STATE.borrow(cs).borrow_mut();let bit=1<<event.pid;
            let barrier=state.pressure.waking&bit!=0;if barrier{state.pressure.waking&=!bit;}barrier});
        if barrier{return;}
    }
    #[cfg(feature="rpc-submit-pressure")]
    if event.kind==TraceEventKind::TaskSleep&&matches!(event.pid,1|3|4){
        assert_eq!(event.aux,1_000_000);
        let frame=cortex_m::register::psp::read() as usize;
        if word(frame)==Call::ClockSleep.selector(){
            assert_eq!(word(frame+4),CLOCK.raw());
            assert!(matches!(request(frame,event.pid,Call::ClockSleep),abi::Request::ClockSleep(1_000_000)));
            free(|cs|{let mut state=STATE.borrow(cs).borrow_mut();
                if event.pid!=1||state.empty==state.case.phases(){
                    let bit=1<<event.pid;assert_eq!(state.pressure.parked&bit,0);state.pressure.parked|=bit;
                }
            });return;
        }
    }
    if !(2..=4).contains(&event.pid){return;}
    free(|cs|{
        let mut state=STATE.borrow(cs).borrow_mut();let case=state.case;
        if event.kind==TraceEventKind::TaskBlock {
            let frame=cortex_m::register::psp::read() as usize;
            if event.pid==2 {
                let i=state.registered;assert!(i<case.phases());
                let abi::Request::RpcSubmit{opcode,len,wait,..}=request(frame,2,Call::RpcSubmit) else{unreachable!()};
                assert_eq!((word(frame+4),opcode,len),(REQUEST.raw(),case.opcode(i),3));
                assert_eq!(wait,if case.finite(i){Wait::For(WAIT_TICKS)}else{Wait::Forever});
                let p=&mut state.plans[i];p.frame=frame;p.registered=event.tick;
                p.deadline=if case.finite(i){event.tick.wrapping_add(WAIT_TICKS)}else{0};p.event=event.tick.wrapping_add(case.offset(i));
                p.copied=gate::rpc_submit_copy(2,&[0x71,u8::from(case.recovery(i)),0xA3]);assert!(p.copied);
                RELEASE.store(if case.finite(i){p.deadline}else{p.event}.wrapping_add(5),Ordering::Relaxed);state.registered+=1;
            }else{
                let rank=event.pid-3;let round=state.fill_submits[rank]-1;
                let abi::Request::RpcWait{id,capacity,wait,..}=request(frame,event.pid,Call::RpcWait)else{unreachable!()};
                assert_eq!((id,capacity,wait),(fill_id(case,state.pair(),round,rank),32,Wait::Forever));
                state.fill_blocks[rank]+=1;assert_eq!(state.fill_blocks[rank],state.fill_submits[rank]);state.fill_frames[rank]=frame;
            }
        }else if event.pid==2&&state.registered!=0{
            let i=state.registered-1;let p=&mut state.plans[i];
            if event.kind==TraceEventKind::TaskUnblock{
                p.unblocks+=1;assert_eq!(p.unblocks,1);p.delivered=Some(event.tick);p.status=word(p.frame);p.value=word(p.frame+4);
                p.cleared=gate::rpc_submit_copy(2,&[]);assert!(p.cleared);
            }
            if event.kind==TraceEventKind::ContextSwitch&&p.delivered.is_some()&&p.selected.is_none(){p.selected=Some(event.tick);}
        }else if event.pid>=3&&event.kind==TraceEventKind::TaskUnblock{
            let rank=event.pid-3;state.fill_unblocks[rank]+=1;assert_eq!(state.fill_unblocks[rank],state.fill_blocks[rank]);
            let frame=state.fill_frames[rank];assert_eq!((word(frame),word(frame+4)),(0,3));
        }
    });
}
pub fn on_tick(tick:u32){
    let exception:u32;unsafe{core::arch::asm!("mrs {0}, ipsr",out(reg)exception,options(nostack));}assert_eq!(exception,15);
    let(block,server)=free(|cs|{
        let mut state=STATE.borrow(cs).borrow_mut();state.clock.observe(tick);if state.registered==0{return(false,false);}
        let i=state.registered-1;let finite=state.case.finite(i);
        #[cfg(feature="rpc-submit-pressure")]
        let cross=state.pressure.pairs!=0&&i==0;
        let p=&mut state.plans[i];
        let block=tick==if finite{p.deadline}else{p.event}.wrapping_sub(1);let server=tick==p.event&&!p.woken;
        if server{p.woken=true;}
        #[cfg(feature="rpc-submit-pressure")]
        let server=server||if cross&&tick==if finite{p.deadline}else{p.event}.wrapping_sub(2){assert!(!p.cross_woken);p.cross_woken=true;true}else{false};
        (block,server)
    });
    if block{assert!(scheduler::unblock_deferred(5));}if server{assert!(scheduler::unblock_deferred(1));}
    if block||server{scheduler::request_preemption_if_needed();}
}
pub fn defer_tick(tick:u32)->bool{free(|cs|{
    let mut state=STATE.borrow(cs).borrow_mut();if state.case.0!=1||state.registered!=1||tick!=state.plans[0].deadline{return false;}
    assert_eq!(state.deferred,0);assert_eq!(gate::probe_wait_snapshot().1,3);state.deferred=1;
    #[cfg(not(feature="rpc-submit-pressure"))]
    hprintln!("RPC_SUBMIT_DEFER tick={} pending=3",tick);
    #[cfg(feature="rpc-submit-pressure")]
    hprintln!("RPC_SUBMIT_PRESSURE_DEFER pair={} tick={} pending=3",state.pressure.pairs,tick);
    true
})}
enum Kind{Submit{pid:usize,wait:Wait,mode:u32,stats:WaitStats,pending:usize},Accept{address:usize},Collect{address:usize,id:u32},Reply,
    #[cfg(feature="rpc-submit-pressure")]
    Counter,
    #[cfg(feature="rpc-submit-pressure")]
    Checkpoint,
    #[cfg(feature="rpc-submit-pressure")]
    Cross{saved:[u32;8],tickets:[Option<crate::task::wait::Ticket>;3]},
}
pub struct Observed{frame:usize,round:usize,tick:u32,pending:usize,kind:Kind}
pub fn before(sp:*mut u32,exc_return:u32)->Option<Observed>{
    let pid=scheduler::current_pid()?;if !(1..=4).contains(&pid){return None;}let frame=sp as usize;let domain=domain(pid);
    if exc_return!=0xFFFF_FFFD||frame&7!=0||!domain.stack_contains(frame,32){return None;}
    let operation=word(frame);let(stats,pending)=gate::probe_wait_snapshot();
    #[cfg(feature="rpc-submit-pressure")]
    if pid==2&&operation==gate::PROBE_WAIT_STATS&&word(frame+4)==7{
        return Some(Observed{frame,round:0,tick:now(),pending,kind:Kind::Counter});
    }
    #[cfg(feature="rpc-submit-pressure")]
    if pid==2&&operation==Call::ClockNow.selector(){
        assert_eq!((word(frame+4),word(frame+8),word(frame+12)),(CLOCK.raw(),0,0));
        return Some(Observed{frame,round:0,tick:now(),pending,kind:Kind::Checkpoint});
    }
    let kind=if operation==Call::RpcSubmit.selector(){
        let abi::Request::RpcSubmit{wait,..}=request(frame,pid,Call::RpcSubmit)else{unreachable!()};
        let bytes=word(frame+8) as usize;Kind::Submit{pid,wait,mode:word(bytes+12),stats,pending}
    }else if pid==1&&operation==Call::RpcAccept.selector(){
        let abi::Request::RpcAccept{address,capacity,wait}=request(frame,pid,Call::RpcAccept)else{unreachable!()};
        assert_eq!((capacity,wait),(28,Wait::Poll));assert!(domain.writable(address,capacity));Kind::Accept{address}
    }else if pid==2&&operation==Call::RpcWait.selector(){
        let abi::Request::RpcWait{id,address,capacity,wait}=request(frame,pid,Call::RpcWait)else{unreachable!()};
        assert_eq!((capacity,wait),(200,Wait::Poll));assert!(domain.writable(address,capacity));Kind::Collect{address,id}
    }else if pid==1&&operation==Call::RpcReply.selector(){
        #[cfg(feature="rpc-submit-pressure")]
        {
            let abi::Request::RpcReply{id,..}=request(frame,pid,Call::RpcReply)else{unreachable!()};
            let cross=free(|cs|{let state=STATE.borrow(cs).borrow();
                if state.pressure.previous!=0&&id==state.pressure.previous&&state.registered==1{
                    cross_unchanged(&state);let p=state.plans[0];
                    Some(Kind::Cross{saved:core::array::from_fn(|i|word(p.frame+4*i)),tickets:gate::rpc_submit_tickets()})
                }else{None}
            });cross.unwrap_or(Kind::Reply)
        }
        #[cfg(not(feature="rpc-submit-pressure"))]
        Kind::Reply
    }else{return None;};
    let round=free(|cs|{let state=STATE.borrow(cs).borrow();if let Kind::Submit{pid,..}=kind {
        if pid>=3{return state.fill_submits[pid-3];}
    }state.registered.saturating_sub(1)});
    Some(Observed{frame,round,tick:now(),pending,kind})
}
fn packet(address:usize)->gate::RpcRequest{
    let mut bytes=[0;28];for(i,b)in bytes.iter_mut().enumerate(){*b=unsafe{((address+i)as *const u8).read_volatile()};}
    gate::RpcRequest::decode(&bytes,3).unwrap()
}
pub fn after(observed:Option<Observed>){
    let Some(o)=observed else{return;};let status=word(o.frame);let value=word(o.frame+4);
    #[cfg(feature="rpc-submit-pressure")]
    if matches!(o.kind,Kind::Checkpoint){
        assert_eq!((status,value),(0,o.tick));
        let more=free(|cs|checkpoint(&mut STATE.borrow(cs).borrow_mut()));
        if more{
            for pid in [1,3,4]{assert!(scheduler::unblock_deferred(pid));}
            scheduler::request_preemption_if_needed();
        }
        return;
    }
    free(|cs|{
        let mut state=STATE.borrow(cs).borrow_mut();let case=state.case;let pair=state.pair();
        match o.kind{
            Kind::Submit{pid,wait,mode,stats,pending}=>{
                if pid>=3{
                    let rank=pid-3;assert_eq!((status,value),(0,fill_id(case,pair,o.round,rank)));assert_eq!(wait,Wait::Poll);
                    assert_eq!(mode,u32::from(rank==1&&o.round==0));state.fill_submits[rank]+=1;state.ready[mode as usize]+=1;
                }else if matches!(wait,Wait::Poll|Wait::For(0)){
                    assert_eq!((status,value),(15,0));assert_eq!(gate::probe_wait_snapshot(),(stats,pending));assert_eq!(pending,2);
                    let(queues,clear)=gate::rpc_submit_storage();assert_eq!(queues[0],2);assert!(clear);assert!(mode<=1);state.full[mode as usize]+=1;
                }else{
                    assert_eq!(gate::probe_wait_snapshot().1,3);assert_eq!(gate::rpc_submit_storage().0[0],2);
                }
            }
            Kind::Accept{address}=>{
                let p=&mut state.plans[o.round];
                if status==8{assert_eq!(value,0);assert!(untouched(address,28));state.empty+=1;}
                else{
                    assert_eq!((status,value),(0,3));let request=packet(address);
                    if p.accepts<2{
                        assert_eq!(request.id.raw(),fill_id(case,pair,o.round,p.accepts));
                        if p.accepts==0{p.consumed=Some(o.tick);p.pending_before=o.pending;p.queued_after=gate::rpc_submit_storage().0[0];}
                    }else{assert_eq!(request.id.raw(),primary_id(case,pair,o.round));p.primary_accepted+=1;}
                    p.accepts+=1;
                }
            }
            Kind::Collect{address,id}=>{
                if status==18{assert!(untouched(address,200));assert!((base(case,pair)+3..primary_id(case,pair,0)).contains(&id)||(!case.immediate()&&id==base(case,pair)+3&&case.timed_out()==1));state.client_stale+=1;}
                else{assert_eq!((status,value),(0,3));assert_eq!(id,primary_id(case,pair,o.round));state.plans[o.round].collected+=1;}
            }
            Kind::Reply=>{if status==0{state.replies+=1;}else{assert_eq!(status,18);state.stale+=1;}}
            #[cfg(feature="rpc-submit-pressure")]
            Kind::Counter=>state.counter=status,
            #[cfg(feature="rpc-submit-pressure")]
            Kind::Checkpoint=>unreachable!(),
            #[cfg(feature="rpc-submit-pressure")]
            Kind::Cross{saved,tickets}=>{
                assert_eq!((status,value),(18,0));cross_unchanged(&state);
                assert_eq!(tickets,gate::rpc_submit_tickets());
                assert_eq!(saved,core::array::from_fn(|i|word(state.plans[0].frame+4*i)));
                state.pressure.cross+=1;state.stale+=1;
            }
        }
    });
}
fn raw_zero(opcode:u32,bytes:&[u8])->Result<gate::RequestId,Error>{
    let mut request=abi::encode_send(bytes.as_ptr() as usize,bytes.len(),opcode,Wait::For(0))?;
    request[12..16].copy_from_slice(&1u32.to_le_bytes());
    let id=gate::call_versioned(Call::RpcSubmit.selector(),REQUEST.raw(),request.as_ptr() as usize,request.len()).decode()?;
    gate::RequestId::from_raw(id).ok_or(Error::new(ErrorCode::Protocol))
}
fn stale_reply(id:u32){assert_eq!(gate::rpc_reply(REPLY,gate::RequestId::from_raw(id).unwrap(),&[0xED;16]),Err(Error::new(ErrorCode::StaleRequest)));}
fn server(state:&'static mut SenderPrivate)->!{
    let case=Case::new(state.bridge_sequence as usize).unwrap();let mut bytes=[0xCC;28];
    for pair in 0..repeats(){
    for round in 0..case.phases(){
        gate::clock_sleep(CLOCK,1_000_000).unwrap();
        #[cfg(feature="rpc-submit-pressure")]
        if pair!=0&&round==0{
            stale_reply(primary_id(case,pair-1,case.phases()-1));
            gate::clock_sleep(CLOCK,1_000_000).unwrap();
        }
        for rank in 0..2{
            bytes.fill(0xCC);let request=gate::rpc_accept(REQUEST,&mut bytes,Wait::Poll).unwrap();
            assert_eq!((request.id.raw(),request.opcode),(fill_id(case,pair,round,rank),0x40+round as u32*4+rank as u32));
            assert_eq!(request.payload(&bytes).unwrap(),&[0xF0,rank as u8,round as u8]);assert!(bytes[15..].iter().all(|b|*b==0xCC));
            gate::rpc_reply(REPLY,request.id,&[0xB0,rank as u8,round as u8]).unwrap();stale_reply(request.id.raw());
        }
        bytes.fill(0xCC);let result=gate::rpc_accept(REQUEST,&mut bytes,Wait::Poll);
        if case.status(round)==15{assert_eq!(result,Err(Error::new(ErrorCode::TimedOut)));stale_reply(base(case,pair)+3);}
        else{
            let request=result.unwrap();assert_eq!((request.id.raw(),request.opcode),(primary_id(case,pair,round),case.opcode(round)));
            assert_eq!(request.payload(&bytes).unwrap(),&[0x71,u8::from(case.recovery(round)),0xA3]);assert!(bytes[15..].iter().all(|b|*b==0xCC));
            if case.recovery(round){for id in base(case,pair)+3..if case.immediate(){primary_id(case,pair,0)}else{base(case,pair)+4}{stale_reply(id);}}
            gate::rpc_reply(REPLY,request.id,&[0xA7,u8::from(case.recovery(round)),0x5C]).unwrap();stale_reply(request.id.raw());
            bytes.fill(0xCC);assert_eq!(gate::rpc_accept(REQUEST,&mut bytes,Wait::Poll),Err(Error::new(ErrorCode::TimedOut)));
        }
    }
    #[cfg(feature="rpc-submit-pressure")]
    gate::clock_sleep(CLOCK,1_000_000).unwrap();
    }
    loop{gate::clock_sleep(CLOCK,1_000_000).unwrap();}
}
fn filler(state:&'static mut HealthPrivate)->!{
    let case=Case::new(state.sample_index as usize).unwrap();let rank=state.last_report as usize;assert!(rank<2);
    for pair in 0..repeats(){
    for round in 0..case.phases(){
        let payload=[0xF0,rank as u8,round as u8];let opcode=0x40+round as u32*4+rank as u32;
        let id=if rank==1&&round==0{raw_zero(opcode,&payload)}else{gate::rpc_submit(REQUEST,opcode,&payload,if rank==1{Wait::For(0)}else{Wait::Poll})}.unwrap();
        assert_eq!(id.raw(),fill_id(case,pair,round,rank));state.output[..32].fill(0xCC);
        let reply=gate::rpc_wait_reply(REPLY,id,&mut state.output[..32],Wait::Forever).unwrap();
        assert_eq!(reply.payload(&state.output[..32]).unwrap(),&[0xB0,rank as u8,round as u8]);assert!(state.output[11..32].iter().all(|b|*b==0xCC));
    }
    #[cfg(feature="rpc-submit-pressure")]
    gate::clock_sleep(CLOCK,1_000_000).unwrap();
    }
    loop{gate::clock_sleep(CLOCK,1_000_000).unwrap();}
}
fn old_client(state:&mut CommandPrivate,id:u32){
    state.incoming.fill(0xCC);assert_eq!(gate::rpc_wait_reply(REPLY,gate::RequestId::from_raw(id).unwrap(),&mut state.incoming,Wait::Poll),Err(Error::new(ErrorCode::StaleRequest)));
    assert!(state.incoming.iter().all(|b|*b==0xCC));
}
fn client(state:&'static mut CommandPrivate)->!{
    let case=Case::new(state.request_sequence as usize).unwrap();state.line[..3].copy_from_slice(&[0x71,0,0xA3]);
    for pair in 0..repeats(){
    if case.immediate(){
        assert_eq!(gate::rpc_submit(REQUEST,0x80,&state.line[..3],if case.mode()==Mode::Zero{Wait::For(0)}else{Wait::Poll}),Err(Error::new(ErrorCode::TimeoutNotSubmitted)));old_client(state,base(case,pair)+3);
        if case.mode()==Mode::Zero{assert_eq!(raw_zero(0x80,&state.line[..3]),Err(Error::new(ErrorCode::TimeoutNotSubmitted)));old_client(state,base(case,pair)+4);}
    }
    for round in 0..case.phases(){
        state.line[..3].copy_from_slice(&[0x71,u8::from(case.recovery(round)),0xA3]);
        let wait=if case.finite(round){Wait::For(WAIT_TICKS)}else{Wait::Forever};
        let result=gate::rpc_submit(REQUEST,case.opcode(round),&state.line[..3],wait);
        assert_eq!(&state.line[..3],&[0x71,u8::from(case.recovery(round)),0xA3]);
        if case.status(round)==15{assert_eq!(result,Err(Error::new(ErrorCode::TimeoutNotSubmitted)));old_client(state,base(case,pair)+3);}
        else{
            let id=result.unwrap();assert_eq!(id.raw(),primary_id(case,pair,round));state.incoming.fill(0xCC);
            let reply=gate::rpc_wait_reply(REPLY,id,&mut state.incoming,Wait::Poll).unwrap();
            assert_eq!(reply.tag,id.raw());
            assert_eq!(reply.payload(&state.incoming).unwrap(),&[0xA7,u8::from(case.recovery(round)),0x5C]);assert!(state.incoming[11..].iter().all(|b|*b==0xCC));
        }
    }
    #[cfg(feature="rpc-submit-pressure")]
    {
        assert_eq!(gate::call(gate::PROBE_WAIT_STATS,7,0,0),crate::rpc_submit_pressure_case::stale(case,pair));
        gate::clock_now(CLOCK).unwrap();
    }
    }
    #[cfg(not(feature="rpc-submit-pressure"))]
    assert_eq!(gate::call(gate::PROBE_WAIT_STATS,7,0,0),case.stale());
    let _=gate::call(gate::PROBE_RESULT,0,0,0);loop{core::hint::spin_loop();}
}
pub fn verified()->bool{
    #[cfg(feature="rpc-submit-pressure")]
    return pressure_verified();
    #[cfg(not(feature="rpc-submit-pressure"))]
    {
    let valid=free(|cs|{
        let state=STATE.borrow(cs).borrow();let case=state.case;let clock=state.clock;let first=state.plans[0];
        let mut all=state.registered==case.phases()&&state.deferred==case.deferred()&&clock.valid&&clock.wraps==1&&clock.last==now()
            &&clock.ticks>10&&crate::timer::systick::seed_count()==1&&first.registered>=WRAP_SEED&&first.event<if case.finite(0){20}else{40}
            &&state.fill_submits==[case.phases();2]&&state.fill_blocks==state.fill_submits&&state.fill_unblocks==state.fill_submits
            &&state.full==[usize::from(case.immediate()),usize::from(case.mode()==Mode::Zero)]&&state.ready==[case.phases()*2-1,1]
            &&state.client_stale==case.declined()&&state.empty==case.phases()&&state.replies==case.phases()*3-case.timed_out() as usize&&state.stale==case.stale() as usize;
        hprintln!("RPC_SUBMIT_CLOCK seed={} ticks={} wraps={} last={} seeds={}",WRAP_SEED,clock.ticks,clock.wraps,clock.last,crate::timer::systick::seed_count());
        hprintln!("RPC_SUBMIT_IMMEDIATE full_poll={} full_zero={} ready_poll={} ready_zero={} client_stale={} unchanged=true",state.full[0],state.full[1],state.ready[0],state.ready[1],state.client_stale);
        for round in 0..case.phases(){
            let p=state.plans[round];let finite=case.finite(round);
            let valid=plan_valid(case,0,round,p);
            hprintln!("RPC_SUBMIT_RESULT round={} recovery={} finite={} registered={} deadline={} event={} consumed={} delivered={} selected={} status={} value={} pending_before={} queued_after={} copied={} cleared={} completions={} accepts={} primary={} collected={} valid={}",
                round,case.recovery(round),finite,p.registered,p.deadline,p.event,p.consumed.unwrap_or(0),p.delivered.unwrap_or(0),p.selected.unwrap_or(0),p.status,p.value,p.pending_before,p.queued_after,p.copied,p.cleared,p.unblocks,p.accepts,p.primary_accepted,p.collected,valid);all&=valid;
        }
        all
    });
    let(stats,pending)=gate::probe_wait_snapshot();let(queues,clear)=gate::rpc_submit_storage();let case=free(|cs|STATE.borrow(cs).borrow().case);
    let valid=valid&&stats.started==case.started()&&stats.granted==case.started()-case.timed_out()&&stats.timed_out==case.timed_out()
        &&stats.failed==0&&stats.cancelled==0&&pending==0&&queues==[0,0]&&clear;
    hprintln!("RPC_SUBMIT_SUMMARY phases={} started={} granted={} timed_out={} failed={} cancelled={} pending={} requests={} mailbox={} copies_zero={} stale={} valid={}",
        case.phases(),stats.started,stats.granted,stats.timed_out,stats.failed,stats.cancelled,pending,queues[0],queues[1],clear,case.stale(),valid);valid
    }
}

fn repeats()->usize{
    #[cfg(feature="rpc-submit-pressure")]
    return crate::rpc_submit_pressure_case::REPEATS;
    #[cfg(not(feature="rpc-submit-pressure"))]
    return 1;
}
fn base(case:Case,pair:usize)->u32{
    #[cfg(feature="rpc-submit-pressure")]
    return crate::rpc_submit_pressure_case::base(case,pair);
    #[cfg(not(feature="rpc-submit-pressure"))]
    {let _=case;assert_eq!(pair,0);0}
}
fn primary_id(case:Case,pair:usize,round:usize)->u32{base(case,pair)+case.primary_id(round)}
fn fill_id(case:Case,pair:usize,round:usize,rank:usize)->u32{base(case,pair)+case.fill_id(round,rank)}
fn plan_valid(case:Case,pair:usize,round:usize,p:Plan)->bool{
    let success=case.status(round)==0;let release=if case.finite(round){p.deadline}else{p.event}.wrapping_add(5);
    p.woken&&p.copied&&p.cleared&&p.unblocks==1&&p.consumed==Some(p.event)
        &&p.delivered==Some(if success{p.event}else{p.deadline})&&p.selected.is_some_and(|tick|reached(tick,release))
        &&p.status==case.status(round)&&p.value==if success{primary_id(case,pair,round)}else{0}
        &&p.pending_before==if !success&&case.0==2{2}else{3}&&p.queued_after==if success{2}else{1}
        &&p.accepts==2+usize::from(success)&&p.primary_accepted==usize::from(success)&&p.collected==usize::from(success)
}

#[cfg(feature="rpc-submit-pressure")]
fn cross_unchanged(state:&State){
    let n=state.pressure.pairs as u32;let case=state.case;let(s,pending)=gate::probe_wait_snapshot();
    assert_eq!((s.started,s.granted,s.timed_out,s.failed,s.cancelled,pending),
        (case.started()*n+3,(case.started()-case.timed_out())*n,case.timed_out()*n,0,0,3));
    assert_eq!(gate::rpc_submit_storage(),([2,0],false));assert!(gate::rpc_submit_copy(2,&[0x71,u8::from(case.recovery(0)),0xA3]));
    assert!(gate::rpc_submit_tickets().iter().all(Option::is_some));assert!(state.plans[0].delivered.is_none());
}

#[cfg(feature="rpc-submit-pressure")]
fn checkpoint(state:&mut State)->bool{
    let c=state.case;let pair=state.pressure.pairs;let count=pair as u32+1;
    assert!(pair<repeats());let(s,pending)=gate::probe_wait_snapshot();
    assert_eq!(gate::rpc_submit_storage(),([0,0],true));assert_eq!(gate::rpc_submit_tickets(),[None;3]);
    assert_eq!((s.started,s.granted,s.timed_out,s.failed,s.cancelled,pending),
        (c.started()*count,(c.started()-c.timed_out())*count,c.timed_out()*count,0,0,0));
    assert_eq!(state.pressure.parked,crate::rpc_submit_pressure_case::PARKED);assert_eq!(state.pressure.waking,0);
    assert_eq!((state.registered,state.deferred),(c.phases(),c.deferred()));
    assert_eq!((state.fill_submits,state.fill_blocks,state.fill_unblocks),([c.phases();2],[c.phases();2],[c.phases();2]));
    assert_eq!((state.full,state.ready,state.client_stale,state.empty,state.replies,state.stale),
        ([usize::from(c.immediate()),usize::from(c.mode()==Mode::Zero)],[c.phases()*2-1,1],c.declined(),c.phases(),
        c.phases()*3-c.timed_out()as usize,c.stale()as usize+usize::from(pair!=0)));
    assert_eq!(state.counter,crate::rpc_submit_pressure_case::stale(c,pair));assert_eq!(state.pressure.cross,pair);
    assert!(state.clock.valid&&state.clock.wraps==1&&state.clock.last==now()&&crate::timer::systick::seed_count()==1);
    if pair==0{let p=state.plans[0];assert!(p.registered>=WRAP_SEED&&p.event<if c.finite(0){20}else{40});state.pressure.first=Some((p.registered,p.event));}
    for round in 0..c.phases(){
        let p=state.plans[round];let valid=plan_valid(c,pair,round,p)&&p.cross_woken==(pair!=0&&round==0);assert!(valid);
        hprintln!("RPC_SUBMIT_PRESSURE_RESULT ordinal={} round={} recovery={} finite={} registered={} deadline={} event={} consumed={} delivered={} selected={} status={} value={} pending_before={} queued_after={} copied=true cleared=true completions=1 accepts={} primary={} collected={} cross_old={} valid={}",
            pair*c.phases()+round,round,c.recovery(round),c.finite(round),p.registered,p.deadline,p.event,p.consumed.unwrap_or(0),p.delivered.unwrap_or(0),p.selected.unwrap_or(0),p.status,p.value,p.pending_before,p.queued_after,p.accepts,p.primary_accepted,p.collected,usize::from(pair!=0&&round==0),valid);
    }
    hprintln!("RPC_SUBMIT_PRESSURE_PAIR pair={} started={} granted={} timed_out={} pending=0 requests=0 mailbox=0 copies_zero=true parked={} full_poll={} full_zero={} ready_poll={} ready_zero={} client_stale={} stale={} cross_old={} last_id={} valid=true",
        pair,s.started,s.granted,s.timed_out,state.pressure.parked,state.full[0],state.full[1],state.ready[0],state.ready[1],state.client_stale,state.counter,state.pressure.cross,primary_id(c,pair,c.phases()-1));
    state.pressure.pairs+=1;state.pressure.previous=primary_id(c,pair,c.phases()-1);state.pressure.deferred+=state.deferred;state.pressure.stale=state.counter;
    let more=state.pressure.pairs<repeats();state.pressure.waking=if more{state.pressure.parked}else{0};state.pressure.parked=if more{0}else{state.pressure.parked};
    // Reuse only validated observer records; parked tasks resume into the next program.
    state.plans=[Plan::new();2];state.registered=0;state.deferred=0;state.fill_submits=[0;2];state.fill_blocks=[0;2];state.fill_unblocks=[0;2];state.fill_frames=[0;2];
    state.full=[0;2];state.ready=[0;2];state.client_stale=0;state.empty=0;state.replies=0;state.stale=0;state.counter=u32::MAX;more
}

#[cfg(feature="rpc-submit-pressure")]
fn pressure_verified()->bool{
    let(s,pending)=gate::probe_wait_snapshot();let(queues,clear)=gate::rpc_submit_storage();
    free(|cs|{
        let state=STATE.borrow(cs).borrow();let c=state.case;let p=&state.pressure;let n=repeats()as u32;
        let valid=p.pairs==repeats()&&state.registered==0&&state.plans.iter().all(|p|p.frame==0)&&p.cross==repeats()-1
            &&p.waking==0&&p.parked==crate::rpc_submit_pressure_case::PARKED&&p.deferred==c.deferred()*repeats()
            &&p.previous==primary_id(c,repeats()-1,c.phases()-1)&&p.stale==crate::rpc_submit_pressure_case::stale(c,repeats()-1)
            &&p.first.is_some_and(|(r,e)|r>=WRAP_SEED&&e<if c.finite(0){20}else{40})
            &&state.clock.valid&&state.clock.wraps==1&&state.clock.last==now()&&crate::timer::systick::seed_count()==1
            &&s.started==c.started()*n&&s.granted==(c.started()-c.timed_out())*n&&s.timed_out==c.timed_out()*n
            &&s.failed==0&&s.cancelled==0&&pending==0&&queues==[0,0]&&clear&&gate::rpc_submit_tickets()==[None;3];
        hprintln!("RPC_SUBMIT_CLOCK seed={} ticks={} wraps={} last={} seeds={}",WRAP_SEED,state.clock.ticks,state.clock.wraps,state.clock.last,crate::timer::systick::seed_count());
        hprintln!("RPC_SUBMIT_PRESSURE_SUMMARY selector={} pairs={} submit_waits={} filler_waits={} started={} granted={} timed_out={} failed={} cancelled={} pending={} requests={} mailbox={} copies_zero={} parked={} stale={} cross_old={} deferred={} last_id={} valid={}",
            c.0,p.pairs,c.phases()*repeats(),c.phases()*repeats()*2,s.started,s.granted,s.timed_out,s.failed,s.cancelled,pending,queues[0],queues[1],clear,p.parked,p.stale,p.cross,p.deferred,p.previous,valid);valid
    })
}
