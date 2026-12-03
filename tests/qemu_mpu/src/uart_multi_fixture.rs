//! Dedicated service actors, real MPU/SVC/wait selection, fixed test-device IRQs.
use crate::{app_state::CommandPrivate, task::{diagnostics::{TraceEvent,TraceEventKind},
    domain::{Domain,F411_DOMAINS,TaskPrivilege,reached}, image::BootImage,
    protection as gate, scheduler, service_policy::{Handle,MAX_SERVICE_OBJECTS,ObjectKind,Operation as Right,PolicyBuilder},
    syscall_abi::Operation, wait::Wait}, uart_io::{self,UartRole}, uart_multi_case::{Case,Kind,MixedCase,COUNT,MIXED_COUNT,WAIT}};
use core::cell::RefCell;
use core::sync::atomic::{AtomicU32,Ordering};
use cortex_m::interrupt::{Mutex,free};
use cortex_m_semihosting::hprintln;

const APP: Handle=Handle::from_raw(0xC001_0300);
const CNC: Handle=Handle::from_raw(0xC001_0301);
const CLOCK: Handle=Handle::from_raw(0xC001_0702);
const UNKNOWN: u32=u32::MAX;
static STARTUP_WAITERS:AtomicU32=AtomicU32::new(0);
fn start(actor:usize)->Handle {Handle::from_raw(0xC001_0103+actor as u32)}
fn done(actor:usize)->Handle {Handle::from_raw(0xC001_0107+actor as u32)}
#[repr(C)]
struct Private { input:[u8;64], output:[u8;512] }
#[derive(Clone,Copy)]
struct Frame {address:usize,registered:u32,delivered:u32,selected:u32,status:u32,value:u32}
impl Frame {const EMPTY:Self=Self {address:0,registered:UNKNOWN,delivered:UNKNOWN,selected:UNKNOWN,status:UNKNOWN,value:UNKNOWN};}
#[derive(Clone,Copy)]
struct Plan {
    case:Case,frames:[Frame;2],block_order:[usize;2],blocks:usize,
    order:[usize;2],unblocks:usize,fire:u32,pulses:usize,draining:bool,wire:usize,
}
struct State {plan:Option<Plan>,completed:usize,empty:usize,duplicates:usize,original_verified:bool}
static STATE:Mutex<RefCell<State>>=Mutex::new(RefCell::new(State {plan:None,completed:0,empty:0,duplicates:0,original_verified:false}));
#[derive(Clone,Copy)]
struct MixedPlan {
    case:MixedCase,frames:[Frame;2],blocks:usize,unblocks:usize,fire:u32,pulses:usize,
    draining:bool,wire:usize,expired_checked:bool,arrival_tick:u32,blocked:[[u32;8];2],
}
struct MixedState {plan:Option<MixedPlan>,completed:usize,empty:usize,duplicates:usize}
static MIXED:Mutex<RefCell<MixedState>>=Mutex::new(RefCell::new(MixedState {plan:None,completed:0,empty:0,duplicates:0}));

#[inline(never)]
fn policy()->gate::ServicePolicy {
    let mut b=const {PolicyBuilder::<MAX_SERVICE_OBJECTS,8>::new()};
    b.define(0,ObjectKind::Uart).unwrap(); b.define(1,ObjectKind::Uart).unwrap(); b.define(2,ObjectKind::Clock).unwrap();
    for slot in 3..11 {b.define(slot,ObjectKind::Signal).unwrap();}
    for pid in 1..=5 {b.grant(pid,CLOCK,Right::ClockSleep).unwrap();}
    for op in [Right::UartRead,Right::UartWrite,Right::UartStats] {b.grant(1,APP,op).unwrap();}
    b.grant(1,CNC,Right::UartWrite).unwrap();
    for actor in 0..4 {
        b.grant(1,start(actor),Right::SignalGive).unwrap(); b.grant(1,done(actor),Right::SignalWait).unwrap();
        b.grant(actor+2,start(actor),Right::SignalWait).unwrap(); b.grant(actor+2,done(actor),Right::SignalGive).unwrap();
        for op in [Right::UartRead,Right::UartWrite,Right::UartWaitRx,Right::UartWaitTx] {b.grant(actor+2,APP,op).unwrap();}
    }
    b.finish()
}
fn domain(index:usize)->Domain {let mut d=F411_DOMAINS[index];d.permissions=Domain::PROBE;d}
#[inline(never)]
fn images()->[BootImage;5] {
    unsafe {[
        BootImage::zeroed::<CommandPrivate>(domain(1),1,coordinator).unwrap(),
        BootImage::zeroed::<Private>(domain(0),4,a).unwrap(),
        BootImage::zeroed::<Private>(domain(2),2,b).unwrap(),
        BootImage::zeroed::<Private>(domain(3),2,c).unwrap(),
        BootImage::zeroed::<Private>(domain(4),2,d).unwrap(),
    ]}
}
pub fn register() {
    let images=images();let pids=scheduler::preview_boot_images(&images).unwrap();assert_eq!(pids,[1,2,3,4,5]);
    gate::create_boot_system_with_devices(&images,&pids,policy(),&[],&[],&[
        gate::UartSpec {slot:0,port:gate::UartPort::App},gate::UartSpec {slot:1,port:gate::UartPort::Cnc},
    ]).unwrap();
    scheduler::set_trace_hook(Some(trace));
}
fn operation(kind:Kind)->Operation {
    match kind {Kind::Read=>Operation::UartRead,Kind::Write=>Operation::UartWrite,
        Kind::RxReady=>Operation::UartWaitRx,Kind::TxReady=>Operation::UartWaitTx}
}
fn word(address:usize,index:usize)->u32 {unsafe {((address as *const u32).add(index)).read_volatile()}}
fn trace(e:TraceEvent) {
    if e.kind==TraceEventKind::TaskBlock && (2..=5).contains(&e.pid) {
        let frame=cortex_m::register::psp::read() as usize;
        if word(frame,0)==Operation::SignalWait.selector() && word(frame,1)==start(e.pid-2).raw() {
            STARTUP_WAITERS.fetch_or(1<<(e.pid-2),Ordering::Relaxed);
        }
    }
    mixed_trace(e);
    free(|cs| {
        let mut s=STATE.borrow(cs).borrow_mut();let Some(p)=s.plan.as_mut() else {return;};
        let Some(i)=p.case.enrolled().iter().position(|pid|*pid==e.pid) else {return;};
        let f=&mut p.frames[i];
        if e.kind==TraceEventKind::TaskBlock && f.address==0 {
            let frame=cortex_m::register::psp::read() as usize;
            let Some(TaskPrivilege::Protected(domain))=scheduler::task_privilege(e.pid) else {panic!("unprotected UART actor")};
            assert!(!domain.allows_fpu() && frame & 7==0 && domain.stack_contains(frame,32));
            if word(frame,0)!=operation(p.case.kind()).selector() || word(frame,1)!=APP.raw(){return;}
            assert!(p.blocks<2);p.block_order[p.blocks]=e.pid;p.blocks+=1;
            f.address=frame;f.registered=e.tick;
        }
        if e.kind==TraceEventKind::TaskUnblock && f.address!=0 {
            assert!(p.unblocks<2,"duplicate UART completion");p.order[p.unblocks]=e.pid;p.unblocks+=1;
            assert_eq!(f.delivered,UNKNOWN);f.delivered=e.tick;f.status=word(f.address,0);f.value=word(f.address,1);
        }
        if e.kind==TraceEventKind::ContextSwitch && f.delivered!=UNKNOWN && f.selected==UNKNOWN {f.selected=e.tick;}
    });
}
fn frames()->[[u32;8];2] {
    free(|cs| {let p=STATE.borrow(cs).borrow().plan.unwrap();
        core::array::from_fn(|i|core::array::from_fn(|j|word(p.frames[i].address,j)))})
}
fn duplicate(empty:bool) {
    let before=frames();let io=uart_io::app_stats();let (stats,pending)=gate::probe_wait_snapshot();
    gate::uart_irq(UartRole::AppUart);
    let after=uart_io::app_stats();let (next,count)=gate::probe_wait_snapshot();
    assert_eq!(frames(),before);assert_eq!((io.rx_pending,io.tx_pending),(after.rx_pending,after.tx_pending));
    assert_eq!((stats.granted,pending),(next.granted,count));
    free(|cs| {let mut s=STATE.borrow(cs).borrow_mut();if empty{s.empty+=1}else{s.duplicates+=1}});
}
fn transmitted(byte:u8) {
    free(|cs| {let mut s=STATE.borrow(cs).borrow_mut();let p=s.plan.as_mut().unwrap();
        assert!(p.wire<p.case.wire_bytes());assert_eq!(byte,p.case.wire_byte(p.wire));p.wire+=1;});
}
fn pulse() {
    let case=free(|cs|STATE.borrow(cs).borrow().plan.unwrap().case);
    if case.tx(){transmitted(uart_io::multi_transmit_one().expect("TX ring unexpectedly empty"));}
    else {let rank=free(|cs|STATE.borrow(cs).borrow().plan.unwrap().pulses-1);uart_io::receive(&[case.byte(rank)]);}
    gate::uart_irq(UartRole::AppUart);
    let p=free(|cs|STATE.borrow(cs).borrow().plan.unwrap());
    assert_eq!(p.unblocks,if case.consuming(){p.pulses}else{2});
    let io=uart_io::app_stats();
    assert_eq!(if case.tx(){io.tx_pending}else{io.rx_pending},
        if case.kind()==Kind::Write {1024}else if case.kind()==Kind::TxReady {1023}
        else if case.kind()==Kind::RxReady {1}else{0});
    duplicate(false);
}
fn control(byte:u8,now:u32) {
    if (0x80..0x80+COUNT as u8).contains(&byte) {
        if byte==0x80 {
            let(stats,pending)=gate::probe_wait_snapshot();let mask=STARTUP_WAITERS.load(Ordering::Relaxed);
            assert_eq!((stats.started,stats.granted,pending,mask),(4,0,4,15));
            hprintln!("UART_MULTI_STARTUP started=4 granted=0 pending=4 actors=15 valid=true");
        }
        free(|cs| {let mut s=STATE.borrow(cs).borrow_mut();let index=(byte-0x80) as usize;
            assert!(s.plan.is_none() && index==s.completed);s.plan=Some(Plan {
                case:Case::new(index).unwrap(),frames:[Frame::EMPTY;2],block_order:[0;2],blocks:0,
                order:[0;2],unblocks:0,fire:UNKNOWN,pulses:0,draining:false,wire:0});});
    } else if (0x40..0x40+COUNT as u8).contains(&byte) {
        free(|cs| {let mut s=STATE.borrow(cs).borrow_mut();let p=s.plan.as_mut().unwrap();
            assert_eq!(p.case.0,(byte-0x40) as usize);assert_eq!(p.blocks,2);assert_eq!(p.block_order,p.case.enrolled());
            assert!(p.frames[0].registered<=p.frames[1].registered && p.unblocks==0);
            p.fire=now+1;});
        let case=free(|cs|STATE.borrow(cs).borrow().plan.unwrap().case);
        // The blocked SVC writes a provisional zero reply before PendSV.
        // Completion is the wait-owner transition/unblock, not that R0 value.
        // Two inactive actors still own start-signal waits in the priority
        // half; they sleep after finishing it. No stack sampling is required.
        assert_eq!(gate::probe_wait_snapshot().1,if case.0<4 {4}else{2});
        duplicate(true);
    } else {
        free(|cs| {let mut s=STATE.borrow(cs).borrow_mut();let p=s.plan.as_mut().unwrap();
            assert_eq!(byte,0x20+p.case.0 as u8);assert_eq!(p.unblocks,2);p.draining=true;});
    }
}
fn finalize() {
    free(|cs| {
        let mut s=STATE.borrow(cs).borrow_mut();let p=s.plan.take().unwrap();let case=p.case;
        assert_eq!(p.order,case.granted());assert_eq!(p.wire,case.wire_bytes());
        for (i,pid) in case.enrolled().into_iter().enumerate() {
            let f=p.frames[i];let rank=case.granted().iter().position(|x|*x==pid).unwrap();
            let event=p.fire+if case.consuming(){rank as u32*5}else{0};
            assert_eq!((f.status,f.value,f.delivered),(0,case.value(),event));
            assert!(f.selected!=UNKNOWN && reached(f.selected,f.delivered) && !reached(f.delivered,f.registered+WAIT));
        }
        let io=uart_io::app_stats();assert_eq!((io.rx_pending,io.tx_pending),(0,0));
        hprintln!("UART_MULTI_RESULT index={} kind={} policy={} enrolled={},{} granted={},{} registered={},{} delivered={},{} selected={},{} pulses={} value={} wire={} status={},{} valid=true",
            case.0,case.name(),case.policy(),p.block_order[0],p.block_order[1],p.order[0],p.order[1],
            p.frames[0].registered,p.frames[1].registered,p.frames[0].delivered,p.frames[1].delivered,
            p.frames[0].selected,p.frames[1].selected,p.pulses,case.value(),p.wire,p.frames[0].status,p.frames[1].status);
        s.completed+=1;
    });
}
pub fn on_tick(now:u32) {
    assert!(now<2000,"UART multi fixture deadline");
    if let Some(byte)=uart_io::control(){
        if byte==0xB0 {
            assert!(verified_original());
            free(|cs|STATE.borrow(cs).borrow_mut().original_verified=true);
        } else if byte>=0x90 || (0x60..0x60+MIXED_COUNT as u8).contains(&byte)
            || (0x30..0x30+MIXED_COUNT as u8).contains(&byte) {mixed_control(byte,now);}
        else {control(byte,now);}
    }
    mixed_tick(now);
    let fire=free(|cs| {let mut s=STATE.borrow(cs).borrow_mut();let Some(p)=s.plan.as_mut() else{return false;};
        if p.fire!=UNKNOWN && p.pulses < if p.case.consuming(){2}else{1}
            && now==p.fire+p.pulses as u32*5 {p.pulses+=1;true}else{false}});
    if fire {pulse();}
    let drain=free(|cs|STATE.borrow(cs).borrow().plan.is_some_and(|p|p.draining));
    if drain {
        for _ in 0..64 {if let Some(byte)=uart_io::multi_transmit_one(){transmitted(byte)}else{break}}
        if uart_io::app_stats().tx_pending==0 {finalize();}
    }
}
fn command(byte:u8){gate::uart_write(CNC,&[byte],Wait::Poll).unwrap();}
fn coordinator(s:&'static mut CommandPrivate)->! {
    assert!(gate::is_unprivileged_thread());
    // All four start waits must be registered before any start token is given.
    // Fixed sleeps between later stimuli do not establish this initial barrier.
    for _ in 0..100 {
        if gate::call(gate::PROBE_WAIT_STATS,4,0,0)==4 {break;}
        gate::clock_sleep(CLOCK,1).unwrap();
    }
    assert_eq!(gate::call(gate::PROBE_WAIT_STATS,4,0,0),4);
    for index in 0..COUNT {
        let case=Case::new(index).unwrap();let io=gate::uart_stats(APP).unwrap();assert_eq!((io.rx_pending,io.tx_pending),(0,0));
        if case.tx(){s.output.fill(0x5A);gate::uart_write(APP,&s.output,Wait::Poll).unwrap();gate::uart_write(APP,&s.output,Wait::Poll).unwrap();}
        command(0x80+index as u8);gate::clock_sleep(CLOCK,2).unwrap();
        for pid in case.enrolled(){gate::give_signal(start(pid-2)).unwrap();gate::clock_sleep(CLOCK,2).unwrap();}
        command(0x40+index as u8);gate::clock_sleep(CLOCK,20).unwrap();
        for pid in case.enrolled(){gate::wait_signal(done(pid-2),Wait::Poll).unwrap();}
        if case.kind()==Kind::RxReady {
            s.incoming.fill(0xCC);assert_eq!(gate::uart_read(APP,&mut s.incoming[..1],Wait::Poll),Ok(1));
            assert_eq!(s.incoming[0],case.byte(0));assert!(s.incoming[1..].iter().all(|b|*b==0xCC));
        }
        command(0x20+index as u8);gate::clock_sleep(CLOCK,30).unwrap();
    }
    command(0xB0);gate::clock_sleep(CLOCK,2).unwrap();
    mixed_coordinator(s);
    let _=gate::call(gate::PROBE_RESULT,0,0,0);loop {core::hint::spin_loop();}
}
fn actor(s:&'static mut Private,role:usize)->! {
    assert!(gate::is_unprivileged_thread());
    for turn in 0..4 {
        gate::wait_signal(start(role),Wait::Forever).unwrap();
        let case=Case::new(turn+if role<2{0}else{4}).unwrap();s.input.fill(0xCC);s.output[0]=0x30+role as u8;
        match case.kind() {
            Kind::Read=>{
                assert_eq!(gate::uart_read(APP,&mut s.input[..1],Wait::For(WAIT)),Ok(1));
                let rank=case.granted().iter().position(|pid|*pid==role+2).unwrap();assert_eq!(s.input[0],case.byte(rank));
                assert!(s.input[1..].iter().all(|b|*b==0xCC));
            }
            Kind::Write=>assert_eq!(gate::uart_write(APP,&s.output[..1],Wait::For(WAIT)),Ok(1)),
            Kind::RxReady=>gate::uart_wait_rx(APP,Wait::For(WAIT)).unwrap(),
            Kind::TxReady=>gate::uart_wait_tx(APP,1,Wait::For(WAIT)).unwrap(),
        }
        if case.kind()!=Kind::Read {assert!(s.input.iter().all(|b|*b==0xCC));}
        s.output[0]=0xEE;gate::give_signal(done(role)).unwrap();
    }
    if role>=2 {mixed_actor(s,role);}
    loop {gate::clock_sleep(CLOCK,100_000).unwrap();}
}
fn a(s:&'static mut Private)->!{actor(s,0)}
fn b(s:&'static mut Private)->!{actor(s,1)}
fn c(s:&'static mut Private)->!{actor(s,2)}
fn d(s:&'static mut Private)->!{actor(s,3)}
fn verified_original()->bool {
    let (stats,pending)=gate::probe_wait_snapshot();let io=uart_io::app_stats();
    let (finished,cases,empty,duplicates)=free(|cs| {let s=STATE.borrow(cs).borrow();(s.plan.is_none(),s.completed,s.empty,s.duplicates)});
    let valid=finished && cases==COUNT && empty==8 && duplicates==12 && stats.started==32 && stats.granted==32
        && pending==0 && stats.timed_out==0 && stats.cancelled==0 && stats.failed==0
        && io.rx_bytes==6 && io.tx_bytes==4100 && io.rx_pending==0 && io.tx_pending==0 && uart_io::checksum()==368838;
    hprintln!("UART_MULTI_SUMMARY cases={} empty={} duplicates={} rx_bytes={} tx_bytes={} checksum={} started={} granted={} pending={} timed_out={} valid={}",
        cases,empty,duplicates,io.rx_bytes,io.tx_bytes,uart_io::checksum(),stats.started,stats.granted,pending,stats.timed_out,valid);
    valid
}

fn mixed_trace(e:TraceEvent) {
    free(|cs| {
        let mut s=MIXED.borrow(cs).borrow_mut();let Some(p)=s.plan.as_mut() else{return;};
        let Some(rank)=[5,4].iter().position(|pid|*pid==e.pid) else{return;};
        if e.kind==TraceEventKind::TaskBlock && p.frames[rank].address==0 {
            let frame=cortex_m::register::psp::read() as usize;
            let Some(TaskPrivilege::Protected(domain))=scheduler::task_privilege(e.pid) else{panic!("unprotected mixed UART actor")};
            assert!(!domain.allows_fpu() && frame & 7==0 && domain.stack_contains(frame,32));
            if word(frame,0)!=operation(p.case.kinds()[rank]).selector() || word(frame,1)!=APP.raw(){return;}
            assert_eq!(p.blocks,rank,"mixed enrollment order");p.blocks+=1;
            p.frames[rank].address=frame;p.frames[rank].registered=e.tick;
        }
        if e.kind==TraceEventKind::TaskUnblock && p.frames[rank].address!=0 {
            assert_eq!(p.unblocks,rank,"mixed completion order/duplicate");p.unblocks+=1;
            let f=&mut p.frames[rank];assert_eq!(f.delivered,UNKNOWN);
            f.delivered=e.tick;f.status=word(f.address,0);f.value=word(f.address,1);
        }
        let f=&mut p.frames[rank];
        if e.kind==TraceEventKind::ContextSwitch && f.delivered!=UNKNOWN && f.selected==UNKNOWN {f.selected=e.tick;}
    });
}
fn mixed_frames()->[[u32;8];2] {
    free(|cs| {let p=MIXED.borrow(cs).borrow().plan.unwrap();
        core::array::from_fn(|i|core::array::from_fn(|j|word(p.frames[i].address,j)))})
}
fn mixed_duplicate(empty:bool) {
    let before=mixed_frames();let io=uart_io::app_stats();let (stats,pending)=gate::probe_wait_snapshot();
    gate::uart_irq(UartRole::AppUart);
    let after=uart_io::app_stats();let (next,count)=gate::probe_wait_snapshot();
    assert_eq!(mixed_frames(),before);
    assert_eq!((io.rx_pending,io.tx_pending,io.rx_bytes,io.tx_bytes),
        (after.rx_pending,after.tx_pending,after.rx_bytes,after.tx_bytes));
    assert_eq!((stats.started,stats.granted,stats.timed_out,stats.cancelled,stats.failed,pending),
        (next.started,next.granted,next.timed_out,next.cancelled,next.failed,count));
    free(|cs| {let mut s=MIXED.borrow(cs).borrow_mut();if empty{s.empty+=1}else{s.duplicates+=1}});
}
fn mixed_transmitted(byte:u8) {
    free(|cs| {let mut s=MIXED.borrow(cs).borrow_mut();let p=s.plan.as_mut().unwrap();
        assert!(p.wire<p.case.wire_bytes());assert_eq!(byte,p.case.wire_byte(p.wire));p.wire+=1;});
}
fn mixed_pulse() {
    let p=free(|cs|MIXED.borrow(cs).borrow().plan.unwrap());let case=p.case;let pulse=p.pulses-1;
    let before=mixed_frames();
    if case.tx() {
        for _ in 0..case.released(pulse) {mixed_transmitted(uart_io::multi_transmit_one().expect("mixed TX empty"));}
    } else {uart_io::receive(&[case.rx_byte(pulse)]);}
    gate::uart_irq(UartRole::AppUart);
    let next=free(|cs|MIXED.borrow(cs).borrow().plan.unwrap());
    assert_eq!(next.unblocks,case.completed(pulse));
    for rank in next.unblocks..2 {assert_eq!(mixed_frames()[rank],before[rank],"blocked mixed frame changed");}
    let io=uart_io::app_stats();
    assert_eq!(if case.tx(){io.tx_pending}else{io.rx_pending},case.ring_after(pulse));
    assert_eq!(gate::probe_wait_snapshot().1,2-next.unblocks);
    hprintln!("UART_MIXED_EVENT index={} pulse={} tick={} released={} completed={} ring={} pending={} blocked_unchanged=true",
        case.0,pulse,crate::timer::systick::now(),case.released(pulse),next.unblocks,case.ring_after(pulse),2-next.unblocks);
    mixed_duplicate(false);
}
fn mixed_control(byte:u8,now:u32) {
    if (0x90..0x90+MIXED_COUNT as u8).contains(&byte) {
        assert!(free(|cs|STATE.borrow(cs).borrow().original_verified));
        free(|cs| {let mut s=MIXED.borrow(cs).borrow_mut();let index=(byte-0x90) as usize;
            assert!(s.plan.is_none() && index==s.completed);s.plan=Some(MixedPlan {
                case:MixedCase::new(index).unwrap(),frames:[Frame::EMPTY;2],blocks:0,unblocks:0,
                fire:UNKNOWN,pulses:0,draining:false,wire:0,expired_checked:false,arrival_tick:UNKNOWN,blocked:[[0;8];2]});});
    } else if (0x60..0x60+MIXED_COUNT as u8).contains(&byte) {
        free(|cs| {let mut s=MIXED.borrow(cs).borrow_mut();let p=s.plan.as_mut().unwrap();
            assert_eq!(byte,0x60+p.case.0 as u8);assert_eq!((p.blocks,p.unblocks),(2,0));
            assert!(p.frames[0].registered<=p.frames[1].registered);
            p.fire=if p.case.expires(){p.frames[0].registered+WAIT-p.case.delivered_offset(0)}else{now+1};});
        assert_eq!(gate::probe_wait_snapshot().1,2);mixed_duplicate(true);
        let blocked=mixed_frames();free(|cs|MIXED.borrow(cs).borrow_mut().plan.as_mut().unwrap().blocked=blocked);
    } else if byte==0xA0 {
        let p=free(|cs|MIXED.borrow(cs).borrow().plan.unwrap());
        assert!(p.case.arrival() && p.arrival_tick==UNKNOWN && now>p.fire && now<p.fire+5 && p.unblocks==0);
        assert_eq!(mixed_frames(),p.blocked);assert_eq!(gate::probe_wait_snapshot().1,2);
        assert_eq!(uart_io::app_stats().tx_pending,1024);
        free(|cs|MIXED.borrow(cs).borrow_mut().plan.as_mut().unwrap().arrival_tick=now);
        hprintln!("UART_ARRIVAL_RESULT index=7 tick={} fire={} deadline={} inserted=1 pending=2 ring=1024 frames_unchanged=true valid=true",
            now,p.fire,p.frames[0].registered+WAIT);
    } else {
        free(|cs| {let mut s=MIXED.borrow(cs).borrow_mut();let p=s.plan.as_mut().unwrap();
            assert_eq!(byte,0x30+p.case.0 as u8);assert_eq!(p.unblocks,2);p.draining=true;});
    }
}
fn mixed_finalize() {
    free(|cs| {
        let mut s=MIXED.borrow(cs).borrow_mut();let p=s.plan.take().unwrap();let case=p.case;
        assert_eq!((p.blocks,p.unblocks,p.pulses,p.wire),(2,2,case.pulses(),case.wire_bytes()));
        for rank in 0..2 {
            let f=p.frames[rank];let timeout=case.expires() && rank==0;
            assert_eq!((f.status,f.value,f.delivered),(if timeout{15}else{0},case.values()[rank],p.fire+case.delivered_offset(rank)));
            assert!(f.selected!=UNKNOWN && reached(f.selected,f.delivered));
            if timeout {assert_eq!(f.delivered,f.registered+WAIT);}else{assert!(!reached(f.delivered,f.registered+WAIT));}
        }
        if case.expires(){assert!(p.expired_checked);}
        let io=uart_io::app_stats();assert_eq!((io.rx_pending,io.tx_pending),(0,0));
        hprintln!("UART_MIXED_RESULT index={} kind={} enrolled=5,4 completed_order=5,4 lengths={},{} registered={},{} fire={} delivered={},{} selected={},{} pulses={} value={},{} wire={} status={},0 valid=true",
            case.0,case.name(),case.lengths()[0],case.lengths()[1],p.frames[0].registered,p.frames[1].registered,p.fire,
            p.frames[0].delivered,p.frames[1].delivered,p.frames[0].selected,p.frames[1].selected,
            p.pulses,case.values()[0],case.values()[1],p.wire,p.frames[0].status);
        s.completed+=1;
    });
}
fn mixed_tick(now:u32) {
    let expiry=free(|cs|MIXED.borrow(cs).borrow().plan.filter(|p|p.case.expires() && p.fire!=UNKNOWN && now==p.frames[0].registered+WAIT+1));
    if let Some(p)=expiry {
        let deadline=p.frames[0].registered+WAIT;let io=uart_io::app_stats();
        hprintln!("UART_PROGRESS_OBSERVATION index={} deadline={} observed={} completed={} delivered={},{} status={},{} pending={} ring={} last_irq={} arrival={}",
            p.case.0,deadline,now,p.unblocks,p.frames[0].delivered,p.frames[1].delivered,
            p.frames[0].status,p.frames[1].status,gate::probe_wait_snapshot().1,io.tx_pending,
            p.fire+(p.pulses-1) as u32*5,p.arrival_tick);
        assert_eq!(p.unblocks,2,"ready UART successor stranded after head expiry");
        assert_eq!((p.frames[0].delivered,p.frames[1].delivered),(deadline,deadline));
        assert_eq!((p.frames[0].status,p.frames[1].status),(15,0));
        assert_eq!(gate::probe_wait_snapshot().1,0);
        assert_eq!(io.tx_pending,if p.case.arrival(){1023}else{1024});
        assert_eq!(p.frames[1].registered,p.frames[0].registered+2);
        if p.case.arrival(){assert!(p.arrival_tick>p.fire && p.arrival_tick<p.fire+5);}
        free(|cs|MIXED.borrow(cs).borrow_mut().plan.as_mut().unwrap().expired_checked=true);
        hprintln!("UART_PROGRESS_RESULT index={} deadline={} observed={} tail_deadline={} delivered={},{} status=15,0 pending=0 ring={} last_irq={} valid=true",
            p.case.0,deadline,now,p.frames[1].registered+WAIT,deadline,deadline,io.tx_pending,p.fire+(p.pulses-1) as u32*5);
    }
    let fire=free(|cs| {let mut s=MIXED.borrow(cs).borrow_mut();let Some(p)=s.plan.as_mut() else{return false;};
        if p.fire!=UNKNOWN && p.pulses<p.case.pulses() && now==p.fire+p.pulses as u32*5 {p.pulses+=1;true}else{false}});
    if fire {mixed_pulse();}
    if free(|cs|MIXED.borrow(cs).borrow().plan.is_some_and(|p|p.draining)) {
        for _ in 0..64 {if let Some(byte)=uart_io::multi_transmit_one(){mixed_transmitted(byte)}else{break}}
        if uart_io::app_stats().tx_pending==0 {mixed_finalize();}
    }
}
fn mixed_coordinator(s:&'static mut CommandPrivate) {
    for index in 0..MIXED_COUNT {
        let case=MixedCase::new(index).unwrap();let io=gate::uart_stats(APP).unwrap();assert_eq!((io.rx_pending,io.tx_pending),(0,0));
        if case.tx() {s.output.fill(0x5A);gate::uart_write(APP,&s.output,Wait::Poll).unwrap();gate::uart_write(APP,&s.output,Wait::Poll).unwrap();}
        command(0x90+index as u8);gate::clock_sleep(CLOCK,2).unwrap();
        for pid in [5,4] {gate::give_signal(start(pid-2)).unwrap();gate::clock_sleep(CLOCK,2).unwrap();}
        command(0x60+index as u8);
        if case.arrival() {
            let mut inserted=false;
            for _ in 0..WAIT {
                if gate::uart_stats(APP).unwrap().tx_pending==1023 {
                    assert_eq!(gate::uart_write(APP,&[0xA5],Wait::Poll),Ok(1));command(0xA0);inserted=true;break;
                }
                gate::clock_sleep(CLOCK,1).unwrap();
            }
            assert!(inserted,"new caller never observed space");
        }
        gate::clock_sleep(CLOCK,if case.expires(){110}else{20}).unwrap();
        for pid in [5,4] {gate::wait_signal(done(pid-2),Wait::Poll).unwrap();}
        if index==0 {
            s.incoming.fill(0xCC);assert_eq!(gate::uart_read(APP,&mut s.incoming[..1],Wait::Poll),Ok(1));
            assert_eq!(s.incoming[0],case.rx_byte(1));assert!(s.incoming[1..].iter().all(|b|*b==0xCC));
        }
        command(0x30+index as u8);gate::clock_sleep(CLOCK,30).unwrap();
    }
}
fn mixed_actor(s:&'static mut Private,role:usize) {
    let rank=if role==3 {0}else{1};
    for index in 0..MIXED_COUNT {
        // Polling preserves the independent original eight-case wait counters.
        loop {
            match gate::wait_signal(start(role),Wait::Poll) {
                Ok(())=>break,
                Err(error)=>assert_eq!(error.code,crate::task::syscall_abi::ErrorCode::TimedOut),
            }
            gate::clock_sleep(CLOCK,1).unwrap();
        }
        let case=MixedCase::new(index).unwrap();s.input.fill(0xCC);s.output.fill(case.writer_byte(rank));
        match case.kinds()[rank] {
            Kind::Read=>{
                assert_eq!(gate::uart_read(APP,&mut s.input[..1],Wait::For(WAIT)),Ok(1));
                assert_eq!(s.input[0],case.rx_byte(0));assert!(s.input[1..].iter().all(|b|*b==0xCC));
            }
            Kind::Write=>{
                let result=gate::uart_write(APP,&s.output[..case.lengths()[rank]],Wait::For(WAIT));
                if case.expires() && rank==0 {assert_eq!(result.unwrap_err().code,crate::task::syscall_abi::ErrorCode::TimeoutNotSubmitted);}
                else {assert_eq!(result,Ok(case.lengths()[rank]));}
            }
            Kind::RxReady=>gate::uart_wait_rx(APP,Wait::For(WAIT)).unwrap(),
            Kind::TxReady=>gate::uart_wait_tx(APP,case.lengths()[rank],Wait::For(WAIT)).unwrap(),
        }
        if case.kinds()[rank]!=Kind::Read {assert!(s.input.iter().all(|b|*b==0xCC));}
        s.output.fill(0xEE);gate::give_signal(done(role)).unwrap();
    }
}
pub fn verified()->bool {
    let (stats,pending)=gate::probe_wait_snapshot();let io=uart_io::app_stats();
    let (finished,cases,empty,duplicates)=free(|cs| {let s=MIXED.borrow(cs).borrow();(s.plan.is_none(),s.completed,s.empty,s.duplicates)});
    let valid=free(|cs|STATE.borrow(cs).borrow().original_verified) && finished && cases==MIXED_COUNT
        && empty==8 && duplicates==16 && stats.started==48 && stats.granted==46
        && pending==0 && stats.timed_out==2 && stats.cancelled==0 && stats.failed==0
        && io.rx_bytes==9 && io.tx_bytes==11272 && io.rx_pending==0 && io.tx_pending==0 && uart_io::checksum()==1025702;
    hprintln!("UART_MIXED_SUMMARY cases={} empty={} duplicates={} rx_bytes={} tx_bytes={} checksum={} started={} granted={} pending={} timed_out={} valid={}",
        cases,empty,duplicates,io.rx_bytes,io.tx_bytes,uart_io::checksum(),stats.started,stats.granted,pending,stats.timed_out,valid);
    valid
}
