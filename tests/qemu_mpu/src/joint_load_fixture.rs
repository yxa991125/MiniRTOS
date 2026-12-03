//! Serial stimulus and read-only observations around the five production workers.
use crate::{command_worker_fixture::task_ids, joint_load_program as plan,
    task::{diagnostics::{TraceEvent, TraceEventKind}, domain::TaskPrivilege,
        protection as gate, scheduler, syscall_abi::Operation}, uart_io::{self, UartRole}};
use core::{cell::RefCell, sync::atomic::{AtomicBool, AtomicU32, Ordering}};
use cortex_m::interrupt::{Mutex, free};
use cortex_m_semihosting::hprintln;

static TX_BLOCKS: AtomicU32 = AtomicU32::new(0);
static ACTIVE: AtomicBool = AtomicBool::new(false);
const UNKNOWN:u32=u32::MAX;
#[derive(Clone,Copy)]
struct RpcTime {
    id:u32, begin:u32, submitted:u32, registered:u32, accepted:u32,
    delivered:u32, selected:u32, replied:u32, status:u32, reply_status:u32, frame:usize,
}
impl RpcTime {
    const fn new()->Self {Self{id:0,begin:UNKNOWN,submitted:UNKNOWN,registered:UNKNOWN,accepted:UNKNOWN,
        delivered:UNKNOWN,selected:UNKNOWN,replied:UNKNOWN,status:UNKNOWN,reply_status:UNKNOWN,frame:0}}
}
#[derive(Clone,Copy)]
struct WindowTime {
    svc:[u32;5], selected:[u32;5], phase_ticks:u64, samples:u32, wraps:u32,
    health_op:u32, health_tick:u32,
}
impl WindowTime {
    const fn new()->Self {Self{svc:[0;5],selected:[0;5],phase_ticks:0,samples:0,wraps:0,
        health_op:UNKNOWN,health_tick:UNKNOWN}}
}
struct Timeline {
    rows:[RpcTime;16], waiting:u32, replaced:u32, untracked:u32, non_immediate_submits:u32,
    start:u32, tick:u32, before:u32, after:u32, in_tick:bool, samples:u32, wraps:u32, ordinary_wraps:u32,
    activity:WindowTime, windows:[WindowTime;plan::WINDOWS as usize], window_count:usize,
}
static TIMELINE:Mutex<RefCell<Timeline>>=Mutex::new(RefCell::new(Timeline {
    rows:[RpcTime::new();16],waiting:0,replaced:0,untracked:0,non_immediate_submits:0,
    start:0,tick:0,before:0,after:0,in_tick:false,samples:0,wraps:0,ordinary_wraps:0,
    activity:WindowTime::new(),windows:[WindowTime::new();plan::WINDOWS as usize],window_count:0,
}));
pub struct RpcObservation {rpc:crate::rpc_timing::Observed,begin:u32}
pub fn rpc_before(sp:*mut u32,exc:u32)->Option<RpcObservation> {
    if !active() {return None;}
    let pid=scheduler::current_pid()?;let ids=task_ids();
    if let Some(i)=ids.as_array().iter().position(|&id|id==pid) {
        free(|cs|TIMELINE.borrow(cs).borrow_mut().activity.svc[i]+=1);
    }
    if pid!=ids.command() && pid!=ids.sender() {return None;}
    let rpc=crate::rpc_timing::read_request(sp,exc)?;
    if let crate::task::syscall_abi::Request::RpcWait{id,..}=rpc.request {
        free(|cs|{
            let mut t=TIMELINE.borrow(cs).borrow_mut();
            let r=&mut t.rows[id as usize%16];
            if r.id==id && id!=0 {r.frame=rpc.frame;t.waiting=id;}else{t.untracked+=1;}
        });
    }
    Some(RpcObservation{rpc,begin:crate::timer::systick::now()})
}
pub fn rpc_after(observed:Option<RpcObservation>) {
    use crate::task::syscall_abi::Request;
    let Some(o)=observed else{return;};
    let status=crate::rpc_timing::word(o.rpc.frame);let value=crate::rpc_timing::word(o.rpc.frame+4);
    let now=crate::timer::systick::now();
    free(|cs|{
        let mut t=TIMELINE.borrow(cs).borrow_mut();
        match o.rpc.request {
            Request::RpcSubmit{..} if status==0 && value!=0=>{
                let index=value as usize%16;
                if t.rows[index].id!=0 {t.replaced+=1;}
                let r=&mut t.rows[index];*r=RpcTime::new();r.id=value;r.begin=o.begin;r.submitted=now;
            }
            Request::RpcSubmit{..}=>t.non_immediate_submits+=1,
            Request::RpcAccept{address,capacity,..} if status==0 && capacity>=12 && o.rpc.domain.writable(address,12)=>{
                let id=crate::rpc_timing::word(address);let r=&mut t.rows[id as usize%16];
                if r.id==id && id!=0 {r.accepted=now;}else{t.untracked+=1;}
            }
            Request::RpcReply{id,..}=>{
                let r=&mut t.rows[id as usize%16];
                if r.id==id && id!=0 {r.replied=now;r.reply_status=status;}else{t.untracked+=1;}
            }
            Request::RpcWait{id,..}=>{
                let r=&mut t.rows[id as usize%16];
                if r.id==id && id!=0 && r.registered==UNKNOWN {
                    r.delivered=now;r.status=status;t.waiting=0;
                }
            }
            _=>(),
        }
    });
}
fn rpc_trace(event:TraceEvent) {
    if !active() {return;}
    if event.kind==TraceEventKind::ContextSwitch {
        if let Some(i)=task_ids().as_array().iter().position(|&id|id==event.pid) {
            free(|cs|TIMELINE.borrow(cs).borrow_mut().activity.selected[i]+=1);
        }
    }
    if event.pid!=task_ids().command() {return;}
    free(|cs|{
        let mut t=TIMELINE.borrow(cs).borrow_mut();let id=t.waiting;
        if id==0 {return;}
        let r=&mut t.rows[id as usize%16];
        if r.id!=id || r.frame==0 {return;}
        match event.kind {
            TraceEventKind::TaskBlock=>r.registered=event.tick,
            TraceEventKind::TaskUnblock=>{r.delivered=event.tick;r.status=crate::rpc_timing::word(r.frame);},
            TraceEventKind::ContextSwitch if r.delivered!=UNKNOWN=>{r.selected=event.tick;t.waiting=0;},
            _=>(),
        }
    });
}
pub fn tick_begin(now:u32) {
    let phase=cortex_m::peripheral::SYST::get_current();
    free(|cs|{let mut t=TIMELINE.borrow(cs).borrow_mut();t.tick=now;t.before=phase;t.in_tick=true;});
}
pub fn tick_end() {
    let phase=cortex_m::peripheral::SYST::get_current();
    free(|cs|{
        let mut t=TIMELINE.borrow(cs).borrow_mut();if !t.in_tick{return;}
        t.in_tick=false;t.after=phase;t.samples+=1;
        let period=cortex_m::peripheral::SYST::get_reload()+1;
        t.activity.phase_ticks+=((t.before+period-phase)%period) as u64;
        t.activity.samples+=1;
        if phase>t.before {
            t.wraps+=1;
            t.activity.wraps+=1;
            if t.tick.wrapping_sub(t.start)%plan::WINDOW_TICKS!=0 {t.ordinary_wraps+=1;}
        }
    });
}
fn timing_window() {
    free(|cs|{
        let mut t=TIMELINE.borrow(cs).borrow_mut();let i=t.window_count;
        assert!(i<t.windows.len());t.windows[i]=t.activity;t.window_count+=1;
        t.activity=WindowTime{health_op:t.activity.health_op,health_tick:t.activity.health_tick,
            ..WindowTime::new()};
    });
}
#[inline(never)]
pub fn timing_receipt() {
    free(|cs|{
        let t=TIMELINE.borrow(cs).borrow();
        hprintln!("JOINT_TIMING samples={} phase_wraps={} ordinary_wraps={} before={} after={} reload={}",
            t.samples,t.wraps,t.ordinary_wraps,t.before,t.after,cortex_m::peripheral::SYST::get_reload());
        hprintln!("JOINT_TIMING_SCOPE rows=16 replaced={} untracked={} non_immediate_submits={} phase_wraps_lower_bound=true",t.replaced,t.untracked,t.non_immediate_submits);
        for (i,w) in t.windows[..t.window_count].iter().enumerate() {
            hprintln!("JOINT_ACTIVITY index={} svc={},{},{},{},{} selected={},{},{},{},{}",
                i,w.svc[0],w.svc[1],w.svc[2],w.svc[3],w.svc[4],
                w.selected[0],w.selected[1],w.selected[2],w.selected[3],w.selected[4]);
            hprintln!("JOINT_PHASE index={} samples={} modulo_ticks={} phase_wraps={} health_op={} health_tick={} lower_bound=true",
                i,w.samples,w.phase_ticks,w.wraps,w.health_op,w.health_tick);
        }
        for r in &t.rows {
            if r.id==0 {continue;}
            hprintln!("JOINT_RPC id={} begin={} submitted={} registered={} accepted={}",r.id,r.begin,r.submitted,r.registered,r.accepted);
            hprintln!("JOINT_RPC_DONE id={} delivered={} selected={} replied={} status={} reply_status={}",r.id,r.delivered,r.selected,r.replied,r.status,r.reply_status);
        }
    });
}
struct Capture {
    start: Option<u32>, done: bool, line: [u8; 512], len: usize, cr: bool,
    sent: usize, received: usize, part: usize, echoes: usize, snapshots: usize, unknown: usize,
    bad_lines: usize, accepted: usize, dropped: usize, diagnostics: usize, health_lines: usize,
    server_replies: usize, server_success: usize, server_stale: usize,
    feed_attempts: usize, feed_success: usize, feed_refused: usize, last_feed_attempts: usize,
    rx_events: usize, tx_events: usize,
    injected: u32, wire: u32, rx_start: u32, tx_start: u32, feeds_start: u32,
    seen: [u32; 5], windows: u32, last: [u32; 6],
}
static STATE: Mutex<RefCell<Capture>> = Mutex::new(RefCell::new(Capture {
    start: None, done: false, line: [0; 512], len: 0, cr: false,
    sent: 0, received: 0, part: 0, echoes: 0, snapshots: 0, unknown: 0,
    bad_lines: 0, accepted: 0, dropped: 0, diagnostics: 0, health_lines: 0,
    server_replies: 0, server_success: 0, server_stale: 0,
    feed_attempts: 0, feed_success: 0, feed_refused: 0, last_feed_attempts: 0,
    rx_events: 0, tx_events: 0,
    injected: 0, wire: 0, rx_start: 0, tx_start: 0, feeds_start: 0,
    seen: [0; 5], windows: 0, last: [0; 6],
}));
pub fn active() -> bool { ACTIVE.load(Ordering::Acquire) }
pub fn start(tick: u32) {
    assert!(crate::protected_startup_fixture::joint_load());
    let stats = uart_io::app_stats();
    assert_eq!((stats.rx_pending, stats.tx_pending), (0, 0));
    let feeds = crate::health_io::app_stats().4;
    let mut seen = [0; 5];
    for (i, pid) in task_ids().as_array().into_iter().enumerate() {
        let task = scheduler::task_diagnostics_cached(pid).unwrap();
        seen[i] = tick.wrapping_sub(task.heartbeat_age_ticks);
    }
    free(|cs| {
        let mut s = STATE.borrow(cs).borrow_mut();
        assert!(s.start.is_none());
        s.start = Some(tick); s.rx_start = stats.rx_bytes; s.tx_start = stats.tx_bytes;
        s.feeds_start = feeds; s.seen = seen; s.last=[0,0,0,stats.rx_bytes,stats.tx_bytes,feeds];
    });
    free(|cs|TIMELINE.borrow(cs).borrow_mut().start=tick);
    ACTIVE.store(true,Ordering::Release);
    hprintln!("JOINT_LOAD_START duration=10000 windows=10 window_ticks=1000 hold_ticks=400 period=40 outstanding=8 priorities=1,2,3,4,5");
}
pub fn trace(event: TraceEvent) {
    rpc_trace(event);
    if event.kind != TraceEventKind::TaskBlock || !active() || event.pid != task_ids().tx() { return; }
    let Some(TaskPrivilege::Protected(domain)) = scheduler::task_privilege(event.pid) else { panic!("TX privilege"); };
    let frame = cortex_m::register::psp::read() as usize;
    let ipsr: u32;
    unsafe { core::arch::asm!("mrs {0}, ipsr",out(reg) ipsr,options(nostack)); }
    if ipsr != 11 || frame & 7 != 0 || !domain.stack_contains(frame,32) { return; }
    let (op, handle) = unsafe { ((frame as *const u32).read_volatile(), ((frame+4) as *const u32).read_volatile()) };
    if op == Operation::UartWaitTx.selector() && handle == crate::protected_app_config::APP.raw() {
        TX_BLOCKS.fetch_add(1,Ordering::Relaxed);
    }
}
pub fn before_log(sp: *mut u32, exc: u32) -> Option<(usize,u8)> {
    if !active() {return None;}
    let pid=scheduler::current_pid()?;let ids=task_ids();
    if pid!=ids.rx() && pid!=ids.sender() && pid!=ids.health() {return None;}
    let Some(TaskPrivilege::Protected(domain)) = scheduler::task_privilege(pid) else { return None; };
    let frame = sp as usize;
    if exc != 0xFFFF_FFFD || frame & 7 != 0 || !domain.stack_contains(frame,32) { return None; }
    let (op, handle) = unsafe { ((frame as *const u32).read_volatile(), ((frame+4) as *const u32).read_volatile()) };
    if pid==ids.health() {
        free(|cs|{
            let mut t=TIMELINE.borrow(cs).borrow_mut();t.activity.health_op=op;
            t.activity.health_tick=crate::timer::systick::now();
        });
    }
    if pid==ids.rx() && op==Operation::LogSubmit.selector() && handle==crate::protected_app_config::LOG.raw() {Some((frame,0))}
    else if pid==ids.sender() && op==Operation::RpcReply.selector() && handle==crate::protected_app_config::SREP.raw() {Some((frame,1))}
    else if pid==ids.health() && op==Operation::WatchdogFeed.selector() && handle==crate::protected_app_config::HEALTH.raw() {Some((frame,2))}
    else {None}
}
pub fn after_log(observed: Option<(usize,u8)>) {
    let Some((frame,kind)) = observed else { return; };
    let (status, accepted) = unsafe { ((frame as *const u32).read_volatile(), ((frame+4) as *const u32).read_volatile()) };
    free(|cs| {
        let mut s=STATE.borrow(cs).borrow_mut();
        if kind==1 {
            assert!(status==0 || status==18,"unexpected Sender reply status");
            s.server_replies+=1;if status==0 {s.server_success+=1;}else{s.server_stale+=1;}
        } else if kind==2 {
            assert_eq!(status,0);assert!(accepted<=1);s.feed_attempts+=1;
            if accepted==1 {s.feed_success+=1;}
            else {
                s.feed_refused+=1;
                if s.feed_refused==1 {
                    let ids=task_ids();let mut ages=[0;5];let mut fresh=0;
                    for (i,pid) in ids.as_array().into_iter().enumerate() {
                        ages[i]=scheduler::task_diagnostics_cached(pid).unwrap().heartbeat_age_ticks;
                        if scheduler::heartbeat_fresh(pid) {fresh|=1<<pid;}
                    }
                    hprintln!("JOINT_LOAD_FEED_REFUSED tick={} fresh_mask={} required={} ages={},{},{},{},{} watchdog_enabled={}",
                        crate::timer::systick::now(),fresh,ids.members(),ages[0],ages[1],ages[2],ages[3],ages[4],crate::monitor::watchdog_enabled());
                }
            }
        } else {
            assert_eq!(status,0); assert!(accepted<=1);
            if accepted==1 {s.accepted+=1;}else{s.dropped+=1;}
        }
    });
}
pub fn observe(byte: u8) {
    free(|cs| {
        let mut s=STATE.borrow(cs).borrow_mut(); s.wire+=1;
        if byte==b'\r' {assert!(!s.cr);s.cr=true;return;}
        if byte!=b'\n' {assert!(!s.cr);let n=s.len;assert!(n<s.line.len());s.line[n]=byte;s.len+=1;return;}
        assert!(s.cr);s.cr=false;
        let mut line=[0;512];let n=s.len;line[..n].copy_from_slice(&s.line[..n]);s.len=0;
        let text=core::str::from_utf8(&line[..n]).unwrap();
        if plan::background_health_line(text) {s.health_lines+=1;return;}
        if text=="ERR line_drop" {s.diagnostics+=1;assert!(s.diagnostics<=s.accepted);return;}
        assert!(s.received<s.sent,"unsolicited or duplicated joint reply");
        if plan::snapshot(s.received) {
            if text=="ERR outcome_unknown" && s.part==0 {
                // A reply deadline is not cancellation. Account for it once;
                // the next scheduled command is not a replay of this request.
                s.unknown+=1;s.received+=1;return;
            }
            let expected=["CNC state=completed machine=idle loading=0 runtime=online link=bridge",
                "CNC lines=2 sent=2 acked=2 inflight=0 inflight_lines=0",
                "CNC errors=0 last_error=0 last_resp_len=17"];
            assert_eq!(text,expected[s.part]);s.part+=1;
            if s.part!=3 {return;}
            s.part=0;s.snapshots+=1;
        } else {
            let mut body=[0;plan::PAYLOAD_BYTES];plan::payload(s.received,&mut body);
            assert_eq!(text.as_bytes(),&body);s.echoes+=1;
        }
        s.received+=1;
    });
}
#[inline(never)]
fn failure(draining:bool, elapsed:u32, s:&Capture)->! {
    tick_end();
    timing_receipt();
    let (wait,pending)=gate::probe_wait_snapshot();
    let (queues,copies_zero)=gate::joint_storage();
    let stats=uart_io::app_stats();
    let ids=task_ids();
    let command_wait=gate::queue_probe_waiting(ids.command(),5);
    let tx_wait=gate::queue_probe_waiting(ids.tx(),8)||gate::queue_probe_waiting(ids.tx(),9);
    hprintln!("JOINT_FAIL_STATE drain={} elapsed={} pending={} command_wait={} tx_wait={}",
        draining,elapsed,pending,command_wait,tx_wait);
    hprintln!("JOINT_FAIL_QUEUES q0={} q1={} q2={} q3={} q4={} q5={} q6={} copies_zero={}",
        queues[0],queues[1],queues[2],queues[3],queues[4],queues[5],queues[6],copies_zero);
    hprintln!("JOINT_FAIL_IO rx_pending={} tx_pending={} rx_bytes={} tx_bytes={}",
        stats.rx_pending,stats.tx_pending,stats.rx_bytes,stats.tx_bytes);
    hprintln!("JOINT_FAIL_REQUESTS sent={} received={} snapshots={} unknown={}",
        s.sent,s.received,s.snapshots,s.unknown);
    hprintln!("JOINT_FAIL_SERVER replies={} success={} stale={}",s.server_replies,s.server_success,s.server_stale);
    hprintln!("JOINT_FAIL_LOG bad={} accepted={} dropped={} diagnostic={}",
        s.bad_lines,s.accepted,s.dropped,s.diagnostics);
    hprintln!("JOINT_FAIL_PARSE part={} len={} cr={} wire={} injected={}",s.part,s.len,s.cr,s.wire,s.injected);
    hprintln!("JOINT_FAIL_WAIT started={} granted={} timed_out={} failed={} cancelled={}",
        wait.started,wait.granted,wait.timed_out,wait.failed,wait.cancelled);
    if draining {panic!("joint load did not drain");}
    panic!("joint window lost progress");
}
fn window(tick:u32) {
    timing_window();
    let mut seen=[0;5];
    for (i,pid) in task_ids().as_array().into_iter().enumerate() {
        let task=scheduler::task_diagnostics_cached(pid).unwrap();
        assert_eq!((task.base_priority,task.priority),((i+1) as u8,(i+1) as u8));
        assert!(matches!(task.privilege,TaskPrivilege::Protected(_)));
        if !(task.heartbeat_registered && !task.heartbeat_stale && task.heartbeat_age_ticks<1000) {
            tick_end();timing_receipt();
            hprintln!("JOINT_HEARTBEAT_FAILURE pid={} runtime={} age={} state={:?} registered={} stale={}",
                pid,task.runtime_ticks,task.heartbeat_age_ticks,task.state,task.heartbeat_registered,task.heartbeat_stale);
        }
        assert!(task.heartbeat_registered && !task.heartbeat_stale && task.heartbeat_age_ticks<1000);
        assert!(task.stack_free_low_water_words>64,"joint load stack warning");
        seen[i]=tick.wrapping_sub(task.heartbeat_age_ticks);
    }
    let stats=uart_io::app_stats();let feeds=crate::health_io::app_stats().4;
    let sender=scheduler::task_diagnostics_cached(task_ids().sender()).unwrap();
    let queues=gate::joint_queues();
    free(|cs| {
        let mut s=STATE.borrow(cs).borrow_mut();
        for (old,new) in s.seen.iter().zip(seen) {assert_ne!(*old,new,"joint worker heartbeat stopped");}
        let now=[s.received as u32,s.snapshots as u32,s.server_replies as u32,stats.rx_bytes,stats.tx_bytes,feeds];
        let delta=core::array::from_fn::<_,6,_>(|i|now[i].wrapping_sub(s.last[i]));
        if [0,2,3,4,5].iter().any(|i|delta[*i]==0) {
            hprintln!("JOINT_LOAD_STALL window={} replies={} snapshots={} server_replies={} rx_bytes={} tx_bytes={} feeds={} unknown={}",
                s.windows,delta[0],delta[1],delta[2],delta[3],delta[4],delta[5],s.unknown);
            hprintln!("JOINT_LOAD_STALL_SENDER runtime={} heartbeat_age={} state={:?} queued_requests={}",
                sender.runtime_ticks,sender.heartbeat_age_ticks,sender.state,queues[1]);
            hprintln!("JOINT_LOAD_STALL_FEED attempts={} succeeded={} refused={} window_attempts={}",
                s.feed_attempts,s.feed_success,s.feed_refused,s.feed_attempts-s.last_feed_attempts);
            failure(false,tick.wrapping_sub(s.start.unwrap()),&s);
        }
        hprintln!("JOINT_LOAD_WINDOW index={} ticks=1000 replies={} snapshots={} server_replies={} rx_bytes={} tx_bytes={} feeds={} progress=62 valid=true",
            s.windows,delta[0],delta[1],delta[2],delta[3],delta[4],delta[5]);
        s.seen=seen;s.last=now;s.windows+=1;s.last_feed_attempts=s.feed_attempts;
    });
}
pub fn on_tick(tick:u32)->bool {
    let start=free(|cs|STATE.borrow(cs).borrow().start.unwrap());let elapsed=tick.wrapping_sub(start);
    if elapsed>plan::DURATION+plan::DRAIN_TICKS {
        free(|cs|failure(true,elapsed,&STATE.borrow(cs).borrow()));
    }
    if !plan::held(elapsed) && uart_io::app_stats().tx_pending!=0 {
        uart_io::transmit();
        free(|cs|STATE.borrow(cs).borrow_mut().tx_events+=1);
        gate::uart_irq(UartRole::AppUart);
    }
    let stats=uart_io::app_stats();
    if elapsed<plan::DURATION && elapsed%plan::PERIOD==0 {
        let mut command=[0;plan::COMMAND_BYTES];
        let send=free(|cs| {
            let mut s=STATE.borrow(cs).borrow_mut();
            if s.sent-s.received>=plan::MAX_OUTSTANDING {return 0;}
            let n=plan::command(s.sent,&mut command);
            if stats.rx_pending+n>256 {return 0;}
            s.sent+=1;s.injected+=n as u32;s.rx_events+=1;n
        });
        if send!=0 {uart_io::receive(&command[..send]);gate::uart_irq(UartRole::AppUart);}
    } else if elapsed<plan::DURATION && elapsed%plan::PERIOD==plan::PERIOD/2 && stats.rx_pending+plan::BAD_BYTES<=256 {
        let mut bad=[b'!';plan::BAD_BYTES];bad[plan::BAD_BYTES-1]=b'\n';
        free(|cs| {let mut s=STATE.borrow(cs).borrow_mut();s.bad_lines+=1;s.injected+=bad.len() as u32;s.rx_events+=1;});
        uart_io::receive(&bad);gate::uart_irq(UartRole::AppUart);
    }
    if elapsed>0 && elapsed<=plan::DURATION && elapsed%plan::WINDOW_TICKS==0 {window(tick);}
    if elapsed<plan::DURATION {return false;}
    let (wait,pending)=gate::probe_wait_snapshot();
    let quiet=pending==2 && gate::queue_probe_waiting(task_ids().command(),5) &&
        (gate::queue_probe_waiting(task_ids().tx(),8)||gate::queue_probe_waiting(task_ids().tx(),9));
    let queues=gate::joint_queues();
    let stats=uart_io::app_stats();
    free(|cs| {
        let mut s=STATE.borrow(cs).borrow_mut();
        if !quiet || queues!=[0;7] || stats.rx_pending!=0 || stats.tx_pending!=0 ||
            s.received!=s.sent || s.diagnostics!=s.accepted || s.accepted+s.dropped!=s.bad_lines || s.len!=0 ||
            plan::server_replies_pending(s.server_replies,s.snapshots,s.unknown) {return false;}
        // The full copy scan must not occupy every SysTick while workers drain.
        assert!(gate::joint_copies_zero());assert_eq!((wait.cancelled,wait.failed),(0,0));
        assert_eq!(wait.started,wait.granted+wait.timed_out+wait.cancelled+wait.failed+pending as u32);
        assert_eq!(stats.rx_bytes.wrapping_sub(s.rx_start),s.injected);
        assert_eq!(stats.tx_bytes.wrapping_sub(s.tx_start),s.wire);
        assert_eq!(s.echoes+s.snapshots+s.unknown,s.sent);assert_eq!(s.windows,plan::WINDOWS);
        assert!(s.sent>=80 && s.server_replies>=10 && s.bad_lines>=80);
        if (s.server_success,s.server_stale)!=(s.snapshots,s.unknown) {
            tick_end();timing_receipt();
        }
        assert_eq!((s.server_success,s.server_stale),(s.snapshots,s.unknown));
        assert_eq!(s.server_replies,s.snapshots+s.unknown);
        assert_eq!(s.feed_attempts,s.feed_success+s.feed_refused);
        assert_eq!(s.feed_success as u32,crate::health_io::app_stats().4-s.feeds_start);
        assert_eq!(s.rx_events,s.sent+s.bad_lines);assert!(s.tx_events>0);
        assert!(TX_BLOCKS.load(Ordering::Relaxed)>0,"no actual TX block exercised");
        assert_eq!(crate::task::scheduler::probe_full_stack_scans(),0);
        s.done=true;
        hprintln!("JOINT_LOAD_IRQ_MODEL tx_events={} rx_events={} notifications={} idle=0 cnc=0 valid=true",
            s.tx_events,s.rx_events,s.tx_events+s.rx_events);
        hprintln!("JOINT_LOAD_BACKGROUND health_lines={}",s.health_lines);
        hprintln!("JOINT_LOAD_RESULT ticks=10000 windows=10 sent={} received={} echoes={} snapshots={} unknown={} bad={} accepted={} dropped={} diagnostic={} rx_bytes={} tx_bytes={} tx_blocks={} feeds={} server_replies={} server_success={} server_stale={} pending=2 queues=0 copies_zero=true valid=true",
            s.sent,s.received,s.echoes,s.snapshots,s.unknown,s.bad_lines,s.accepted,s.dropped,s.diagnostics,
            s.injected,s.wire,TX_BLOCKS.load(Ordering::Relaxed),crate::health_io::app_stats().4-s.feeds_start,
            s.server_replies,s.server_success,s.server_stale);
        true
    })
}
pub fn verified()->bool {free(|cs|STATE.borrow(cs).borrow().done)}
