//! Trusted scheduling stimulus and peer for four unchanged production workers.
use crate::{
    reference_app_config as cfg, reference_rpc_late_case as plan, rx_stats,
    task::{diagnostics::{TraceEvent, TraceEventKind}, domain::TaskPrivilege,
        protection as gate, scheduler, syscall_abi::{self as abi, Operation, Request}},
    uart_io::{self, UartRole},
};
use core::cell::RefCell;
use cortex_m::interrupt::{Mutex, free};
use cortex_m_semihosting::hprintln;

#[derive(Clone, Copy)]
enum Action {
    Submit(usize),
    Accept(usize),
    Wait { client: usize, id: u32, address: usize },
    Reply(u32),
}
#[derive(Clone, Copy)]
pub struct Observed { frame: usize, pid: usize, action: Action }
struct State {
    active: bool, start: u32, selector: usize, ids: [usize;4], high_id: u32,
    clients: [plan::Client;2], pending: [Option<Observed>;8],
    delays: u32, injections: u32, stats: u32, stat_mask: u32, stat_open: bool,
    unknown_headers: u32, known_headers: u32, echo: u32,
    health_unknown: u32, health_fresh: u32, samples: u32,
    svc: [u32;4], heartbeat: [u32;4], sleeps: [u32;4], selected: [u32;4],
    line: [u8;512], len: usize,
}
static STATE: Mutex<RefCell<State>> = Mutex::new(RefCell::new(State {
    active:false,start:0,selector:0,ids:[0;4],high_id:0,clients:[plan::Client::new();2],pending:[None;8],
    delays:0,injections:0,stats:0,stat_mask:0,stat_open:false,unknown_headers:0,known_headers:0,echo:0,
    health_unknown:0,health_fresh:0,samples:0,svc:[0;4],heartbeat:[0;4],sleeps:[0;4],selected:[0;4],
    line:[0;512],len:0,
}));

fn now() -> u32 { crate::timer::systick::now() }
fn word(at: usize) -> u32 {
    let mut bytes = [0;4];
    for (i,b) in bytes.iter_mut().enumerate() { *b = unsafe { ((at+i) as *const u8).read_volatile() }; }
    u32::from_le_bytes(bytes)
}
fn role(s: &State, pid: usize) -> usize { s.ids.iter().position(|&p|p==pid).expect("late role") }
pub fn active() -> bool { free(|cs|STATE.borrow(cs).borrow().active) }

pub fn start(tick: u32, ids: [usize;4], selector: usize) {
    assert_eq!(gate::reference_queues(),[0;5]);
    assert!(gate::reference_copies_zero());
    free(|cs| {
        let mut s = STATE.borrow(cs).borrow_mut();
        assert!(!s.active);
        s.active=true; s.start=tick; s.ids=ids; s.selector=selector;
    });
    hprintln!("REFERENCE_LATE_START selector={} delay_ms=130 wait_ms=100 clients=2 production_workers=4 extra_tasks=0 frame_rewrite=false timing=logical valid=true",selector);
}

pub fn before(sp: *mut u32, exc: u32) -> Option<Observed> {
    if !active() { return None; }
    let pid=scheduler::current_pid().unwrap();
    let frame=sp as usize;
    assert_eq!(exc,0xFFFF_FFFD);
    let Some(TaskPrivilege::Protected(domain))=scheduler::task_privilege(pid) else { panic!("late privilege") };
    assert!(domain.stack_contains(frame,32));
    let operation=abi::operation(word(frame)).unwrap();
    let r=free(|cs| {
        let mut s=STATE.borrow(cs).borrow_mut(); let r=role(&s,pid);
        s.svc[r]+=1;
        if operation==Operation::HeartbeatOwn { s.heartbeat[r]+=1; }
        r
    });
    if !matches!(operation,Operation::RpcSubmit|Operation::RpcAccept|Operation::RpcWait|Operation::RpcReply) { return None; }
    let at=word(frame+8) as usize;
    let len=operation.request_bytes();
    assert_eq!(word(frame+12) as usize,len);
    assert!(domain.writable(at,len));
    let mut bytes=[0;abi::MAX_REQUEST_BYTES];
    for(i,b) in bytes[..len].iter_mut().enumerate() { *b=unsafe{((at+i)as *const u8).read_volatile()}; }
    let request=Request::decode(operation,&bytes[..len]).unwrap();
    let handle=word(frame+4);
    let action=match request {
        Request::RpcSubmit{..}=>{
            assert!(r==0||r==3); assert_eq!(handle,cfg::RREQ.raw());
            Action::Submit(usize::from(r==3))
        }
        Request::RpcAccept{address,capacity,..}=>{
            assert_eq!((r,handle),(1,cfg::RREQ.raw()));
            assert_eq!(capacity,12+rx_stats::REQUEST_LIMIT); assert!(domain.writable(address,capacity));
            Action::Accept(address)
        }
        Request::RpcWait{id,address,capacity,..}=>{
            assert!(r==0||r==3); assert_eq!(handle,cfg::RREP.raw());
            assert_eq!(capacity,8+rx_stats::RESPONSE_LIMIT); assert!(domain.writable(address,capacity));
            Action::Wait{client:usize::from(r==3),id,address}
        }
        Request::RpcReply{id,..}=>{ assert_eq!((r,handle),(1,cfg::RREP.raw())); Action::Reply(id) }
        _=>unreachable!(),
    };
    Some(Observed{frame,pid,action})
}

fn complete_wait(s: &mut State, o: Observed, status: u32, value: u32) {
    let Action::Wait{client,id,address}=o.action else { panic!("non-wait completion") };
    assert_eq!(s.clients[client].pending,id);
    let unknown=if status==0 {
        assert_eq!((value,word(address),word(address+4)),(16,id,16));
        let mut bytes=[0;16];
        for(i,b) in bytes.iter_mut().enumerate(){*b=unsafe{((address+8+i)as *const u8).read_volatile()};}
        let rx_stats::Response::Snapshot(snapshot)=rx_stats::Response::decode(&bytes).unwrap() else {panic!("late snapshot")};
        assert_eq!((snapshot.line_drops,snapshot.command_drops),(1,0));
        false
    } else {
        assert_eq!((status,value),(17,id)); true
    };
    assert!(s.clients[client].wait_done(id,unknown,now()));
}

pub fn after(observed: Option<Observed>) {
    let Some(o)=observed else{return};
    let status=word(o.frame); let value=word(o.frame+4);
    if matches!(o.action,Action::Wait{..}) && gate::reference_pending(o.pid) {
        assert_eq!((status,value),(0,0));
        free(|cs| {let mut s=STATE.borrow(cs).borrow_mut(); assert!(s.pending[o.pid].is_none());s.pending[o.pid]=Some(o);});
        return;
    }
    let delay=free(|cs| {
        let mut s=STATE.borrow(cs).borrow_mut();
        match o.action {
            Action::Submit(client)=>{
                assert_eq!(status,0);assert!(value>s.high_id);s.high_id=value;
                assert!(s.clients[client].submit(value));
            }
            Action::Accept(address)=>{
                if status==0 {
                    assert_eq!((value,word(address+4),word(address+8)),(4,rx_stats::OPCODE,4));
                    let id=word(address);
                    let client=s.clients.iter().position(|c|c.pending==id).expect("unowned accepted RPC");
                    let pause=s.clients[client].accept(id,now()).expect("accept sequence");
                    if pause {s.delays+=1;return Some((client,id));}
                } else {assert_eq!(status,8);}
            }
            Action::Wait{..}=>complete_wait(&mut s,o,status,value),
            Action::Reply(id)=>{
                let client=s.clients.iter().position(|c|c.delayed==id||c.last==id).expect("unowned reply");
                let stale=if status==0{false}else{assert_eq!(status,18);true};
                assert!(s.clients[client].reply_done(id,stale,now()));
            }
        }
        None
    });
    if let Some((client,id))=delay {
        assert_eq!(scheduler::current_pid(),Some(o.pid));
        assert!(matches!(scheduler::task_diagnostics_cached(o.pid).unwrap().state,crate::task::tcb::TaskState::Running));
        assert!(!gate::reference_pending(o.pid));
        // The real accept has finished. Suspend the owning RX before its user
        // continuation, without changing a request, reply or exception frame.
        scheduler::sleep_ms(plan::DELAY_MS);
        assert_eq!((word(o.frame),word(o.frame+4)),(status,value));
        hprintln!("REFERENCE_LATE_DELAY client={} id={} tick={} delay_ms=130 real_accept=true frame_same=true valid=true",client,id,now());
    }
}

pub fn trace(event: TraceEvent) {
    if !active(){return;}
    free(|cs| {
        let mut s=STATE.borrow(cs).borrow_mut();
        let Some(r)=s.ids.iter().position(|&pid|pid==event.pid)else{return};
        match event.kind {
            TraceEventKind::ContextSwitch=>s.selected[r]+=1,
            TraceEventKind::TaskSleep=>s.sleeps[r]+=1,
            TraceEventKind::TaskUnblock=>{
                if let Some(o)=s.pending[event.pid].take(){complete_wait(&mut s,o,word(o.frame),word(o.frame+4));}
            }
            _=>(),
        }
    });
}

fn field<'a>(line:&'a str,key:&str)->Option<&'a str>{line.split_ascii_whitespace().find_map(|w|w.strip_prefix(key))}
enum Line { Stat(bool), Task(u32), Echo, Health(bool), Sample, Diagnostic }
fn classify(line:&str)->Line {
    if line.starts_with("STAT ")||line.starts_with("health:") {
        for(key,value)in[("wd=","true"),("live=","5"),("hb=","4"),("stale=","0")]{assert_eq!(field(line,key),Some(value));}
        let unknown=match field(line,"line_drop=").unwrap(){"unknown"=>true,"1"=>false,_=>panic!("late line count")};
        if line.starts_with("STAT "){Line::Stat(unknown)}else{Line::Health(unknown)}
    }else if let Some(rest)=line.strip_prefix("TASK pid="){
        Line::Task(rest.split_ascii_whitespace().next().unwrap().parse().unwrap())
    }else if line=="after-late"{Line::Echo}
    else if line.starts_with("health_sample:"){Line::Sample}
    else if line.starts_with("diag: "){Line::Diagnostic}
    else{panic!("unexpected late protocol line")}
}

pub fn observe_byte(byte:u8){
    free(|cs| {
        let mut s=STATE.borrow(cs).borrow_mut();
        if byte==b'\r'{return;}
        if byte!=b'\n'{let at=s.len;assert!(at<s.line.len());s.line[at]=byte;s.len+=1;return;}
        let line=core::str::from_utf8(&s.line[..s.len]).unwrap();
        hprintln!("REFERENCE_LATE_LINE {}",line);
        let record=classify(line);
        s.len=0;
        match record {
            Line::Stat(unknown)=>{
                assert!(!s.stat_open&&s.stats<2);
                assert_eq!(unknown,s.stats==0);
                s.unknown_headers+=u32::from(unknown);s.known_headers+=u32::from(!unknown);
                s.stat_open=true;s.stat_mask=0;
            }
            Line::Task(pid)=>{
                assert!(s.stat_open&&pid<8);
                let mask=s.ids.iter().fold(1,|mask,&pid|mask|(1<<pid));let bit=1<<pid;
                assert_ne!(mask&bit,0);assert_eq!(s.stat_mask&bit,0);s.stat_mask|=bit;
                if s.stat_mask==mask{s.stat_open=false;s.stats+=1;}
            }
            Line::Echo=>{assert_eq!(s.stats,2);s.echo+=1;assert_eq!(s.echo,1);}
            Line::Health(unknown)=>{
                if unknown{s.health_unknown+=1;assert_eq!(s.health_unknown,1);}
                else if s.health_unknown==1{s.health_fresh+=1;}
            }
            Line::Sample=>s.samples+=1,
            Line::Diagnostic=>(),
        }
    });
}

pub fn on_tick(tick:u32){
    uart_io::transmit();
    gate::uart_irq(UartRole::AppUart);
    let (input,ready)=free(|cs| {
        let mut s=STATE.borrow(cs).borrow_mut();let elapsed=tick.wrapping_sub(s.start);
        assert!(elapsed<=plan::DEADLINE_TICKS,"late integration deadline");
        let input=if s.injections==0&&elapsed>=5{s.injections=1;Some(&b"STAT\n"[..])}
            else if s.injections==1&&s.stats==1&&s.clients[0].stale==1{
                s.injections=2;Some(&b"STAT\nECHO after-late\n"[..])
            }else{None};
        let ready=elapsed>=plan::MIN_TICKS&&s.clients.iter().all(plan::Client::complete)
            &&s.stats==2&&s.echo==1&&s.health_unknown==1&&s.health_fresh>=1&&s.samples>=2&&s.len==0
            &&s.pending.iter().all(Option::is_none);
        (input,ready)
    });
    if let Some(bytes)=input{uart_io::receive(bytes);}
    if ready&&uart_io::app_stats().tx_pending==0&&gate::reference_queues()==[0;5]&&gate::reference_copies_zero(){receipt(tick);}
}

fn receipt(tick:u32)->! {
    let(clients,svc,hb,sleeps,selected,selector,start,delays)=free(|cs|{
        let s=STATE.borrow(cs).borrow();
        assert_eq!((s.injections,s.stats,s.echo,s.unknown_headers,s.known_headers,s.delays),(2,2,1,1,1,2));
        (s.clients,s.svc,s.heartbeat,s.sleeps,s.selected,s.selector,s.start,s.delays)
    });
    for i in 0..2{
        let c=clients[i];assert!(c.complete());
        hprintln!("REFERENCE_LATE_CLIENT client={} submitted=2 accepted=2 unknown=1 stale=1 ok=1 replied=1 delayed_id={} fresh_id={} accepted_tick={} unknown_tick={} stale_tick={} reply_tick={} ok_tick={} valid=true",i,c.delayed,c.last,c.accept_tick,c.unknown_tick,c.stale_tick,c.reply_tick,c.ok_tick);
    }
    for r in 0..4 {
        assert!(svc[r]>0&&hb[r]>0&&sleeps[r]>0&&selected[r]>0);
        hprintln!("REFERENCE_LATE_ROLE role={} svc={} heartbeat={} sleeps={} selected={} valid=true",r,svc[r],hb[r],sleeps[r],selected[r]);
    }
    let(w,pending)=gate::probe_wait_snapshot();
    assert_eq!(pending,2);assert_eq!(w.started,w.granted+w.timed_out+w.failed+w.cancelled+pending as u32);
    assert_eq!((w.failed,w.cancelled),(0,0));
    hprintln!("REFERENCE_LATE_RESULT selector={} elapsed={} clients=2 delays={} stat_unknown=1 stat_fresh=1 echo=1 health_unknown=1 health_fresh=true queues=0 copies_zero=true pending=2 frame_rewrite=false prototype=false normal_watchdog=true valid=true",selector,tick.wrapping_sub(start),delays);
    hprintln!("PASS MPU case=reference-app result=0");
    crate::finish(true)
}
