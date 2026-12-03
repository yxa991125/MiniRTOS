//! Diagnostic immediate outputs, not normal APP or deferred-output acceptance.
use crate::{snapshot_context_case::{self as layout,Case,Packet,BYTES,OPERATIONS,ARGUMENTS,ROWS},
    task::{domain::{Domain,Region,F411_DOMAINS,TaskPrivilege},image::BootImage,protection as gate,scheduler,
        service_policy::{Handle,MAX_SERVICE_OBJECTS,ObjectKind,Operation,PolicyBuilder},user_buffer}};
use core::{cell::RefCell,ptr,sync::atomic::{AtomicU32,AtomicUsize,Ordering}};
use cortex_m::interrupt::{free,Mutex};
use cortex_m_semihosting::hprintln;
const HEALTH:Handle=Handle::from_raw(0xC0010500);
const UART:Handle=Handle::from_raw(0xC0010301);
const CLOCK:Handle=Handle::from_raw(0xC0010702);
static SELECTED:AtomicU32=AtomicU32::new(u32::MAX);
static PACKET:AtomicUsize=AtomicUsize::new(0);
static DONE:AtomicU32=AtomicU32::new(0);
static ROW:Mutex<RefCell<usize>>=Mutex::new(RefCell::new(0));
unsafe extern "C"{fn __snapshot_context_call(packet:*mut Packet);static __snapshot_context_resume:u8;}
fn selected()->Case{Case(SELECTED.load(Ordering::Acquire)as u8)}
fn word(frame:usize,index:usize)->u32{unsafe{((frame+index*4)as *const u32).read_volatile()}}
fn byte(address:usize)->u8{unsafe{(address as *const u8).read_volatile()}}
fn packet()->*const Packet{PACKET.load(Ordering::Acquire)as *const Packet}
pub fn register(){
    let mut command=[0u8;48];let mut request=[command.as_mut_ptr()as usize,command.len()];
    assert_eq!(unsafe{cortex_m_semihosting::syscall1(cortex_m_semihosting::nr::GET_CMDLINE,request.as_mut_ptr()as usize)},0);
    assert_eq!(request[0],command.as_ptr()as usize);assert!(request[1]<command.len()&&command[request[1]]==0);
    let case=Case::parse(&command[..request[1]]).expect("invalid snapshot context selector");SELECTED.store(case.0 as u32,Ordering::Release);
    assert_eq!(unsafe{(0xE000EF34 as *const u32).read_volatile()}&(3<<30),1<<31,"requires eager FP stacking");
    assert_ne!(unsafe{(0xE000ED14 as *const u32).read_volatile()}&(1<<9),0,"requires STKALIGN");
    let mut domain=F411_DOMAINS[1];domain.permissions=if case.floating(){Domain::FPU}else{0};
    let images=[unsafe{BootImage::zeroed(domain,1,actor).unwrap()}];
    let mut b=PolicyBuilder::<MAX_SERVICE_OBJECTS,8>::new();
    for(slot,kind)in [(0,ObjectKind::Health),(1,ObjectKind::Uart),(2,ObjectKind::Clock)]{b.define(slot,kind).unwrap();}
    for op in [Operation::HealthRead,Operation::TaskDiagnostics,Operation::HeartbeatOwn,Operation::WatchdogFeed]{b.grant(1,HEALTH,op).unwrap();}
    b.grant(1,UART,Operation::UartStats).unwrap();b.grant(1,CLOCK,Operation::ClockSleep).unwrap();
    gate::create_boot_system_with_health(&images,&[1],b.finish(),&[],&[],
        &[gate::UartSpec{slot:1,port:gate::UartPort::App}],Some(gate::HealthSpec{slot:0,members:2,manager:1,heartbeat_ms:1000,watchdog_ms:Some(1500)})).unwrap();
    let state=images[0].layout().state.start;PACKET.store(state,Ordering::Release);
    unsafe{ptr::addr_of_mut!((*(state as *mut Packet)).context).write_volatile(case.0 as u32);}
    hprintln!("SNAPSHOT_CONTEXT_START index={} hardware={} padding={} actors=1 prototype_permissions=0",case.0,case.hardware(),case.padding());
}
fn actor(p:&'static mut Packet)->!{
    let case=Case(p.context as u8);p.floating=case.floating()as u32;p.padding=case.padding()as u32;
    for index in 0..ROWS{
        let form=index/4;p.index=index as u32;p.selector=0x43580100|OPERATIONS[form]as u32;
        p.handle=if form==0{UART.raw()}else{HEALTH.raw()};p.bytes=BYTES[form]as u32;
        p.field=u32::from(form!=0);p.argument=ARGUMENTS[form];
        unsafe{__snapshot_context_call(p)};
        assert_eq!(p.control,case.control());assert_eq!(p.sp as usize&7,case.padding());assert_eq!(p.gpr,layout::GPR);
        assert_eq!((p.status,p.value),if index%2==0{(0,if form==4{2}else{BYTES[form]as u32})}else{(7,0)});
        if case.floating(){for i in 0..32{assert_eq!(p.fp[i],layout::fp(i));}assert_eq!(p.fp[32],0x00400001);}
    }
    p.index=ROWS as u32;
    gate::clock_sleep(CLOCK,100_000).unwrap();panic!("snapshot context park returned")
}
pub struct Observation{
    index:usize,frame:usize,target:usize,hardware:[u32;26],output:[u8;64],canaries:[u8;2],
    samples:[crate::task::stack_sample::Sample;8],trace:crate::task::diagnostics::TraceCounters,
}
pub fn before(sp:*mut u32,exc:u32)->Option<Observation>{
    let frame=sp as usize;
    if word(frame,0)==crate::task::syscall_abi::Operation::ClockSleep.selector(){
        assert_eq!(word(frame,1),CLOCK.raw());assert_eq!(unsafe{ptr::addr_of!((*packet()).index).read_volatile()},ROWS as u32);return None;
    }
    let case=selected();let index=free(|cs|*ROW.borrow(cs).borrow());assert!(index<ROWS);let form=index/4;
    let Some(TaskPrivilege::Protected(domain))=scheduler::current_privilege()else{panic!("trusted snapshot context caller")};
    assert_eq!(scheduler::current_pid(),Some(1));assert_eq!(domain.permissions,if case.floating(){Domain::FPU}else{0});
    assert_eq!(exc,case.exc_return());assert_eq!(frame&7,0);assert!(domain.stack_contains(frame,case.hardware()+case.padding()));
    let xpsr=word(frame,7);assert_ne!(xpsr&(1<<24),0);assert_eq!(xpsr&0x1FF,0);
    assert_eq!(usize::from(xpsr&(1<<9)!=0)*4,case.padding());
    assert_eq!(word(frame,6)as usize,ptr::addr_of!(__snapshot_context_resume)as usize);
    assert_eq!(word(frame,0),0x43580100|OPERATIONS[form]as u32);assert_eq!(word(frame,1),if form==0{UART.raw()}else{HEALTH.raw()});
    let request=word(frame,2)as usize;assert_eq!(word(frame,3),8);assert_eq!(request,packet()as usize+36);
    assert!(domain.writable(request,8));let field=usize::from(form!=0);let target=word(request,field)as usize;
    assert_eq!(word(request,1-field),ARGUMENTS[form]);assert_eq!(layout::target(case,frame,index),Some(target));
    assert!(domain.writable(target-1,BYTES[form]+2));
    assert_eq!(user_buffer::validate(domain,gate::flash(),Region{start:frame,size:case.hardware()+case.padding()},target,BYTES[form],user_buffer::Access::Write,1).is_ok(),index%2==0);
    let mut hardware=[0u32;26];for(i,w)in hardware[..case.hardware()/4].iter_mut().enumerate(){*w=word(frame,i);}
    if case.floating(){for i in 0..16{assert_eq!(hardware[8+i],layout::fp(i));}assert_eq!(hardware[24],0x00400001);}
    let mut output=[0u8;64];for(i,b)in output[..BYTES[form]].iter_mut().enumerate(){*b=byte(target+i);}
    if index%2==0{assert!(output[..BYTES[form]].iter().all(|b|*b==0xCC));}
    Some(Observation{index,frame,target,hardware,output,canaries:[byte(target-1),byte(target+BYTES[form])],
        samples:scheduler::edge_samples(),trace:scheduler::trace_counters()})
}
pub fn after(observed:Option<Observation>,sp:*mut u32){
    let Some(o)=observed else{assert_eq!(word(sp as usize,0),0);DONE.store(1,Ordering::Release);return;};
    let case=selected();let form=o.index/4;assert_eq!(sp as usize,o.frame);
    let expected=if o.index%2==0{(0,if form==4{2}else{BYTES[form]as u32})}else{(7,0)};
    assert_eq!((word(o.frame,0),word(o.frame,1)),expected);assert_eq!(scheduler::trace_counters(),o.trace);
    for i in 2..case.hardware()/4{assert_eq!(word(o.frame,i),o.hardware[i]);}
    assert_eq!([byte(o.target-1),byte(o.target+BYTES[form])],o.canaries);
    let mut bytes=[0u8;64];for(i,b)in bytes[..BYTES[form]].iter_mut().enumerate(){*b=byte(o.target+i);}
    if o.index%2==1{assert_eq!(bytes[..BYTES[form]],o.output[..BYTES[form]]);assert_eq!(scheduler::edge_samples(),o.samples);}
    else{
        let b=&bytes[..BYTES[form]];
        match form{
            0=>assert!(crate::task::uart::UartSnapshot::decode(b).unwrap().ready),
            1=>{let h=crate::task::health::HealthSnapshot::decode(b).unwrap();assert_eq!((h.live_tasks,h.registered_heartbeats),(2,1));assert!(h.watchdog_enabled);},
            2=>{let t=crate::task::health::decode::<9>(b).unwrap();assert_eq!(t[0],1);},
            3=>{let t=crate::task::health::TaskInfo::decode(b).unwrap();assert_eq!(t.pid,0);assert!(!t.protected);},
            4=>{let ids=crate::task::health::decode::<8>(b).unwrap();assert_eq!(&ids[..2],&[0,1]);assert_eq!(&ids[2..],&[u32::MAX;6]);},
            _=>{let s=crate::task::stack_sample::Status::decode(b).unwrap();assert_eq!(s.pid,0);assert!(s.words_read<=32);},
        }
        let samples=scheduler::edge_samples();for i in 0..8{if form!=5||i!=0{assert_eq!(samples[i],o.samples[i]);}}
    }
    free(|cs|{let mut row=ROW.borrow(cs).borrow_mut();assert_eq!(*row,o.index);*row+=1;});
    hprintln!("SNAPSHOT_CONTEXT_RESULT context={} index={} form={} operation={} edge={} frame={} address={} bytes={} hardware={} padding={} exc_return={} status={} value={} frame_preserved=true canaries=true decoded=true",
        case.0,o.index,form,OPERATIONS[form],o.index%4,o.frame,o.target,BYTES[form],case.hardware(),case.padding(),case.exc_return(),expected.0,expected.1);
}
pub fn on_tick(now:u32){
    assert!(now<200,"snapshot context fixture deadline");if DONE.load(Ordering::Acquire)==0{return;}
    assert_eq!(free(|cs|*ROW.borrow(cs).borrow()),ROWS);assert_eq!(gate::probe_wait_snapshot().1,0);
    let(msp,boundary)=crate::trusted_stack::boundary();assert!(boundary);
    hprintln!("QEMU_RUNTIME_STACK fixture=snapshot-context msp={} boundary=true",msp);
    assert_eq!(unsafe{(0xE000ED28 as *const u32).read_volatile()},0);
    hprintln!("SNAPSHOT_CONTEXT_SUMMARY index={} rows=24 legal=12 rejected=12 caller_restored=24 gpr=true fp={} control={} immediate_only=true valid=true",selected().0,selected().floating(),selected().control());
    hprintln!("PASS MPU case=snapshot-context result=0");crate::finish(true)
}
