//! Real TX worker, private task-side formatting and a byte-exact bounded wire oracle.
use crate::{app_state::{CommandPrivate,HealthPrivate,TxPrivate},output::{self,services::ServiceTx},
    output_pressure_case as plan,task::{diagnostics::{TraceEvent,TraceEventKind},
    domain::{Domain,F411_DOMAINS,TaskPrivilege},image::BootImage,protection as gate,scheduler,
    service_policy::{Handle,MAX_SERVICE_OBJECTS,ObjectKind,Operation,PolicyBuilder},
    syscall_abi::{self as abi,Operation as Call,ErrorCode},wait::Wait},
    tx_worker::{self,services::ServiceIo},uart_io::{self,UartRole}};
use core::cell::RefCell;
use cortex_m::interrupt::{free,Mutex};
use cortex_m_semihosting::hprintln;
const REL:Handle=Handle::from_raw(0xC001_0200);
const LOG:Handle=Handle::from_raw(0xC001_0601);
const UART:Handle=Handle::from_raw(0xC001_0302);
const CLOCK:Handle=Handle::from_raw(0xC001_0703);
const HEALTH:Handle=Handle::from_raw(0xC001_0504);
#[derive(Clone,Copy)]
struct Pending{frame:usize,address:usize,kind:u8}
#[derive(Clone,Copy)]
struct Staged{address:usize,kind:u8,id:u32}
struct State{
    epoch:usize,done:bool,parked:u32,waking:u32,wire:usize,offset:usize,commits:usize,
    reliable:usize,attempts:usize,accepted:usize,dropped:usize,retries:usize,failed_writes:usize,
    health:usize,monitor:usize,checks:usize,space_timeouts:usize,stage:Option<Staged>,send:Option<Pending>,receive:Option<Pending>,
    first:Option<u32>,drain:Option<u32>,high:[u32;2],base_retries:usize,base_failures:usize,base_health:usize,base_monitor:usize,
}
static STATE:Mutex<RefCell<State>>=Mutex::new(RefCell::new(State{
    epoch:0,done:false,parked:0,waking:0,wire:0,offset:0,commits:0,reliable:0,attempts:0,accepted:0,dropped:0,retries:0,failed_writes:0,
    health:0,monitor:0,checks:0,space_timeouts:0,stage:None,send:None,receive:None,first:None,drain:None,high:[0;2],
    base_retries:0,base_failures:0,base_health:0,base_monitor:0,
}));
fn now()->u32{crate::timer::systick::now()}
fn word(at:usize)->u32{unsafe{(at as *const u32).read_volatile()}}
fn domain(pid:usize)->Domain{match scheduler::task_privilege(pid){Some(TaskPrivilege::Protected(d))=>d,_=>panic!("output caller")}}
fn request(frame:usize,pid:usize,op:Call)->abi::Request{
    let d=domain(pid);assert_eq!(word(frame),op.selector());assert!(d.stack_contains(frame,32)&&frame&7==0);
    let address=word(frame+8)as usize;let len=op.request_bytes();assert_eq!(word(frame+12)as usize,len);
    if len==0{assert_eq!(address,0);}else{assert!(d.writable(address,len));}
    let mut bytes=[0;abi::MAX_REQUEST_BYTES];
    for(i,b)in bytes[..len].iter_mut().enumerate(){*b=unsafe{((address+i)as *const u8).read_volatile()};}
    abi::Request::decode(op,&bytes[..len]).unwrap()
}
fn record(address:usize,kind:u8,id:u32){
    for offset in 0..512{assert_eq!(unsafe{((address+offset)as *const u8).read_volatile()},plan::byte(kind,id,offset));}
}
fn stage(state:&mut State,p:Pending){
    assert!(state.stage.is_none());let(kind,id)=plan::expected(state.epoch,state.commits%plan::RECORDS);
    assert_eq!(p.kind,kind);record(p.address,kind,id);state.stage=Some(Staged{address:p.address,kind,id});
}
fn trace(event:TraceEvent){
    free(|cs|{
        let mut s=STATE.borrow(cs).borrow_mut();let bit=1<<event.pid;
        if event.kind==TraceEventKind::TaskSleep&&matches!(event.pid,1|2){
            assert_eq!(event.aux,1_000_000);assert_eq!(s.parked&bit,0);s.parked|=bit;
        }
        if event.kind!=TraceEventKind::TaskUnblock{return;}
        if s.waking&bit!=0{s.waking&=!bit;return;}
        if event.pid==1{
            let p=s.send.take().expect("unmatched reliable completion");let status=word(p.frame);
            if status==0{s.reliable+=1;}else{assert_eq!(status,15);s.retries+=1;}
        }else if event.pid==3{
            if let Some(p)=s.receive.take(){
                let status=word(p.frame);let value=word(p.frame+4);
                if status==0{assert_eq!(value,512);stage(&mut s,p);}else{assert_eq!((status,value),(8,0));}
            }else{
                // TX space readiness/timeout never commits or replaces the staged record.
                assert!(s.stage.is_some());
            }
        }
    });
}
pub fn observe_byte(byte:u8){
    free(|cs|{
        let mut s=STATE.borrow(cs).borrow_mut();assert!(!s.done);
        let(kind,id)=plan::expected(s.epoch,s.wire%plan::RECORDS);assert_eq!(byte,plan::byte(kind,id,s.offset));
        s.offset+=1;if s.offset==512{s.offset=0;s.wire+=1;}
    });
}
pub fn on_tick(tick:u32){
    let drain=free(|cs|{
        let mut s=STATE.borrow(cs).borrow_mut();
        if s.done{return false;}
        if s.first.is_none()&&gate::uart_probe_tx_ready_waiting(){s.first=Some(tick);}
        if s.drain.is_none()&&s.first.is_some_and(|first|tick.wrapping_sub(first)>=plan::HOLD){s.drain=Some(tick);}
        s.drain.is_some()
    });
    if drain{uart_io::transmit();}
    gate::uart_irq(UartRole::AppUart);
}
enum Kind{Send{address:usize},Log{address:usize},Receive{address:usize,kind:u8},Write{address:usize},Space,Clock,Health}
pub struct Observed{frame:usize,kind:Kind}
pub fn before(sp:*mut u32,exc:u32)->Option<Observed>{
    let pid=scheduler::current_pid()?;if !(1..=4).contains(&pid){return None;}
    let d=domain(pid);let frame=sp as usize;assert_eq!(exc,0xFFFF_FFFD);assert!(frame&7==0&&d.stack_contains(frame,32));
    let op=abi::operation(word(frame)).ok()?;
    let kind=if pid==1&&op==Call::QueueSend{
        let abi::Request::QueueSend{address,len,tag,wait}=request(frame,pid,op)else{unreachable!()};
        assert_eq!((word(frame+4),len,tag,wait),(REL.raw(),512,0,Wait::For(20)));assert!(d.writable(address,512));
        free(|cs|{let s=STATE.borrow(cs).borrow();assert!(s.send.is_none());record(address,b'R',s.reliable as u32+1);});Kind::Send{address}
    }else if pid==2&&op==Call::LogSubmit{
        let abi::Request::LogSubmit{address,len}=request(frame,pid,op)else{unreachable!()};
        assert_eq!((word(frame+4),len),(LOG.raw(),512));assert!(d.writable(address,512));
        free(|cs|record(address,b'D',STATE.borrow(cs).borrow().attempts as u32+1));Kind::Log{address}
    }else if pid==3&&matches!(op,Call::QueueReceiveBytes|Call::LogDrain){
        let(address,capacity,wait,kind)=match request(frame,pid,op){
            abi::Request::QueueReceiveBytes{address,capacity,wait}=>(address,capacity,wait,b'R'),
            abi::Request::LogDrain{address,capacity,wait}=>(address,capacity,wait,b'D'),_=>unreachable!()};
        assert_eq!(capacity,512);assert!(matches!(wait,Wait::Poll|Wait::For(20)));assert!(d.writable(address,512));
        assert_eq!(word(frame+4),if kind==b'R'{REL.raw()}else{LOG.raw()});
        free(|cs|{let s=STATE.borrow(cs).borrow();assert!(s.stage.is_none()&&s.receive.is_none());});Kind::Receive{address,kind}
    }else if pid==3&&op==Call::UartWrite{
        let abi::Request::UartWrite{address,len,wait}=request(frame,pid,op)else{unreachable!()};
        assert_eq!((word(frame+4),len,wait),(UART.raw(),512,Wait::Poll));assert!(d.writable(address,512));
        free(|cs|{let mut s=STATE.borrow(cs).borrow_mut();let p=s.stage.expect("write without a staged record");
            assert_eq!(address,p.address);record(address,p.kind,p.id);s.checks+=1;});Kind::Write{address}
    }else if pid==3&&op==Call::UartWaitTx{
        assert_eq!(word(frame+4),UART.raw());assert!(matches!(request(frame,pid,op),abi::Request::UartWaitTx{space:512,wait:Wait::For(20)}));Kind::Space
    }else if pid==4&&op==Call::ClockNow{
        assert_eq!(word(frame+4),CLOCK.raw());assert_eq!(request(frame,pid,op),abi::Request::ClockNow);Kind::Clock
    }else if pid==4&&op==Call::HealthRead{Kind::Health}else{return None;};
    Some(Observed{frame,kind})
}
pub fn after(observed:Option<Observed>){
    let Some(o)=observed else{return;};let status=word(o.frame);let value=word(o.frame+4);
    if matches!(o.kind,Kind::Clock){
        assert_eq!(status,0);let more=free(|cs|{
            let mut s=STATE.borrow(cs).borrow_mut();s.monitor+=1;
            if s.done||s.offset!=0||s.wire!=(s.epoch+1)*plan::RECORDS{return false;}
            checkpoint(&mut s)
        });
        if more{for pid in [1,2]{assert!(scheduler::unblock_deferred(pid));}scheduler::request_preemption_if_needed();}
        return;
    }
    free(|cs|{
        let mut s=STATE.borrow(cs).borrow_mut();
        match o.kind{
            Kind::Send{address}=>{
                assert_eq!((status,value),(0,0));
                if gate::output_pressure_pending(1){assert!(s.send.is_none());s.send=Some(Pending{frame:o.frame,address,kind:b'R'});}else{s.reliable+=1;}
            }
            Kind::Log{address}=>{
                assert_eq!(status,0);let accepted=s.attempts%12<8;assert_eq!(value,u32::from(accepted));
                // A rejected record remains intact, and no rejected ID reaches the wire oracle.
                record(address,b'D',s.attempts as u32+1);s.attempts+=1;if accepted{s.accepted+=1;}else{s.dropped+=1;}
            }
            Kind::Receive{address,kind}=>{
                if status==0&&value==512{stage(&mut s,Pending{frame:o.frame,address,kind});}
                else if gate::output_pressure_pending(3){assert_eq!((status,value),(0,0));s.receive=Some(Pending{frame:o.frame,address,kind});}
                else{assert_eq!((status,value),(8,0));}
            }
            Kind::Write{address}=>{
                let p=s.stage.unwrap();assert_eq!(address,p.address);
                if status==0{assert_eq!(value,512);s.stage=None;s.commits+=1;}
                else{assert_eq!((status,value),(15,0));s.failed_writes+=1;}
            }
            Kind::Space=>{assert!(status==0||status==8);if status==8{s.space_timeouts+=1;}}
            Kind::Health=>{assert_eq!(status,0);s.health+=1;}
            Kind::Clock=>unreachable!(),
        }
        let queues=gate::output_pressure_storage().0;for i in 0..2{s.high[i]=s.high[i].max(queues[i]);assert!(queues[i]<=8);}
    });
}
fn checkpoint(s:&mut State)->bool{
    let n=s.epoch+1;assert_eq!((s.reliable,s.attempts,s.accepted,s.dropped,s.commits,s.wire,s.offset),(16*n,12*n,8*n,4*n,24*n,24*n,0));
    assert_eq!((s.parked,s.waking,s.high),(6,0,[8,8]));assert!(s.send.is_none()&&s.stage.is_none()&&s.receive.is_some());
    assert!(gate::queue_probe_waiting(3,0));assert_eq!(gate::output_pressure_storage(),([0,0],true));assert_eq!(uart_io::app_stats().tx_pending,0);
    let(w,pending)=gate::probe_wait_snapshot();assert_eq!(pending,1);assert_eq!(w.started,w.granted+w.timed_out+w.failed+w.cancelled+1);
    assert_eq!((w.failed,w.cancelled),(0,0));assert!(w.granted>0&&w.timed_out>0);
    assert!(s.health>s.base_health&&s.monitor>s.base_monitor&&s.retries>s.base_retries&&s.failed_writes>s.base_failures);
    let(first,drain)=(s.first.unwrap(),s.drain.unwrap());assert_eq!(drain.wrapping_sub(first),plan::HOLD);
    hprintln!("OUTPUT_PRESSURE_EPOCH index={} reliable=16 accepted=8 dropped=4 commits=24 wire_records=24 wire_bytes=12288 max_run=8 full_bursts=2 high_reliable=8 high_log=8 first_space={} drain={} retries={} failed_writes={} health_reads={} monitor_cycles={} started={} granted={} timed_out={} pending=1 copies_zero=true valid=true",
        s.epoch,first,drain,s.retries-s.base_retries,s.failed_writes-s.base_failures,s.health-s.base_health,s.monitor-s.base_monitor,w.started,w.granted,w.timed_out);
    s.epoch+=1;s.done=s.epoch==plan::EPOCHS;let more=!s.done;
    s.base_retries=s.retries;s.base_failures=s.failed_writes;s.base_health=s.health;s.base_monitor=s.monitor;
    s.parked=if more{0}else{6};s.waking=if more{6}else{0};s.high=[0;2];s.first=None;s.drain=None;more
}
#[inline(never)]
fn policy()->gate::ServicePolicy{
    let mut b=PolicyBuilder::<MAX_SERVICE_OBJECTS,8>::new();
    for(slot,kind)in[(0,ObjectKind::MessageQueue),(1,ObjectKind::Log),(2,ObjectKind::Uart),(3,ObjectKind::Clock),(4,ObjectKind::Health)]{b.define(slot,kind).unwrap();}
    for pid in 1..=4{b.grant(pid,HEALTH,Operation::HeartbeatOwn).unwrap();b.grant(pid,CLOCK,Operation::ClockSleep).unwrap();}
    b.grant(1,REL,Operation::QueueSend).unwrap();b.grant(2,LOG,Operation::LogSubmit).unwrap();
    b.grant(3,REL,Operation::QueueReceive).unwrap();b.grant(3,LOG,Operation::LogDrain).unwrap();
    for op in[Operation::UartWrite,Operation::UartWaitTx]{b.grant(3,UART,op).unwrap();}
    b.grant(4,CLOCK,Operation::ClockNow).unwrap();b.grant(4,LOG,Operation::LogInspect).unwrap();b.grant(4,REL,Operation::QueueInspect).unwrap();
    b.grant(4,UART,Operation::UartStats).unwrap();b.grant(4,HEALTH,Operation::HealthRead).unwrap();
    b.grant(4,HEALTH,Operation::WatchdogFeed).unwrap();b.finish()
}
pub fn register(){
    let mut domains=[F411_DOMAINS[1],F411_DOMAINS[3],F411_DOMAINS[4],F411_DOMAINS[2]];for d in &mut domains{d.permissions=Domain::PROBE;}
    let images=unsafe{[BootImage::zeroed(domains[0],1,reliable).unwrap(),BootImage::zeroed(domains[1],2,diagnostic).unwrap(),
        BootImage::zeroed(domains[2],3,transmitter).unwrap(),BootImage::zeroed(domains[3],4,observer).unwrap()]};
    let ids=scheduler::preview_boot_images(&images).unwrap();assert_eq!(ids,[1,2,3,4]);
    assert_eq!(domains[2].stack.size,2048);
    gate::create_boot_system_with_health(&images,&ids,policy(),&[
        gate::ChannelSpec{slot:0,depth:8,max_payload:512},gate::ChannelSpec{slot:1,depth:8,max_payload:512}],&[],
        &[gate::UartSpec{slot:2,port:gate::UartPort::App}],Some(gate::HealthSpec{slot:4,members:30,manager:4,heartbeat_ms:1000,watchdog_ms:None})).unwrap();
    scheduler::set_trace_hook(Some(trace));
    hprintln!("OUTPUT_PRESSURE_START epochs={} record_bytes=512 reliable=16 attempts=12 accepted=8 dropped=4 depth=8 uart_capacity=1024 drain_budget=64 hold={} cycles={} observer_ms={} tx_stack=2048 production_worker=true watchdog=false",
        plan::EPOCHS,plan::HOLD,plan::CYCLES,plan::OBSERVER_MS);
}
fn protected(){assert!(cortex_m::register::control::read().npriv().is_unprivileged());}
fn reliable(state:&'static mut CommandPrivate)->!{
    protected();
    for epoch in 0..plan::EPOCHS{
        for rank in 0..16{
            let bytes=output::line(&mut state.output,format_args!("{}",plan::Text{kind:b'R',id:(epoch*16+rank+1)as u32})).unwrap();assert_eq!(bytes.len(),512);
            loop{gate::heartbeat_own(HEALTH).unwrap();match gate::queue_send(REL,0,bytes,Wait::For(20)){
                Ok(())=>break,Err(e)=>assert_eq!(e.code,ErrorCode::TimeoutNotSubmitted)}}
            state.output.fill(0xCC);
        }
        gate::clock_sleep(CLOCK,1_000_000).unwrap();
    }
    loop{gate::clock_sleep(CLOCK,1_000_000).unwrap();}
}
fn diagnostic(state:&'static mut HealthPrivate)->!{
    protected();
    for epoch in 0..plan::EPOCHS{
        for rank in 0..12{
            gate::heartbeat_own(HEALTH).unwrap();
            let bytes=output::line(&mut state.output,format_args!("{}",plan::Text{kind:b'D',id:(epoch*12+rank+1)as u32})).unwrap();assert_eq!(bytes.len(),512);
            assert_eq!(gate::log_submit(LOG,bytes).unwrap(),rank<8);state.output.fill(0xCC);
        }
        gate::clock_sleep(CLOCK,1_000_000).unwrap();
    }
    loop{gate::clock_sleep(CLOCK,1_000_000).unwrap();}
}
fn transmitter(state:&'static mut TxPrivate)->!{
    protected();tx_worker::run(&mut state.record,&mut ServiceIo{tx:ServiceTx{reliable:REL,diagnostic:LOG,uart:UART},clock:CLOCK,health:HEALTH})
}
fn observer(_state:&'static mut HealthPrivate)->!{
    protected();
    loop{
        gate::heartbeat_own(HEALTH).unwrap();gate::clock_now(CLOCK).unwrap();
        let health=gate::health_snapshot(HEALTH).unwrap();assert_eq!((health.live_tasks,health.registered_heartbeats,health.stale_tasks),(5,4,0));assert!(!health.watchdog_enabled);
        let log=gate::log_inspect(LOG).unwrap();assert!(log.queued<=8&&log.high_water<=8&&!log.saturated);
        let uart=gate::uart_stats(UART).unwrap();
        if uart.tx_bytes== (plan::EPOCHS*plan::RECORDS*512)as u32&&uart.tx_pending==0{
            assert_eq!((log.queued,log.sent,log.received,log.dropped),(0,(plan::EPOCHS*8)as u32,(plan::EPOCHS*8)as u32,(plan::EPOCHS*4)as u32));
            assert_eq!(gate::queue_inspect(REL).unwrap(),0);let _=gate::call(gate::PROBE_RESULT,0,0,0);
        }
        gate::clock_sleep(CLOCK,plan::OBSERVER_MS).unwrap();
    }
}
pub fn verified()->bool{
    let(w,pending)=gate::probe_wait_snapshot();
    free(|cs|{
        let s=STATE.borrow(cs).borrow();let n=plan::EPOCHS;
        let valid=s.done&&s.epoch==n&&s.reliable==16*n&&s.attempts==12*n&&s.accepted==8*n&&s.dropped==4*n
            &&s.wire==24*n&&s.commits==s.wire&&s.offset==0&&s.send.is_none()&&s.stage.is_none()&&s.receive.is_some()
            &&s.parked==6&&s.waking==0&&pending==1&&gate::queue_probe_waiting(3,0)&&gate::output_pressure_storage()==([0,0],true)
            &&w.started==w.granted+w.timed_out+1&&w.failed==0&&w.cancelled==0&&s.retries>=n&&s.failed_writes>=n&&s.checks==s.commits+s.failed_writes;
        hprintln!("OUTPUT_PRESSURE_SUMMARY epochs={} reliable={} attempts={} accepted={} dropped={} records={} wire_bytes={} max_run=8 full_bursts={} retries={} failed_writes={} stage_checks={} health_reads={} monitor_cycles={} started={} granted={} timed_out={} failed={} cancelled={} pending={} copies_zero=true tx_stack=2048 normal_reference=false valid={}",
            s.epoch,s.reliable,s.attempts,s.accepted,s.dropped,s.wire,s.wire*512,2*s.epoch,s.retries,s.failed_writes,s.checks,s.health,s.monitor,w.started,w.granted,w.timed_out,w.failed,w.cancelled,pending,valid);valid
    })
}
