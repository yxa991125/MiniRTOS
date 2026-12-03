//! Timeout/re-enrollment on level-triggered UART notifications, not ticket replay.
use crate::{app_state::CommandPrivate, task::{diagnostics::{TraceEvent,TraceEventKind},
    domain::{TaskPrivilege,reached}, protection as gate, scheduler,
    service_policy::Handle, syscall_abi::Operation, wait::{Wait,WaitStats}},
    uart_deadline_case::{Kind,RewaitCase,REWAIT_COUNT,WAIT_TICKS}, uart_io::{self,UartRole}};
use core::cell::RefCell;
use cortex_m::interrupt::{free,Mutex};
use cortex_m_semihosting::hprintln;

const APP:Handle=Handle::from_raw(0xC001_0300);
const CNC:Handle=Handle::from_raw(0xC001_0301);
const CLOCK:Handle=Handle::from_raw(0xC001_0702);
const UNKNOWN:u32=u32::MAX;
#[derive(Clone,Copy)]
struct Frame {address:usize,registered:u32,delivered:u32,selected:u32,status:u32,value:u32}
impl Frame {const EMPTY:Self=Self {address:0,registered:UNKNOWN,delivered:UNKNOWN,selected:UNKNOWN,status:UNKNOWN,value:UNKNOWN};}
#[derive(Clone,Copy)]
struct Plan {
    case:RewaitCase,frames:[Frame;2],blocks:usize,unblocks:usize,empty:bool,duplicate:bool,
    draining:bool,wire:usize,snapshot:Option<([u32;8],WaitStats,usize)>,
}
struct State {plan:Option<Plan>,completed:usize,baseline:bool,empty:usize,duplicates:usize}
static STATE:Mutex<RefCell<State>>=Mutex::new(RefCell::new(State {
    plan:None,completed:0,baseline:false,empty:0,duplicates:0,
}));
fn word(frame:usize,index:usize)->u32 {unsafe{((frame as *const u32).add(index)).read_volatile()}}
fn words(frame:usize)->[u32;8] {core::array::from_fn(|i|word(frame,i))}
fn operation(case:RewaitCase)->Operation {
    match case.kind() {Kind::Read=>Operation::UartRead,Kind::Write=>Operation::UartWrite,
        Kind::RxReady=>Operation::UartWaitRx,Kind::TxReady=>Operation::UartWaitTx}
}
pub fn trace(e:TraceEvent) {
    if e.pid!=1 {return;}
    free(|cs| {
        let mut s=STATE.borrow(cs).borrow_mut();let Some(p)=s.plan.as_mut() else{return;};
        if e.kind==TraceEventKind::TaskBlock {
            let frame=cortex_m::register::psp::read() as usize;
            let Some(TaskPrivilege::Protected(domain))=scheduler::task_privilege(1) else{panic!("UART rewait caller")};
            assert!(!domain.allows_fpu() && frame&7==0 && domain.stack_contains(frame,32));
            if (word(frame,0),word(frame,1))!=(operation(p.case).selector(),APP.raw()){return;}
            assert!(p.blocks<2);let i=p.blocks;
            if i==1 {
                assert_eq!(p.unblocks,1);assert_eq!(p.frames[0].status,p.case.old_status());
                assert!(reached(e.tick,p.frames[0].registered+WAIT_TICKS));
            }
            p.frames[i].address=frame;p.frames[i].registered=e.tick;p.blocks+=1;
        }
        if e.kind==TraceEventKind::TaskUnblock {
            if p.unblocks==p.blocks{return;}
            let f=&mut p.frames[p.unblocks];
            f.delivered=e.tick;f.status=word(f.address,0);f.value=word(f.address,1);p.unblocks+=1;
        }
        if e.kind==TraceEventKind::ContextSwitch && p.unblocks!=0 {
            let f=&mut p.frames[p.unblocks-1];if f.selected==UNKNOWN{f.selected=e.tick;}
        }
    });
}
pub fn control(value:u8) {
    if (0x90..0x90+REWAIT_COUNT as u8).contains(&value) {
        let index=(value-0x90) as usize;
        if index==0 {
            assert!(crate::uart_deadline_fixture::verified());
            let io=uart_io::app_stats();assert_eq!((io.tx_bytes,uart_io::checksum()),(7692,672147));
        }
        free(|cs| {
            let mut s=STATE.borrow(cs).borrow_mut();assert!(s.plan.is_none() && index==s.completed);
            if index==0{s.baseline=true;}
            s.plan=Some(Plan {case:RewaitCase::new(index).unwrap(),frames:[Frame::EMPTY;2],blocks:0,unblocks:0,
                empty:false,duplicate:false,draining:false,wire:0,snapshot:None});
        });
    } else {
        free(|cs| {let mut s=STATE.borrow(cs).borrow_mut();let p=s.plan.as_mut().unwrap();
            assert_eq!(value,0x50+p.case.0 as u8);assert_eq!((p.blocks,p.unblocks),(2,2));p.draining=true;});
    }
}
pub fn transmitted(byte:u8) {
    free(|cs| {let mut s=STATE.borrow(cs).borrow_mut();let Some(p)=s.plan.as_mut() else{return;};
        assert_eq!(byte,p.case.wire_byte(p.wire));p.wire+=1;});
}
pub fn before_irq(now:u32) {
    let plan=free(|cs|STATE.borrow(cs).borrow().plan);
    let Some(p)=plan else{return;};
    if p.blocks==2 && now==p.frames[1].registered+1 {
        assert_eq!(p.unblocks,1);let (stats,pending)=gate::probe_wait_snapshot();assert_eq!(pending,1);
        let io=uart_io::app_stats();assert_eq!((io.rx_pending,io.tx_pending),(0,if p.case.tx(){1024}else{0}));
        free(|cs|STATE.borrow(cs).borrow_mut().plan.as_mut().unwrap().snapshot=Some((words(p.frames[1].address),stats,pending)));
    }
    if p.blocks==2 && now==p.frames[1].registered+3 {
        assert!(p.empty && p.unblocks==1);assert_eq!(gate::probe_wait_snapshot().1,1);
        if p.case.tx(){uart_io::transmit();}else{uart_io::receive(&[p.case.late_byte()]);}
    }
    if p.draining {
        uart_io::transmit();
        if uart_io::app_stats().tx_pending==0 {finalize();}
    }
}
pub fn after_irq(now:u32) {
    let plan=free(|cs|STATE.borrow(cs).borrow().plan);let Some(p)=plan else{return;};
    if let Some((frame,stats,pending))=p.snapshot {
        assert_eq!(now,p.frames[1].registered+1);assert_eq!(words(p.frames[1].address),frame);
        assert_eq!(gate::probe_wait_snapshot(),(stats,pending));assert_eq!(p.unblocks,1);
        free(|cs| {let mut s=STATE.borrow(cs).borrow_mut();let p=s.plan.as_mut().unwrap();
            p.snapshot=None;p.empty=true;s.empty+=1;});
    }
    if p.blocks==2 && now==p.frames[1].registered+3 {
        assert_eq!(p.unblocks,2);let frame=words(p.frames[1].address);let stats=gate::probe_wait_snapshot();
        let io=uart_io::app_stats();gate::uart_irq(UartRole::AppUart);
        let next=uart_io::app_stats();assert_eq!((io.rx_pending,io.tx_pending),(next.rx_pending,next.tx_pending));
        assert_eq!(words(p.frames[1].address),frame);assert_eq!(gate::probe_wait_snapshot(),stats);assert_eq!(stats.1,0);
        free(|cs| {let mut s=STATE.borrow(cs).borrow_mut();s.plan.as_mut().unwrap().duplicate=true;s.duplicates+=1;});
    }
}
fn finalize() {
    free(|cs| {
        let mut s=STATE.borrow(cs).borrow_mut();let p=s.plan.take().unwrap();let [old,new]=p.frames;
        assert_eq!((old.status,old.value),(p.case.old_status(),0));assert_eq!(old.delivered,old.registered+WAIT_TICKS);
        assert_eq!((new.status,new.value),(0,p.case.value()));assert_eq!(new.delivered,new.registered+3);
        assert!(old.selected!=UNKNOWN && reached(new.registered,old.delivered) && new.selected!=UNKNOWN && reached(new.selected,new.delivered));
        assert!(p.empty && p.duplicate);assert_eq!(p.wire,p.case.wire_bytes());
        let io=uart_io::app_stats();assert_eq!((io.rx_pending,io.tx_pending),(0,0));
        hprintln!("UART_REWAIT_RESULT index={} kind={} old_registered={} old_deadline={} old_delivered={} old_selected={} new_registered={} event={} new_delivered={} new_selected={} old_status={} status={} value={} empty=1 duplicate=1 wire={} valid=true",
            p.case.0,p.case.name(),old.registered,old.registered+WAIT_TICKS,old.delivered,old.selected,
            new.registered,new.registered+3,new.delivered,new.selected,old.status,new.status,new.value,p.wire);
        s.completed+=1;
    });
}
fn command(byte:u8) {gate::uart_write(CNC,&[byte],Wait::Poll).unwrap();}
pub fn run(state:&mut CommandPrivate) {
    for index in 0..REWAIT_COUNT {
        let case=RewaitCase::new(index).unwrap();
        if case.tx() {
            state.output.fill(0x5A);gate::uart_write(APP,&state.output,Wait::Poll).unwrap();
            gate::uart_write(APP,&state.output,Wait::Poll).unwrap();
        }
        state.incoming[..64].fill(0xCC);state.incoming[64..].fill(0xDD);
        command(0x90+index as u8);gate::clock_sleep(CLOCK,2).unwrap();
        let old=match case.kind() {
            Kind::Read=>gate::uart_read(APP,&mut state.incoming[..64],Wait::For(WAIT_TICKS)).map(|n|n as u32),
            Kind::Write=>gate::uart_write(APP,b"OLD!",Wait::For(WAIT_TICKS)).map(|n|n as u32),
            Kind::RxReady=>gate::uart_wait_rx(APP,Wait::For(WAIT_TICKS)).map(|_|0),
            Kind::TxReady=>gate::uart_wait_tx(APP,64,Wait::For(WAIT_TICKS)).map(|_|0),
        };
        assert_eq!(old.unwrap_err().code as u32,case.old_status());
        let new=match case.kind() {
            Kind::Read=>gate::uart_read(APP,&mut state.incoming[64..128],Wait::Forever).map(|n|n as u32),
            Kind::Write=>gate::uart_write(APP,b"NEW!",Wait::Forever).map(|n|n as u32),
            Kind::RxReady=>gate::uart_wait_rx(APP,Wait::Forever).map(|_|0),
            Kind::TxReady=>gate::uart_wait_tx(APP,64,Wait::Forever).map(|_|0),
        };
        assert_eq!(new,Ok(case.value()));assert!(state.incoming[..64].iter().all(|b|*b==0xCC));
        if case.kind()==Kind::RxReady {assert_eq!(gate::uart_read(APP,&mut state.incoming[64..65],Wait::Poll),Ok(1));}
        if case.tx(){assert!(state.incoming[64..].iter().all(|b|*b==0xDD));}
        else {assert_eq!(state.incoming[64],case.late_byte());assert!(state.incoming[65..].iter().all(|b|*b==0xDD));}
        command(0x50+index as u8);gate::clock_sleep(CLOCK,24).unwrap();
        assert_eq!((gate::uart_stats(APP).unwrap().rx_pending,gate::uart_stats(APP).unwrap().tx_pending),(0,0));
    }
}
pub fn verified()->bool {
    let (stats,pending)=gate::probe_wait_snapshot();
    let valid=free(|cs| {let s=STATE.borrow(cs).borrow();s.baseline && s.plan.is_none() && s.completed==REWAIT_COUNT && s.empty==4 && s.duplicates==4})
        && stats.started==24 && stats.granted==10 && stats.timed_out==14 && stats.cancelled==0 && stats.failed==0 && pending==0;
    hprintln!("UART_REWAIT_SUMMARY cases=4 empty=4 duplicates=4 started={} granted={} timed_out={} pending={} valid={}",
        stats.started,stats.granted,stats.timed_out,pending,valid);
    valid
}
