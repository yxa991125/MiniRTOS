//! Real SysTick edges and a trusted priority-zero blocker; no running-clock rewrite.
use crate::{app_state::CommandPrivate, task::{diagnostics::{TraceEvent,TraceEventKind},
    domain::{TaskPrivilege,TaskSpec,reached}, protection as gate, scheduler,
    syscall_abi::Operation, wait::Wait}, uart_deadline_case::{Case,Kind,WrapCase,COUNT,WAIT_TICKS},
    uart_io::{self,UartRole}};
use core::{cell::RefCell,sync::atomic::{AtomicU32,Ordering}};
use cortex_m::interrupt::{Mutex,free};
use cortex_m_semihosting::hprintln;
const APP: crate::task::service_policy::Handle = crate::task::service_policy::Handle::from_raw(0xC001_0300);
const CNC: crate::task::service_policy::Handle = crate::task::service_policy::Handle::from_raw(0xC001_0301);
const CLOCK: crate::task::service_policy::Handle = crate::task::service_policy::Handle::from_raw(0xC001_0702);
const UNKNOWN: u32 = u32::MAX;
fn phase_index(ordinal:usize)->usize {
    #[cfg(feature="uart-pressure")]
    return crate::uart_pressure_case::phase(ordinal).expect("pressure phase out of range");
    #[cfg(not(feature="uart-pressure"))]
    ordinal
}
static RELEASE: AtomicU32 = AtomicU32::new(0);
static BLOCKER_STACK:crate::trusted_stack::OnceStack<512>=crate::trusted_stack::OnceStack::new();
#[derive(Clone,Copy)]
struct Plan {
    case: Case, frame: usize, registered: u32, deadline: u32,
    event: u32, delivered: u32, selected: u32, status: u32, value: u32,
    pending_before: usize, io_after: usize, event_done: bool, unblocks:usize,
}
struct State {
    plan: Option<Plan>, completed: usize, duplicates: usize, drain: bool,wrap:Option<WrapCase>,wire:usize,
    #[cfg(cortexos_case="uart-wrap")]
    clock:crate::rpc_deadline_case::TickAudit,
    #[cfg(cortexos_case="uart-wrap")]
    first:Option<(u32,u32)>,
}
static STATE: Mutex<RefCell<State>> = Mutex::new(RefCell::new(State {
    plan: None,completed:0,duplicates:0,drain:false,wrap:None,wire:0,
    #[cfg(cortexos_case="uart-wrap")]
    clock:crate::rpc_deadline_case::TickAudit::from_seed(crate::uart_deadline_case::WRAP_SEED),
    #[cfg(cortexos_case="uart-wrap")]
    first:None,
}));
#[cfg(cortexos_case="uart-wrap")]
pub fn select_wrap(){
    let mut buffer=[0xA5u8;128];let mut block=[buffer.as_mut_ptr() as usize,buffer.len()];
    let result=unsafe{cortex_m_semihosting::syscall1(cortex_m_semihosting::nr::GET_CMDLINE,block.as_mut_ptr() as usize)};
    assert_eq!(result,0);assert_eq!(block[0],buffer.as_mut_ptr() as usize);assert!(block[1]<buffer.len()&&buffer[block[1]]==0);
    let case=WrapCase::parse(&buffer[..block[1]]).expect("invalid UART wrap selector");
    free(|cs|STATE.borrow(cs).borrow_mut().wrap=Some(case));
    #[cfg(not(feature="uart-pressure"))]
    hprintln!("UART_WRAP_START selector={} seed={} kind={}",case.0,crate::uart_deadline_case::WRAP_SEED,Case(case.0).name());
    #[cfg(feature="uart-pressure")]
    hprintln!("UART_PRESSURE_START selector={} repeats={} phases={} seed={} cycles={} kind={}",case.0,
        crate::uart_pressure_case::REPEATS,crate::uart_pressure_case::PHASES,crate::uart_deadline_case::WRAP_SEED,
        crate::uart_pressure_case::CYCLES,Case(case.0).name());
}
#[cfg(cortexos_case="uart-wrap")]
pub fn selected()->usize{free(|cs|STATE.borrow(cs).borrow().wrap.unwrap().0)}
#[cfg(cortexos_case="uart-wrap")]
pub fn observe_tick(tick:u32){free(|cs|STATE.borrow(cs).borrow_mut().clock.observe(tick));}
#[cfg(cortexos_case="uart-wrap")]
pub fn transmitted(byte:u8){free(|cs|{
    let mut state=STATE.borrow(cs).borrow_mut();let case=state.wrap.unwrap();
    let offset=if cfg!(feature="uart-pressure"){state.wire%case.wire_bytes()}else{state.wire};
    assert_eq!(byte,case.wire_byte(offset));state.wire+=1;
});}
pub fn register() {
    assert_eq!(scheduler::create_task_spec(TaskSpec::trusted(blocker,0,BLOCKER_STACK.claim().unwrap(),0)).unwrap(),2);
    scheduler::set_trace_hook(Some(trace));
}
fn blocker(_:usize) -> ! {
    loop {
        scheduler::block_current(None);
        while !reached(crate::timer::systick::now(),RELEASE.load(Ordering::Relaxed)) {
            // Keep the highest-priority thread until D+5 without busy-spinning.
            #[cfg(feature="uart-pressure")]
            cortex_m::asm::wfi();
            #[cfg(not(feature="uart-pressure"))]
            core::hint::spin_loop();
        }
    }
}
fn word(frame:usize,index:usize) -> u32 { unsafe { ((frame as *const u32).add(index)).read_volatile() } }
fn trace(event:TraceEvent) {
    #[cfg(cortexos_case="uart")]
    crate::uart_rewait_fixture::trace(event);
    if event.pid != 1 {return;}
    free(|cs| {
        let mut state=STATE.borrow(cs).borrow_mut();
        let Some(p)=state.plan.as_mut() else {return;};
        if event.kind == TraceEventKind::TaskBlock && p.frame == 0 {
            let Some(TaskPrivilege::Protected(domain))=scheduler::task_privilege(1) else {panic!("UART caller is not protected");};
            let frame=cortex_m::register::psp::read() as usize;
            assert!(!domain.allows_fpu() && frame & 7 == 0 && domain.stack_contains(frame,32));
            let operation=match p.case.kind() {Kind::Read=>Operation::UartRead,Kind::Write=>Operation::UartWrite,
                Kind::RxReady=>Operation::UartWaitRx,Kind::TxReady=>Operation::UartWaitTx};
            assert_eq!(word(frame,0),operation.selector()); assert_eq!(word(frame,1),APP.raw());
            p.frame=frame; p.registered=event.tick; p.deadline=event.tick.wrapping_add(WAIT_TICKS);
            p.event=p.case.event(p.deadline); RELEASE.store(p.deadline.wrapping_add(5),Ordering::Relaxed);
        }
        if event.kind == TraceEventKind::TaskUnblock && p.frame != 0 {
            p.unblocks+=1;assert_eq!(p.unblocks,1);assert_eq!(p.delivered,UNKNOWN);
            // The immutable domain/range was checked at registration; delivery
            // occurs before this trace and the blocked task cannot delete itself.
            p.delivered=event.tick; p.status=word(p.frame,0); p.value=word(p.frame,1);
        }
        if event.kind == TraceEventKind::ContextSwitch && p.delivered != UNKNOWN && p.selected == UNKNOWN {
            p.selected=event.tick;
        }
    });
}
pub fn control(value:u8) {
    if (0x80..0x80+COUNT as u8).contains(&value) {
        free(|cs| {
            let mut state=STATE.borrow(cs).borrow_mut(); let index=(value-0x80) as usize;
            let phase=phase_index(state.completed);
            let expected=state.wrap.map_or(state.completed,|case|case.phase(phase).unwrap().0);
            assert!(state.plan.is_none() && !state.drain && index == expected);
            state.plan=Some(Plan {case:Case::new(index).unwrap(),frame:0,registered:UNKNOWN,deadline:UNKNOWN,
                event:UNKNOWN,delivered:UNKNOWN,selected:UNKNOWN,status:UNKNOWN,value:UNKNOWN,
                pending_before:usize::MAX,io_after:usize::MAX,event_done:false,unblocks:0});
        });
    } else {
        let index=(value-0x40) as usize;
        free(|cs| {
            let mut state=STATE.borrow(cs).borrow_mut(); let p=state.plan.take().unwrap();
            #[cfg(cortexos_case="uart-wrap")]
            if state.first.is_none(){state.first=Some((p.registered,p.deadline));}
            assert_eq!(index,p.case.0);
            let valid=p.frame != 0 && p.event_done && p.unblocks==1 && p.status == p.case.status() && p.value == p.case.value()
                && p.delivered == if p.case.success() {p.deadline.wrapping_sub(1)} else {p.deadline}
                && p.selected != UNKNOWN && reached(p.selected,p.deadline.wrapping_add(5))
                && p.pending_before == if p.case.edge() == 1 {0} else {1}
                && p.io_after == p.case.io_after();
            if state.wrap.is_some(){
                let marker=if cfg!(feature="uart-pressure"){"UART_PRESSURE_RESULT"}else{"UART_WRAP_RESULT"};
                hprintln!("{} phase={} index={} kind={} edge={} registered={} deadline={} event={} delivered={} selected={} status={} value={} pending_before={} io_after={} completions={} valid={}",marker,
                    state.completed,index,p.case.name(),p.case.edge(),p.registered,p.deadline,p.event,p.delivered,p.selected,p.status,p.value,p.pending_before,p.io_after,p.unblocks,valid);
            }else{
                hprintln!("UART_DEADLINE_RESULT index={} kind={} edge={} registered={} deadline={} event={} delivered={} selected={} status={} value={} pending_before={} io_after={} valid={}",
                    index,p.case.name(),p.case.edge(),p.registered,p.deadline,p.event,p.delivered,p.selected,p.status,p.value,p.pending_before,p.io_after,valid);
            }
            assert!(valid,"UART deadline contract failed");
            state.completed+=1; state.drain=true;
        });
    }
}
pub fn before_irq(now:u32) {
    let (wake,edge,drain)=free(|cs| {
        let mut state=STATE.borrow(cs).borrow_mut(); let drain=state.drain;
        let Some(p)=state.plan.as_mut() else {return (false,None,drain);};
        if p.frame == 0 {return (false,None,drain);}
        let wake=now == p.deadline.wrapping_sub(1);
        let edge=if now == p.event && !p.event_done {p.event_done=true;Some(p.case)} else {None};
        (wake,edge,drain)
    });
    if wake { assert!(scheduler::unblock_deferred(2)); scheduler::request_preemption_if_needed(); }
    if let Some(case)=edge {
        let pending=gate::probe_wait_snapshot().1;
        free(|cs| STATE.borrow(cs).borrow_mut().plan.as_mut().unwrap().pending_before=pending);
        if case.tx() {uart_io::transmit();} else {uart_io::receive(&[0xA0+case.0 as u8]);}
    }
    if drain {
        uart_io::transmit();
        if uart_io::app_stats().tx_pending == 0 {free(|cs|STATE.borrow(cs).borrow_mut().drain=false);}
    }
}
pub fn after_irq(now:u32) {
    let case=free(|cs| STATE.borrow(cs).borrow().plan.filter(|p|p.event_done && p.event == now).map(|p|p.case));
    if let Some(case)=case {
        let before=uart_io::app_stats();
        gate::uart_irq(UartRole::AppUart);
        let after=uart_io::app_stats();
        assert_eq!((before.rx_pending,before.tx_pending),(after.rx_pending,after.tx_pending));
        assert_eq!(gate::probe_wait_snapshot().1,0);
        free(|cs| {
            let mut state=STATE.borrow(cs).borrow_mut(); state.duplicates+=1;
            state.plan.as_mut().unwrap().io_after=if case.tx() {after.tx_pending} else {after.rx_pending};
        });
    }
}
fn command(byte:u8) {gate::uart_write(CNC,&[byte],Wait::Poll).unwrap();}
pub fn run(state:&mut CommandPrivate) {
    command(0x70); gate::clock_sleep(CLOCK,2).unwrap();
    #[cfg(cortexos_case="uart-wrap")]
    let program=WrapCase::new(state.request_sequence as usize).unwrap();
    #[cfg(feature="uart-pressure")]
    let phases=crate::uart_pressure_case::PHASES;
    #[cfg(not(feature="uart-pressure"))]
    let phases=if cfg!(cortexos_case="uart-wrap"){2}else{COUNT};
    for phase in 0..phases {
        #[cfg(cortexos_case="uart-wrap")]
        let index=program.phase(phase_index(phase)).unwrap().0;
        #[cfg(not(cortexos_case="uart-wrap"))]
        let index=phase;
        let case=Case::new(index).unwrap();
        if case.tx() {
            state.output.fill(0x5A);
            gate::uart_write(APP,&state.output,Wait::Poll).unwrap();
            gate::uart_write(APP,&state.output,Wait::Poll).unwrap();
        }
        state.incoming.fill(0xCC);
        command(0x80+index as u8); gate::clock_sleep(CLOCK,2).unwrap();
        let result=match case.kind() {
            Kind::Read=>gate::uart_read(APP,&mut state.incoming[..64],Wait::For(WAIT_TICKS)).map(|n|n as u32),
            Kind::Write=>gate::uart_write(APP,b"EDGE",Wait::For(WAIT_TICKS)).map(|n|n as u32),
            Kind::RxReady=>gate::uart_wait_rx(APP,Wait::For(WAIT_TICKS)).map(|_|0),
            Kind::TxReady=>gate::uart_wait_tx(APP,64,Wait::For(WAIT_TICKS)).map(|_|0),
        };
        if case.success() {assert_eq!(result.unwrap(),case.value());}
        else {assert_eq!(result.unwrap_err().code as u32,case.status());}
        if case.tx() {
            assert_eq!(gate::uart_stats(APP).unwrap().tx_pending as usize,case.io_after());
            gate::uart_wait_tx(APP,4,Wait::Poll).unwrap();
            if case.kind() == Kind::Write && !case.success() {gate::uart_write(APP,b"NEXT",Wait::Poll).unwrap();}
        } else {
            if case.kind() == Kind::Read && case.success() {
                assert_eq!(state.incoming[0],0xA0+index as u8);
                assert!(state.incoming[1..].iter().all(|b|*b==0xCC));
            } else {
                assert!(state.incoming.iter().all(|b|*b==0xCC));
                assert_eq!(gate::uart_read(APP,&mut state.incoming[..64],Wait::Poll).unwrap(),1);
                assert_eq!(state.incoming[0],0xA0+index as u8);
                assert!(state.incoming[1..].iter().all(|b|*b==0xCC));
            }
            assert_eq!(gate::uart_stats(APP).unwrap().rx_pending,0);
        }
        command(0x40+index as u8); gate::clock_sleep(CLOCK,24).unwrap();
        assert_eq!(gate::uart_stats(APP).unwrap().tx_pending,0);
    }
}
pub fn verified() -> bool {
    #[cfg(cortexos_case="uart-wrap")]
    return verified_wrap();
    #[cfg(not(cortexos_case="uart-wrap"))]
    {
    let (stats,pending)=gate::probe_wait_snapshot();
    let valid=free(|cs| {
        let state=STATE.borrow(cs).borrow();
        state.plan.is_none() && !state.drain && state.completed == COUNT && state.duplicates == COUNT
    }) && stats.started == 16 && stats.granted == 6 && stats.timed_out == 10
        && stats.cancelled == 0 && stats.failed == 0 && pending == 0;
    hprintln!("UART_DEADLINE_SUMMARY cases=12 duplicates=12 started={} granted={} timed_out={} pending={} valid={}",
        stats.started,stats.granted,stats.timed_out,pending,valid);
    valid
    }
}
#[cfg(cortexos_case="uart-wrap")]
fn verified_wrap()->bool{
    let(stats,pending)=gate::probe_wait_snapshot();let io=uart_io::app_stats();let copies=gate::uart_wrap_copies_zero();
    #[cfg(feature="uart-pressure")]
    let repeats=crate::uart_pressure_case::REPEATS;
    #[cfg(not(feature="uart-pressure"))]
    let repeats=1usize;
    let valid=free(|cs|{
        let state=STATE.borrow(cs).borrow();let case=state.wrap.unwrap();let clock=state.clock;let first=state.first.unwrap();
        let valid=state.plan.is_none()&&!state.drain&&state.completed==2*repeats&&state.duplicates==2*repeats&&clock.valid&&clock.wraps==1
            &&clock.last==crate::timer::systick::now()&&clock.ticks>15&&crate::timer::systick::seed_count()==1
            &&first.0>=crate::uart_deadline_case::WRAP_SEED&&first.1<WAIT_TICKS&&state.wire==case.wire_bytes()*repeats
            &&io.tx_bytes as usize==case.wire_bytes()*repeats&&uart_io::checksum()==case.checksum()*repeats as u32&&io.rx_bytes==if Case(case.0).tx(){0}else{2*repeats as u32}
            &&io.tx_pending==0&&io.rx_pending==0&&stats.started==2*repeats as u32&&stats.granted==(2-case.timed_out())*repeats as u32&&stats.timed_out==case.timed_out()*repeats as u32
            &&stats.cancelled==0&&stats.failed==0&&pending==0&&copies;
        hprintln!("UART_WRAP_CLOCK seed={} ticks={} wraps={} last={} seeds={}",crate::uart_deadline_case::WRAP_SEED,clock.ticks,clock.wraps,clock.last,crate::timer::systick::seed_count());
        let marker=if cfg!(feature="uart-pressure"){"UART_PRESSURE_SUMMARY"}else{"UART_WRAP_SUMMARY"};
        hprintln!("{} selector={} phases={} duplicates={} started={} granted={} timed_out={} failed={} cancelled={} pending={} rx_bytes={} tx_bytes={} checksum={} wire={} rx_pending={} tx_pending={} copies_zero={} valid={}",marker,
            case.0,state.completed,state.duplicates,stats.started,stats.granted,stats.timed_out,stats.failed,stats.cancelled,pending,io.rx_bytes,io.tx_bytes,uart_io::checksum(),state.wire,io.rx_pending,io.tx_pending,copies,valid);valid
    });valid
}
