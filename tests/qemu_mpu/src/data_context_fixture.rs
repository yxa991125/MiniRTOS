//! Explicit diagnostic actors; all data completion uses production services.
use crate::{data_context_case::{self as layout,Case,Packet},task::{
    diagnostics::{TraceCounters,TraceEvent,TraceEventKind},domain::{Domain,Region,F411_DOMAINS,TaskPrivilege},
    image::BootImage,protection as gate,scheduler,service_policy::{Handle,MAX_SERVICE_OBJECTS,ObjectKind,Operation,PolicyBuilder},
    user_buffer,wait::{Wait,WaitStats}}};
use core::{cell::RefCell,ptr,sync::atomic::{AtomicU32,AtomicUsize,Ordering}};
use cortex_m::interrupt::{free,Mutex};
use cortex_m_semihosting::hprintln;
#[cfg(not(feature="data-errors"))] use crate::data_context_case::{Row,ROWS};
#[cfg(feature="data-errors")] use crate::data_error_case::{Row,ROWS};
const ERRORS:bool=cfg!(feature="data-errors");
const LABEL:&str=if ERRORS{"data-errors"}else{"data-context"};
const GO:Handle=Handle::from_raw(0xC0010100);
const ACK:Handle=Handle::from_raw(0xC0010101);
const CLOCK:Handle=Handle::from_raw(0xC0010702);
const UART:Handle=Handle::from_raw(0xC0010303);
const QUEUE:Handle=Handle::from_raw(0xC0010204);
const LOG:Handle=Handle::from_raw(0xC0010605);
const ACCEPT:Handle=Handle::from_raw(0xC0010206);
const ACCEPT_REPLY:Handle=Handle::from_raw(0xC0010207);
const REQUEST:Handle=Handle::from_raw(0xC0010208);
const REPLY:Handle=Handle::from_raw(0xC0010209);
#[repr(C)] struct Peer{uart_request:u32,done:u32}
static SELECTED:AtomicU32=AtomicU32::new(u32::MAX);
static PACKET:AtomicUsize=AtomicUsize::new(0);
static PEER:AtomicUsize=AtomicUsize::new(0);
static PARKED:AtomicU32=AtomicU32::new(0);
static UART_SEEN:AtomicU32=AtomicU32::new(0);
unsafe extern "C"{fn __data_context_call(p:*mut Packet);static __data_context_resume:u8;}
fn selected()->Case{Case(SELECTED.load(Ordering::Acquire)as u8)}
fn packet()->*const Packet{PACKET.load(Ordering::Acquire)as *const Packet}
fn peer()->*const Peer{PEER.load(Ordering::Acquire)as *const Peer}
fn word(p:usize,i:usize)->u32{unsafe{((p+i*4)as *const u32).read_volatile()}}
fn byte(p:usize)->u8{unsafe{(p as *const u8).read_volatile()}}
pub fn register(){
    let mut command=[0u8;48];let mut args=[command.as_mut_ptr()as usize,command.len()];
    assert_eq!(unsafe{cortex_m_semihosting::syscall1(cortex_m_semihosting::nr::GET_CMDLINE,args.as_mut_ptr()as usize)},0);
    assert_eq!(args[0],command.as_ptr()as usize);assert!(args[1]<command.len()&&command[args[1]]==0);
    let c=Case::parse_kind(&command[..args[1]],ERRORS).expect("invalid data context selector");SELECTED.store(c.0 as u32,Ordering::Release);
    assert_eq!(word(0xE000EF34,0)&(3<<30),1<<31,"requires eager FP stacking");assert_ne!(word(0xE000ED14,0)&(1<<9),0,"requires STKALIGN");
    let mut d=F411_DOMAINS[1];d.permissions=if c.floating(){Domain::FPU}else{0};
    let images=[unsafe{BootImage::zeroed(d,1,actor).unwrap()},unsafe{BootImage::zeroed(F411_DOMAINS[2],2,producer).unwrap()}];
    let channels=[4,5,6,7,8,9].map(|slot|gate::ChannelSpec{slot,
        depth:if slot==5{crate::task::message::MAX_DEPTH}else{1},
        max_payload:if slot==5{crate::task::message::MAX_PAYLOAD}else{3}});
    let rpcs=[gate::RpcSpec{request:6,reply:7,server:1,clients:1<<2},gate::RpcSpec{request:8,reply:9,server:2,clients:1<<1}];
    gate::create_boot_system_with_devices(&images,&[1,2],policy(),&channels,&rpcs,&[gate::UartSpec{slot:3,port:gate::UartPort::App}]).unwrap();
    PACKET.store(images[0].layout().state.start,Ordering::Release);PEER.store(images[1].layout().state.start,Ordering::Release);
    unsafe{ptr::addr_of_mut!((*(packet()as *mut Packet)).context).write_volatile(c.0 as u32);}
    scheduler::set_trace_hook(Some(trace));
    hprintln!("DATA_CONTEXT_START index={} hardware={} padding={} actors=2 prototype_permissions=0",c.0,c.hardware(),c.padding());
}
#[inline(never)]
fn policy()->gate::ServicePolicy{
    let mut b=PolicyBuilder::<MAX_SERVICE_OBJECTS,8>::new();
    for(slot,kind)in [(0,ObjectKind::Signal),(1,ObjectKind::Signal),(2,ObjectKind::Clock),(3,ObjectKind::Uart),
        (4,ObjectKind::MessageQueue),(5,ObjectKind::Log),(6,ObjectKind::MessageQueue),(7,ObjectKind::MessageQueue),
        (8,ObjectKind::MessageQueue),(9,ObjectKind::MessageQueue)]{b.define(slot,kind).unwrap();}
    for(pid,h,op)in [(1,GO,Operation::SignalGive),(2,GO,Operation::SignalWait),(2,ACK,Operation::SignalGive),(1,ACK,Operation::SignalWait),
        (1,CLOCK,Operation::ClockSleep),(2,CLOCK,Operation::ClockSleep),(1,UART,Operation::UartRead),(1,UART,Operation::UartWaitRx),
        (1,QUEUE,Operation::QueueReceive),(2,QUEUE,Operation::QueueSend),(1,LOG,Operation::LogDrain),(1,LOG,Operation::LogInspect),(2,LOG,Operation::LogSubmit),
        (1,ACCEPT,Operation::RpcAccept),(2,ACCEPT,Operation::RpcSubmit),(1,ACCEPT_REPLY,Operation::RpcReply),(2,ACCEPT_REPLY,Operation::RpcWait),
        (1,REQUEST,Operation::RpcSubmit),(2,REQUEST,Operation::RpcAccept),(2,REPLY,Operation::RpcReply),(1,REPLY,Operation::RpcWait)]{b.grant(pid,h,op).unwrap();}
    b.finish()
}
fn actor(p:&'static mut Packet)->!{
    let c=Case(p.context as u8);p.floating=c.floating()as u32;p.padding=c.padding()as u32;
    for index in 0..ROWS{
        let r=Row::new(index).unwrap();let mut id=1;
        if r.legal()&&r.form()<6&&!(ERRORS&&r.form()==3&&r.phase()==0){
            if r.form()==5{id=gate::rpc_submit(REQUEST,r.opcode(),&r.data(),Wait::Poll).unwrap().raw();}
            gate::give_signal(GO).unwrap();if r.phase()==0{gate::wait_signal(ACK,Wait::Forever).unwrap();}
        }
        p.index=index as u32;p.selector=0x43580100|r.operation()as u32;p.handle=r.handle();p.bytes=r.bytes()as u32;
        p.field=r.field()as u32;p.request_bytes=r.request_bytes()as u32;p.request=r.request(id);p.copied.fill(0xDD);
        unsafe{__data_context_call(p)};
        assert_eq!((p.status,p.value),(r.status(),r.value()));assert_eq!(p.control,c.control());
        assert_eq!(p.sp as usize&7,c.padding());assert_eq!(p.gpr,layout::GPR);
        if c.floating(){for i in 0..32{assert_eq!(p.fp[i],layout::fp(i));}assert_eq!(p.fp[32],0x00400001);}
        assert!(p.copied[r.bytes()..].iter().all(|b|*b==0xDD));
        if r.status()==0{check_bytes(r,&p.copied[..r.bytes()],id);
            if r.form()==4{let raw=u32::from_le_bytes(p.copied[..4].try_into().unwrap());gate::rpc_reply(ACCEPT_REPLY,crate::task::rpc::RequestId::from_raw(raw).unwrap(),&r.data()).unwrap();}
        }
        #[cfg(feature="data-errors")]
        if r.legal(){assert!(p.copied[..r.bytes()].iter().all(|b|*b==0xCC));
            if r.form()<6{recover(r,id);p.recoveries+=1;}else{let s=gate::log_inspect(LOG).unwrap();assert_eq!((s.queued,s.sent,s.received),(0,4,4));}
        }
    }
    p.index=ROWS as u32;gate::clock_sleep(CLOCK,100_000).unwrap();panic!("data context park returned")
}
fn producer(p:&'static mut Peer)->!{
    let mut buffer=[0u8;24];
    for index in 0..48{let r=Row::new(index).unwrap();if !r.legal(){continue;}
        gate::wait_signal(GO,Wait::Forever).unwrap();
        match r.form(){
            0|1=>gate::queue_send(QUEUE,r.tag(),&r.data(),Wait::Poll).unwrap(),
            2=>{gate::log_submit(LOG,&r.data()).unwrap();},
            3=>{if ERRORS&&r.phase()==1{gate::clock_sleep(CLOCK,4).unwrap();}
                p.uart_request=index as u32+1;gate::clock_sleep(CLOCK,1).unwrap();},
            4=>{let id=gate::rpc_submit(ACCEPT,r.opcode(),&r.data(),Wait::Poll).unwrap();
                if r.phase()==0{gate::give_signal(ACK).unwrap();}
                buffer.fill(0xDD);let rep=gate::rpc_wait_reply(ACCEPT_REPLY,id,&mut buffer,Wait::Forever).unwrap();
                assert_eq!((rep.tag,rep.len),(id.raw(),3));assert_eq!(rep.payload(&buffer).unwrap(),&r.data());continue;
            },
            _=>{buffer.fill(0xDD);let req=gate::rpc_accept(REQUEST,&mut buffer,Wait::Poll).unwrap();
                assert_eq!((req.opcode,req.len),(r.opcode(),3));assert_eq!(req.payload(&buffer).unwrap(),&r.data());
                gate::rpc_reply(REPLY,req.id,&r.data()).unwrap();},
        }
        if r.phase()==0{gate::give_signal(ACK).unwrap();}
    }
    p.done=1;gate::clock_sleep(CLOCK,100_000).unwrap();panic!("data context producer park returned")
}
fn check_bytes(r:Row,b:&[u8],id:u32){
    assert_eq!(b.len(),layout::BYTES[r.form()]);
    match r.form(){
        0=>{let m=crate::task::message::Received::decode(b,3).unwrap();assert_eq!((m.tag,m.len),(r.tag(),3));assert_eq!(m.payload(b).unwrap(),&r.data());},
        1|2|3=>assert_eq!(b,&r.data()),
        4=>{let q=crate::task::rpc::RpcRequest::decode(b,3).unwrap();assert_eq!((q.opcode,q.len),(r.opcode(),3));assert_ne!(q.id.raw(),0);assert_eq!(q.payload(b).unwrap(),&r.data());},
        5=>{let m=crate::task::message::Received::decode(b,3).unwrap();assert_eq!((m.tag,m.len),(id,3));assert_eq!(m.payload(b).unwrap(),&r.data());},
        _=>{let s=crate::task::message::ChannelStats::decode(b).unwrap();assert_eq!((s.queued,s.sent,s.received,s.dropped,s.high_water),(0,4,4,0,1));assert!(!s.saturated);},
    }
}
#[cfg(feature="data-errors")]
#[inline(never)]
fn recover(r:Row,id:u32){
    let mut b=[0xEEu8;24];
    match r.form(){
        0=>{let m=gate::queue_receive(QUEUE,&mut b[..11],Wait::Poll).unwrap();assert_eq!(m.len,3);check_bytes(r,&b[..11],id);},
        1=>{assert_eq!(gate::queue_receive_bytes(QUEUE,&mut b[..3],Wait::Poll),Ok(3));check_bytes(r,&b[..3],id);},
        2=>{assert_eq!(gate::log_drain(LOG,&mut b[..3],Wait::Poll),Ok(3));check_bytes(r,&b[..3],id);},
        3=>{if r.phase()==0{gate::give_signal(GO).unwrap();gate::wait_signal(ACK,Wait::Forever).unwrap();}
            assert_eq!(gate::uart_read(UART,&mut b[..3],if r.phase()==0{Wait::Poll}else{Wait::Forever}),Ok(3));check_bytes(r,&b[..3],id);},
        4=>{let q=gate::rpc_accept(ACCEPT,&mut b[..15],Wait::Poll).unwrap();check_bytes(r,&b[..15],q.id.raw());
            gate::rpc_reply(ACCEPT_REPLY,q.id,&r.data()).unwrap();},
        _=>{let request=crate::task::rpc::RequestId::from_raw(id).unwrap();let m=gate::rpc_wait_reply(REPLY,request,&mut b[..11],Wait::Poll).unwrap();
            assert_eq!(m.len,3);check_bytes(r,&b[..11],id);},
    }
    let written=layout::BYTES[r.form()];assert!(b[written..].iter().all(|v|*v==0xEE));b.fill(0xEE);
    let e=match r.form(){
        0|1=>gate::queue_receive_bytes(QUEUE,&mut b[..3],Wait::Poll).unwrap_err(),
        2=>gate::log_drain(LOG,&mut b[..3],Wait::Poll).unwrap_err(),
        3=>gate::uart_read(UART,&mut b[..3],Wait::Poll).unwrap_err(),
        4=>gate::rpc_accept(ACCEPT,&mut b[..15],Wait::Poll).unwrap_err(),
        _=>gate::rpc_wait_reply(REPLY,crate::task::rpc::RequestId::from_raw(id).unwrap(),&mut b[..11],Wait::Poll).unwrap_err(),
    };
    assert_eq!((e.code as u32,e.detail),(if r.form()==5{18}else{8},0));assert!(b.iter().all(|v|*v==0xEE));
}
#[derive(Debug,PartialEq,Eq)]
struct Snapshot{trace:TraceCounters,wait:WaitStats,pending:usize,stats:[crate::task::message::ChannelStats;6],tokens:u32,uart:[u32;3],pendsv:u32}
fn snapshot()->Snapshot{let(wait,pending)=gate::probe_wait_snapshot();let(stats,tokens)=gate::data_storage();let u=crate::uart_io::app_stats();
    Snapshot{trace:scheduler::trace_counters(),wait,pending,stats,tokens,uart:[u.rx_bytes,u.rx_pending as u32,u.tx_pending as u32],pendsv:word(0xE000ED04,0)&(1<<28)}}
struct Active{row:Row,frame:usize,target:usize,id:u32,hardware:[u32;27],output:[u8;32],canaries:[u8;2],before:Snapshot,
    blocked:bool,delivered:bool,selected:bool,finished:bool,registered:u32,delivered_tick:u32,selected_tick:u32}
struct State{next:usize,active:Option<Active>,blocks:u32,deliveries:u32,selections:u32}
static STATE:Mutex<RefCell<State>>=Mutex::new(RefCell::new(State{next:0,active:None,blocks:0,deliveries:0,selections:0}));
pub fn before(sp:*mut u32,exc:u32)->Option<usize>{
    let frame=sp as usize;if word(frame,6)as usize!=ptr::addr_of!(__data_context_resume)as usize{return None;}
    let c=selected();let index=unsafe{ptr::addr_of!((*packet()).index).read_volatile()}as usize;let r=Row::new(index).unwrap();
    free(|cs|{let s=STATE.borrow(cs).borrow();assert_eq!(s.next,index);assert!(s.active.as_ref().is_none_or(|a|a.finished));});
    let Some(TaskPrivilege::Protected(d))=scheduler::current_privilege()else{panic!("trusted data context caller")};
    assert_eq!(scheduler::current_pid(),Some(1));assert_eq!(d.permissions,if c.floating(){Domain::FPU}else{0});assert_eq!(exc,c.exc_return());
    assert_eq!(frame&7,0);assert!(d.stack_contains(frame,c.hardware()+c.padding()));let xpsr=word(frame,7);
    assert_ne!(xpsr&(1<<24),0);assert_eq!(xpsr&0x1FF,0);assert_eq!(usize::from(xpsr&(1<<9)!=0)*4,c.padding());
    assert_eq!((word(frame,0),word(frame,1),word(frame,3)),(0x43580100|r.operation()as u32,r.handle(),r.request_bytes()as u32));
    let request=word(frame,2)as usize;assert_eq!(request,packet()as usize+36);assert!(d.writable(request,r.request_bytes()));
    let target=word(request,r.field())as usize;assert_eq!(r.target(c,frame),Some(target));assert!(d.writable(target-1,r.bytes()+2));
    let id=if r.form()==5{word(request,0)}else{0};let expected=r.request(if r.form()==5{id}else{1});
    for i in 0..r.request_bytes()/4{if i!=r.field(){assert_eq!(word(request,i),expected[i]);}}
    assert_eq!(user_buffer::validate(d,gate::flash(),Region{start:frame,size:c.hardware()+c.padding()},target,r.bytes(),user_buffer::Access::Write,1).is_ok(),r.legal());
    let mut hardware=[0;27];for(i,w)in hardware[..(c.hardware()+c.padding())/4].iter_mut().enumerate(){*w=word(frame,i);}
    if c.floating(){for i in 0..16{assert_eq!(hardware[8+i],layout::fp(i));}assert_eq!(hardware[24],0x00400001);}
    let mut output=[0;32];for(i,b)in output[..r.bytes()].iter_mut().enumerate(){*b=byte(target+i);}if r.legal(){assert!(output[..r.bytes()].iter().all(|b|*b==0xCC));}
    crate::normal_rpc_model::capture();let before=snapshot();
    let a=Active{row:r,frame,target,id,hardware,output,canaries:[byte(target-1),byte(target+r.bytes())],before,
        blocked:false,delivered:false,selected:false,finished:false,registered:crate::timer::systick::now(),delivered_tick:0,selected_tick:0};
    free(|cs|STATE.borrow(cs).borrow_mut().active=Some(a));Some(index)
}
fn verify_output(a:&Active,saved:bool){
    let c=selected();let r=a.row;assert_eq!((word(a.frame,0),word(a.frame,1)),(r.status(),r.value()));
    for i in 2..(c.hardware()+c.padding())/4{assert_eq!(word(a.frame,i),a.hardware[i]);}
    let mut b=[0u8;32];for(i,v)in b[..r.bytes()].iter_mut().enumerate(){*v=byte(a.target+i);}
    if r.status()==0{check_bytes(r,&b[..r.bytes()],a.id);}else{assert_eq!(&b[..r.bytes()],&a.output[..r.bytes()]);}
    let software=if c.floating(){104}else{40};let start=a.frame-software;
    for(i,address)in [a.target-1,a.target+r.bytes()].into_iter().enumerate(){
        if !saved||address<start||address>=a.frame{assert_eq!(byte(address),a.canaries[i]);}
    }
}
fn report(a:&Active){let c=selected();let r=a.row;
    hprintln!("DATA_CONTEXT_RESULT context={} index={} form={} operation={} phase={} edge={} frame={} address={} bytes={} hardware={} padding={} exc_return={} status={} value={} blocked={} delivered={} selected={} registered={} completion={} selection={} output=true frame_preserved=true",
        c.0,r.0,r.form(),r.operation(),r.phase(),r.edge(),a.frame,a.target,r.bytes(),c.hardware(),c.padding(),c.exc_return(),r.status(),r.value(),a.blocked,a.delivered,a.selected,a.registered,a.delivered_tick,a.selected_tick);
}
pub fn after(observed:Option<usize>,sp:*mut u32){
    let Some(index)=observed else{
        if scheduler::current_pid()==Some(1)&&word(sp as usize,2)!=0&&word(sp as usize,3)==4&&
            unsafe{ptr::addr_of!((*packet()).index).read_volatile()}==ROWS as u32{
            assert_eq!(word(sp as usize,0),0);PARKED.store(1,Ordering::Release);
        }return;
    };
    free(|cs|{let mut s=STATE.borrow(cs).borrow_mut();let a=s.active.as_mut().unwrap();assert_eq!(a.row.0,index);assert_eq!(a.frame,sp as usize);
        if a.row.blocked(){assert!(a.blocked);assert_eq!((word(a.frame,0),word(a.frame,1)),(0,0));assert!(gate::probe_wait_snapshot().1>=1);return;}
        assert!(!a.blocked);verify_output(a,false);
        if ERRORS||!a.row.legal(){assert_eq!(snapshot(),a.before);assert!(crate::normal_rpc_model::unchanged());}
        a.finished=true;report(a);s.next+=1;
    });
}
fn trace(e:TraceEvent){
    if e.pid!=1{return;}
    free(|cs|{let mut s=STATE.borrow(cs).borrow_mut();let Some(a)=s.active.as_mut()else{return;};if a.finished{return;}
        match e.kind{
            TraceEventKind::TaskBlock=>{assert!(a.row.blocked());assert!(!a.blocked);assert_eq!(cortex_m::register::psp::read()as usize,a.frame);a.blocked=true;s.blocks+=1;},
            TraceEventKind::TaskUnblock=>{assert!(a.blocked&&!a.delivered);verify_output(a,true);a.delivered=true;a.delivered_tick=e.tick;s.deliveries+=1;},
            TraceEventKind::ContextSwitch if a.blocked=>{
                assert!(a.delivered&&!a.selected);verify_output(a,true);let c=selected();let saved=scheduler::data_saved_sp(1);
                assert_eq!(saved,a.frame-if c.floating(){104}else{40});for i in 0..8{assert_eq!(word(saved,i),layout::GPR[i]);}
                assert_eq!((word(saved,8),word(saved,9)),(c.control(),c.exc_return()));
                if c.floating(){for i in 0..16{assert_eq!(word(saved,10+i),layout::fp(16+i));}}
                a.selected=true;a.selected_tick=e.tick;a.finished=true;report(a);s.selections+=1;s.next+=1;
            },_=>{},
        }
    });
}
pub fn on_tick(now:u32){
    assert!(now<200,"data context fixture deadline");
    let request=unsafe{ptr::addr_of!((*peer()).uart_request).read_volatile()};
    if request!=0&&request!=UART_SEEN.load(Ordering::Acquire){let r=Row::new(request as usize-1).unwrap();assert!(r.legal()&&r.form()==3);
        assert_eq!(crate::uart_io::app_stats().rx_pending,0);crate::uart_io::receive(&r.data());UART_SEEN.store(request,Ordering::Release);gate::uart_irq(crate::uart_io::UartRole::AppUart);}
    if PARKED.load(Ordering::Acquire)==0||unsafe{ptr::addr_of!((*peer()).done).read_volatile()}==0{return;}
    free(|cs|{let s=STATE.borrow(cs).borrow();assert_eq!(s.next,ROWS);assert_eq!((s.blocks,s.deliveries,s.selections),(12,12,12));});
    let(w,pending)=gate::probe_wait_snapshot();assert_eq!(pending,0);assert_eq!(w.cancelled,0);
    if ERRORS{assert_eq!((w.failed,w.timed_out),(10,2));assert_eq!(w.started,w.granted+12);assert_eq!(unsafe{ptr::addr_of!((*packet()).recoveries).read_volatile()},24);}
    else{assert_eq!(w.started,w.granted);assert_eq!((w.timed_out,w.failed),(0,0));}
    let(stats,tokens)=gate::data_storage();assert_eq!(tokens,0);assert!(stats.iter().all(|s|s.queued==0));assert!(crate::normal_rpc_model::clean());
    assert_eq!((stats[0].sent,stats[0].received,stats[1].sent,stats[1].received),(8,8,4,4));
    let u=crate::uart_io::app_stats();assert_eq!((u.rx_bytes,u.rx_pending,u.tx_pending),(12,0,0));
    let(msp,boundary)=crate::trusted_stack::boundary();assert!(boundary);assert_eq!(word(0xE000ED28,0),0);
    hprintln!("QEMU_RUNTIME_STACK fixture={} msp={} boundary=true",LABEL,msp);
    if ERRORS{hprintln!("DATA_ERROR_CONTEXT_SUMMARY index={} rows=56 bad_address=24 short=24 timed_out=4 invalid_argument=4 blocked=12 delivered=12 selected=12 caller_restored=56 recovered=24 waits={} granted={} failed=10 wait_timeouts=2 pending=0 uart_bytes=12 queue_sent=8 log_sent=4 rpc_clean=true fp={} control={} valid=true",selected().0,w.started,w.granted,selected().floating(),selected().control());}
    else{hprintln!("DATA_CONTEXT_SUMMARY index={} rows=52 legal=26 rejected=26 blocked=12 delivered=12 selected=12 caller_restored=52 waits={} granted={} pending=0 uart_bytes=12 queue_sent=8 log_sent=4 rpc_clean=true fp={} control={} valid=true",selected().0,w.started,w.granted,selected().floating(),selected().control());}
    hprintln!("PASS MPU case={} result=0",LABEL);crate::finish(true)
}
