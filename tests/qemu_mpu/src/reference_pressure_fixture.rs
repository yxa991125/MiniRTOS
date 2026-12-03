//! Serial-only load around the unchanged four production workers and service paths.
use crate::{reference_app_config as cfg,reference_pressure_case as plan,ringbuf_core::RingBuf,
    task::{diagnostics::{TraceEvent,TraceEventKind},domain::TaskPrivilege,protection as gate,scheduler,
        syscall_abi::{self as abi,Operation,Request},tcb::TaskState},uart_io::{self,UartRole}};
use core::{cell::RefCell,sync::atomic::{AtomicBool,Ordering}};
use cortex_m::interrupt::{free,Mutex};
use cortex_m_semihosting::hprintln;
static ACTIVE:AtomicBool=AtomicBool::new(false);
pub fn active()->bool{ACTIVE.load(Ordering::Acquire)}
#[derive(Clone,Copy)]
struct Counts{
    svc:[u32;4],heartbeat:[u32;4],selected:[u32;4],sleep:[u32;4],
    cmd_sent:u32,cmd_received:u32,r_sent:u32,r_received:u32,r_committed:u32,r_wire:u32,
    log_attempt:[u32;2],log_accepted:[u32;2],log_dropped:[u32;2],d_received:u32,d_committed:u32,d_wire:u32,
    submit:[u32;2],not_submitted:[u32;2],reply_ok:[u32;2],reply_unknown:[u32;2],server_accept:u32,server_ok:u32,server_stale:u32,
    feeds:u32,feed_refused:u32,rx_read:u32,tx_blocks:u32,full_refused:u32,held_refused:u32,
}
impl Counts{const fn new()->Self{Self{svc:[0;4],heartbeat:[0;4],selected:[0;4],sleep:[0;4],cmd_sent:0,cmd_received:0,
    r_sent:0,r_received:0,r_committed:0,r_wire:0,log_attempt:[0;2],log_accepted:[0;2],log_dropped:[0;2],d_received:0,d_committed:0,d_wire:0,
    submit:[0;2],not_submitted:[0;2],reply_ok:[0;2],reply_unknown:[0;2],server_accept:0,server_ok:0,server_stale:0,feeds:0,feed_refused:0,rx_read:0,tx_blocks:0,full_refused:0,held_refused:0}}}
#[derive(Clone,Copy)]
enum Action{Heartbeat,Feed,RxRead,CommandSend,ReliableSend,Log{who:usize,full:bool,held:bool},Receive{address:usize,kind:u8,diag:bool},
    Write{address:usize,len:usize,commits:u32},Submit(usize),ReplyWait{client:usize,id:u32,address:usize},Accept{address:usize},Reply}
#[derive(Clone,Copy)]
pub struct Observed{frame:usize,pid:usize,role:usize,action:Action}
#[derive(Clone,Copy)]
struct Stage{address:usize,len:usize,kind:u8}
struct State{
    ids:[usize;4],selector:usize,start:u32,done:bool,counts:Counts,last:Counts,pending:[Option<Observed>;8],warm:[Option<Observed>;8],clients:[u32;2],last_id:[u32;2],last_line_drop:[u32;2],
    stage:Option<Stage>,oracle:RingBuf<1024>,line:[u8;512],len:usize,cr:bool,
    sent:usize,received:usize,echoes:usize,stats:usize,stat_mask:u32,stat_header:bool,unknown_headers:usize,bad:usize,drop_lines:usize,health_lines:usize,
    injected:u32,wire:u32,rx_start:u32,tx_start:u32,feeds_start:u32,windows:u32,last_received:usize,last_rx:u32,last_tx:u32,
    seen:[u32;4],high:[u32;5],fair_run:u32,max_run:u32,full_bursts:u32,diag_empty:bool,tx_events:u32,rx_events:u32,
    burst_bad:usize,burst_first:u32,burst_last:u32,
}
static STATE:Mutex<RefCell<State>>=Mutex::new(RefCell::new(State{
    ids:[0;4],selector:0,start:0,done:false,counts:Counts::new(),last:Counts::new(),pending:[None;8],warm:[None;8],clients:[0;2],last_id:[0;2],last_line_drop:[1;2],
    stage:None,oracle:RingBuf::new(),line:[0;512],len:0,cr:false,sent:0,received:0,echoes:0,stats:0,stat_mask:0,stat_header:false,unknown_headers:0,bad:0,drop_lines:0,health_lines:0,
    injected:0,wire:0,rx_start:0,tx_start:0,feeds_start:0,windows:0,last_received:0,last_rx:0,last_tx:0,seen:[0;4],high:[0;5],
    fair_run:0,max_run:0,full_bursts:0,diag_empty:false,tx_events:0,rx_events:0,burst_bad:0,burst_first:u32::MAX,burst_last:0,
}));
fn now()->u32{crate::timer::systick::now()}
fn word(at:usize)->u32{unsafe{(at as *const u32).read_volatile()}}
fn role(s:&State,pid:usize)->Option<usize>{s.ids.iter().position(|&p|p==pid)}
fn field<'a>(text:&'a str,key:&str)->Option<&'a str>{text.split_ascii_whitespace().find_map(|w|w.strip_prefix(key))}
fn number(text:&str,key:&str)->u32{field(text,key).expect("missing numeric field").parse().unwrap()}
fn health_fields(text:&str){
    for(key,value)in[("wd=","true"),("live=","5"),("hb=","4"),("stale=","0")]{assert_eq!(field(text,key),Some(value));}
}
pub fn start(tick:u32,ids:[usize;4],selector:usize){
    assert!(!active());let io=uart_io::app_stats();assert_eq!((io.rx_pending,io.tx_pending),(0,0));
    assert_eq!(gate::reference_queues(),[0;5]);assert!(gate::reference_copies_zero());
    let mut seen=[0;4];for(i,pid)in ids.into_iter().enumerate(){seen[i]=tick.wrapping_sub(scheduler::task_diagnostics_cached(pid).unwrap().heartbeat_age_ticks);}
    free(|cs|{let mut s=STATE.borrow(cs).borrow_mut();s.start=tick;s.ids=ids;s.selector=selector;s.rx_start=io.rx_bytes;s.tx_start=io.tx_bytes;
        s.last_rx=io.rx_bytes;s.last_tx=io.tx_bytes;s.feeds_start=crate::health_io::app_stats().4;s.seen=seen;
        // Carry the two already-registered idle receives across the observation boundary.
        assert_eq!(s.warm.iter().filter(|o|o.is_some()).count(),2);s.pending=s.warm;
        for o in s.pending.iter().flatten(){assert_eq!(ids[o.role],o.pid);assert!(gate::reference_pending(o.pid));}
    });
    ACTIVE.store(true,Ordering::Release);
    hprintln!("REFERENCE_PRESSURE_START selector={} stimulus=v2 duration=10000 windows=10 window_ticks=1000 hold=400 period=40 outstanding=8 payload=128 bad_bytes=194 burst_lines=12 drain=2000 priorities=1,2,3,4 prototype=false normal_watchdog=true",selector);
}
fn decode(frame:usize,pid:usize,op:Operation)->Request{
    let Some(TaskPrivilege::Protected(d))=scheduler::task_privilege(pid)else{panic!("reference caller")};
    let len=op.request_bytes();let at=word(frame+8)as usize;assert_eq!(word(frame+12)as usize,len);
    if len==0{assert_eq!(at,0);}else{assert!(d.writable(at,len));}
    let mut bytes=[0;abi::MAX_REQUEST_BYTES];for(i,b)in bytes[..len].iter_mut().enumerate(){*b=unsafe{((at+i)as *const u8).read_volatile()};}
    Request::decode(op,&bytes[..len]).unwrap()
}
pub fn before(sp:*mut u32,exc:u32)->Option<Observed>{
    let pid=scheduler::current_pid()?;let frame=sp as usize;
    let r=if active(){free(|cs|role(&STATE.borrow(cs).borrow(),pid)).unwrap()}
        else{cfg::DOMAINS.iter().position(|&d|scheduler::task_privilege(pid)==Some(TaskPrivilege::Protected(d))).unwrap()};
    assert_eq!(exc,0xFFFF_FFFD);let Some(TaskPrivilege::Protected(d))=scheduler::task_privilege(pid)else{unreachable!()};assert!(frame&7==0&&d.stack_contains(frame,32));
    let op=abi::operation(word(frame)).unwrap();
    let handle=word(frame+4);let request=decode(frame,pid,op);
    if !active(){
        let action=match request{
            Request::QueueReceive{address,..} if r==0=>Action::Receive{address,kind:b'C',diag:false},
            Request::QueueReceiveBytes{address,..} if r==2=>Action::Receive{address,kind:b'R',diag:false},
            Request::LogDrain{address,..} if r==2=>Action::Receive{address,kind:b'D',diag:false},
            _=>return None,
        };
        return Some(Observed{frame,pid,role:r,action});
    }
    free(|cs|STATE.borrow(cs).borrow_mut().counts.svc[r]+=1);
    let action=match request{
        Request::HeartbeatOwn=>Action::Heartbeat,Request::WatchdogFeed=>{assert_eq!(r,3);Action::Feed},
        Request::UartRead{..} if r==1=>{assert_eq!(handle,cfg::APP.raw());Action::RxRead},
        Request::QueueSend{..} if r==1=>{assert_eq!(handle,cfg::COMMANDS.raw());Action::CommandSend},
        Request::QueueSend{..} if r==0=>{assert_eq!(handle,cfg::OUT.raw());Action::ReliableSend},
        Request::LogSubmit{..}=>{
            assert!(r==1||r==3);assert_eq!(handle,cfg::LOG.raw());let full=gate::reference_queues()[2]==8;
            let held=free(|cs|now().wrapping_sub(STATE.borrow(cs).borrow().start)<plan::HOLD);
            Action::Log{who:usize::from(r==3),full,held}
        }
        Request::QueueReceive{address,..} if r==0=>{assert_eq!(handle,cfg::COMMANDS.raw());Action::Receive{address,kind:b'C',diag:false}},
        Request::QueueReceiveBytes{address,..} if r==2=>{
            assert_eq!(handle,cfg::OUT.raw());let diag=gate::reference_queues()[2]!=0;Action::Receive{address,kind:b'R',diag}
        }
        Request::LogDrain{address,..} if r==2=>{assert_eq!(handle,cfg::LOG.raw());Action::Receive{address,kind:b'D',diag:false}},
        Request::UartWrite{address,len,..}=>{
            assert_eq!((r,handle),(2,cfg::APP.raw()));assert!(d.writable(address,len));
            let commits=free(|cs|{let s=STATE.borrow(cs).borrow();let stage=s.stage.expect("TX write without record");assert_eq!((address,len),(stage.address,stage.len));s.counts.r_committed+s.counts.d_committed});
            Action::Write{address,len,commits}
        }
        Request::RpcSubmit{..}=>{assert!(r==0||r==3);assert_eq!(handle,cfg::RREQ.raw());Action::Submit(usize::from(r==3))},
        Request::RpcWait{id,address,..}=>{assert!(r==0||r==3);assert_eq!(handle,cfg::RREP.raw());Action::ReplyWait{client:usize::from(r==3),id,address}},
        Request::RpcAccept{address,..}=>{assert_eq!((r,handle),(1,cfg::RREQ.raw()));Action::Accept{address}},
        Request::RpcReply{..}=>{assert_eq!((r,handle),(1,cfg::RREP.raw()));Action::Reply},
        _=>return None,
    };
    Some(Observed{frame,pid,role:r,action})
}
fn consume(s:&mut State,address:usize,kind:u8,diag:bool,len:usize){
    if kind==b'C'{s.counts.cmd_received+=1;return;}
    assert!(s.stage.is_none());assert!((2..=512).contains(&len));
    if kind==b'R'{
        s.counts.r_received+=1;
        if diag&&!s.diag_empty{s.fair_run+=1;assert!(s.fair_run<=8);s.max_run=s.max_run.max(s.fair_run);}
        else{s.fair_run=1;}
        s.diag_empty=false;
    }else{s.counts.d_received+=1;s.full_bursts+=u32::from(s.fair_run==8);s.fair_run=0;s.diag_empty=false;}
    s.stage=Some(Stage{address,len,kind});
}
fn complete(s:&mut State,o:Observed,status:u32,value:u32){
    match o.action{
        Action::Heartbeat=>{assert_eq!((status,value),(0,0));s.counts.heartbeat[o.role]+=1;}
        Action::Feed=>{assert_eq!(status,0);assert!(value<=1);if value==1{s.counts.feeds+=1;}else{s.counts.feed_refused+=1;}},
        Action::RxRead=>{if status==0{s.counts.rx_read+=value;}else{assert_eq!(status,8);}},
        Action::CommandSend=>{assert_eq!((status,value),(0,0));s.counts.cmd_sent+=1;}
        Action::ReliableSend=>{if status==0{s.counts.r_sent+=1;}else{assert_eq!(status,15);}},
        Action::Log{who,full,held}=>{
            assert_eq!(status,0);assert_eq!(value,u32::from(!full));s.counts.log_attempt[who]+=1;
            if value==1{s.counts.log_accepted[who]+=1;}else{
                s.counts.log_dropped[who]+=1;s.counts.full_refused+=1;s.counts.held_refused+=u32::from(held);
            }
        }
        Action::Receive{address,kind,diag}=>{
            if status==0{consume(s,address,kind,diag,value as usize);}
            else{assert_eq!(status,8);if kind==b'D'{s.diag_empty=true;}}
        }
        Action::Write{address,len,commits}=>{
            let stage=s.stage.unwrap();assert_eq!((address,len),(stage.address,stage.len));
            let done=s.counts.r_committed+s.counts.d_committed;
            if status==0{assert_eq!(value as usize,len);assert_eq!(done,commits+1);s.stage=None;}
            else{assert_eq!((status,value),(15,0));assert_eq!(done,commits);}
        }
        Action::Submit(client)=>{
            assert_eq!(s.clients[client],0);
            if status==0{assert!(value>s.last_id[client]&&value!=s.clients[1-client]);s.last_id[client]=value;s.clients[client]=value;s.counts.submit[client]+=1;}
            else{assert_eq!((status,value),(15,0));s.counts.not_submitted[client]+=1;}
        }
        Action::ReplyWait{client,id,address}=>{
            assert_eq!(s.clients[client],id);
            if status==0{
                assert_eq!((value,word(address),word(address+4)),(16,id,16));
                let mut bytes=[0;16];for(i,b)in bytes.iter_mut().enumerate(){*b=unsafe{((address+8+i)as *const u8).read_volatile()};}
                let crate::rx_stats::Response::Snapshot(snapshot)=crate::rx_stats::Response::decode(&bytes).unwrap()else{panic!("RX stats rejection")};
                assert_eq!(snapshot.command_drops,0);assert!(snapshot.line_drops>=s.last_line_drop[client]&&snapshot.line_drops<=s.bad as u32+1);
                s.last_line_drop[client]=snapshot.line_drops;s.counts.reply_ok[client]+=1;
            }else{assert_eq!((status,value),(17,id));s.counts.reply_unknown[client]+=1;}
            s.clients[client]=0;
        }
        Action::Accept{address}=>{if status==0{assert_eq!(value,4);assert!(word(address)!=0);s.counts.server_accept+=1;}else{assert_eq!(status,8);}}
        Action::Reply=>{if status==0{s.counts.server_ok+=1;}else{assert_eq!(status,18);s.counts.server_stale+=1;}}
    }
}
pub fn after(observed:Option<Observed>){
    let Some(o)=observed else{return;};let status=word(o.frame);let value=word(o.frame+4);
    let pending=gate::reference_pending(o.pid);
    if !active(){free(|cs|STATE.borrow(cs).borrow_mut().warm[o.pid]=pending.then_some(o));return;}
    free(|cs|{
        let mut s=STATE.borrow(cs).borrow_mut();
        if pending{
            assert!(s.pending[o.pid].is_none());assert_eq!((status,value),(0,0));s.pending[o.pid]=Some(o);
        }else{complete(&mut s,o,status,value);}
        let q=gate::reference_queues();for i in 0..5{s.high[i]=s.high[i].max(q[i]);}
        assert!(q.iter().zip([8,8,8,2,2]).all(|(&n,max)|n<=max));
    });
}
pub fn trace(event:TraceEvent){
    if !active(){
        if event.kind==TraceEventKind::TaskUnblock{free(|cs|STATE.borrow(cs).borrow_mut().warm[event.pid]=None);}
        return;
    }
    free(|cs|{
        let mut s=STATE.borrow(cs).borrow_mut();let Some(r)=role(&s,event.pid)else{return;};
        match event.kind{
            TraceEventKind::ContextSwitch=>s.counts.selected[r]+=1,
            TraceEventKind::TaskSleep=>s.counts.sleep[r]+=1,
            TraceEventKind::TaskUnblock=>{if let Some(o)=s.pending[event.pid].take(){complete(&mut s,o,word(o.frame),word(o.frame+4));}}
            TraceEventKind::TaskBlock if r==2=>{
                let at=cortex_m::register::psp::read()as usize;
                if word(at)==Operation::UartWaitTx.selector(){s.counts.tx_blocks+=1;}
            }
            _=>(),
        }
    });
}
pub fn committed(bytes:&[u8]){
    if !active(){return;}
    free(|cs|{
        let mut s=STATE.borrow(cs).borrow_mut();let stage=s.stage.expect("unowned UART record");
        assert_eq!(stage.len,bytes.len());assert!(bytes.ends_with(b"\r\n"));
        assert!(bytes[..bytes.len()-2].iter().all(|b|b.is_ascii_graphic()||*b==b' '));
        s.oracle.push_exact(bytes).expect("oracle exceeds actual UART ring");
        if stage.kind==b'R'{s.counts.r_committed+=1;}else{s.counts.d_committed+=1;}
    });
}
fn parse_line(s:&mut State,text:&str){
    if text=="ERR line_drop"{s.drop_lines+=1;s.counts.d_wire+=1;return;}
    if plan::health_line(text){if text.starts_with("health: "){health_fields(text);}s.health_lines+=1;s.counts.d_wire+=1;return;}
    assert!(s.received<s.sent,"unsolicited reliable reply");s.counts.r_wire+=1;
    if plan::stat(s.received){
        if !s.stat_header{
            assert!(text.starts_with("STAT "));health_fields(text);assert_eq!(field(text,"cmd_drop="),Some("0"));
            match field(text,"line_drop=").unwrap(){"unknown"=>s.unknown_headers+=1,value=>{let n:u32=value.parse().unwrap();assert!((1..=s.bad as u32+1).contains(&n));}}
            s.stat_header=true;s.stat_mask=0;return;
        }
        assert!(text.starts_with("TASK pid="));let pid=number(text,"pid=");assert!(pid<8);
        let mask=s.ids.iter().fold(1u32,|m,p|m|(1<<p));let bit=1<<pid;assert_ne!(mask&bit,0);assert_eq!(s.stat_mask&bit,0);
        assert!(text.contains(" state=")&&text.contains(" prio=")&&text.contains(" stack_free_low="));s.stat_mask|=bit;
        if s.stat_mask!=mask{return;}s.stats+=1;s.stat_header=false;
    }else{let mut expected=[0;plan::PAYLOAD];plan::body(s.received,&mut expected);assert_eq!(text.as_bytes(),expected);s.echoes+=1;}
    s.received+=1;
}
pub fn observe(byte:u8){
    free(|cs|{
        let mut s=STATE.borrow(cs).borrow_mut();assert_eq!(s.oracle.pop(),Some(byte));s.wire+=1;
        if byte==b'\r'{assert!(!s.cr);s.cr=true;return;}
        if byte!=b'\n'{assert!(!s.cr);let n=s.len;assert!(n<s.line.len());s.line[n]=byte;s.len+=1;return;}
        assert!(s.cr);s.cr=false;let mut line=[0;512];let n=s.len;line[..n].copy_from_slice(&s.line[..n]);s.len=0;
        let text=core::str::from_utf8(&line[..n]).unwrap();parse_line(&mut s,text);
    });
}
fn window(tick:u32){
    let(ids,old_seen)=free(|cs|{let s=STATE.borrow(cs).borrow();(s.ids,s.seen)});let mut seen=[0;4];
    for(i,pid)in ids.into_iter().enumerate(){
        let t=scheduler::task_diagnostics_cached(pid).unwrap();assert_eq!((t.base_priority,t.priority),((i+1)as u8,(i+1)as u8));
        assert!(matches!(t.privilege,TaskPrivilege::Protected(_))&&t.heartbeat_registered&&!t.heartbeat_stale&&t.heartbeat_age_ticks<1000);
        assert!(t.stack_free_low_water_words>64);seen[i]=tick.wrapping_sub(t.heartbeat_age_ticks);assert_ne!(seen[i],old_seen[i]);
    }
    let io=uart_io::app_stats();let feeds=crate::health_io::app_stats().4;
    free(|cs|{
        let mut s=STATE.borrow(cs).borrow_mut();let c=s.counts;let last=s.last;
        for i in 0..4{assert!(c.svc[i]>last.svc[i]&&c.heartbeat[i]>last.heartbeat[i]&&c.selected[i]>last.selected[i]&&c.sleep[i]>last.sleep[i]);}
        assert!(s.received>s.last_received&&io.rx_bytes>s.last_rx&&io.tx_bytes>s.last_tx&&c.feeds>last.feeds&&c.server_accept>last.server_accept);
        assert_eq!(c.feed_refused,0);assert_eq!(feeds-s.feeds_start,c.feeds);
        hprintln!("REFERENCE_PRESSURE_WINDOW index={} ticks=1000 replies={} rx_bytes={} tx_bytes={} feeds={} server_requests={} svc={},{},{},{} heartbeat={},{},{},{} selected={},{},{},{} sleeps={},{},{},{} progress=30 fresh=true valid=true",
            s.windows,s.received-s.last_received,io.rx_bytes-s.last_rx,io.tx_bytes-s.last_tx,c.feeds-last.feeds,c.server_accept-last.server_accept,
            c.svc[0]-last.svc[0],c.svc[1]-last.svc[1],c.svc[2]-last.svc[2],c.svc[3]-last.svc[3],
            c.heartbeat[0]-last.heartbeat[0],c.heartbeat[1]-last.heartbeat[1],c.heartbeat[2]-last.heartbeat[2],c.heartbeat[3]-last.heartbeat[3],
            c.selected[0]-last.selected[0],c.selected[1]-last.selected[1],c.selected[2]-last.selected[2],c.selected[3]-last.selected[3],
            c.sleep[0]-last.sleep[0],c.sleep[1]-last.sleep[1],c.sleep[2]-last.sleep[2],c.sleep[3]-last.sleep[3]);
        s.windows+=1;s.last=c;s.last_received=s.received;s.last_rx=io.rx_bytes;s.last_tx=io.tx_bytes;s.seen=seen;
    });
}
pub fn on_tick(tick:u32){
    let elapsed=free(|cs|tick.wrapping_sub(STATE.borrow(cs).borrow().start));assert!(elapsed<=plan::DURATION+plan::DRAIN,"reference pressure drain deadline");
    if !plan::held(elapsed)&&uart_io::app_stats().tx_pending!=0{
        uart_io::transmit();free(|cs|STATE.borrow(cs).borrow_mut().tx_events+=1);gate::uart_irq(UartRole::AppUart);
    }
    let io=uart_io::app_stats();
    if elapsed<plan::DURATION&&elapsed%plan::PERIOD==0{
        let mut bytes=[0;plan::COMMAND_BYTES];let n=free(|cs|{let mut s=STATE.borrow(cs).borrow_mut();
            if s.sent-s.received>=plan::OUTSTANDING{return 0;}let n=plan::command(s.sent,&mut bytes);if io.rx_pending+n>256{return 0;}
            s.sent+=1;s.injected+=n as u32;s.rx_events+=1;n});
        if n!=0{uart_io::receive(&bytes[..n]);gate::uart_irq(UartRole::AppUart);}
    }else if elapsed<plan::DURATION&&elapsed%plan::PERIOD==plan::PERIOD/2&&io.rx_pending+plan::BAD_BYTES<=256{
        let mut bytes=[b'!';plan::BAD_BYTES];bytes[plan::BAD_BYTES-1]=b'\n';
        free(|cs|{let mut s=STATE.borrow(cs).borrow_mut();s.bad+=1;s.injected+=plan::BAD_BYTES as u32;s.rx_events+=1;});
        uart_io::receive(&bytes);gate::uart_irq(UartRole::AppUart);
    }else{
        let(lines,tx)=free(|cs|{let s=STATE.borrow(cs).borrow();(s.burst_bad,s.ids[2])});
        if plan::burst_slot(elapsed,lines,io.rx_pending,gate::reference_tx_waiting(tx)){
            let mut bytes=[b'!';plan::BAD_BYTES];bytes[plan::BAD_BYTES-1]=b'\n';
            free(|cs|{
                let mut s=STATE.borrow(cs).borrow_mut();assert!(s.stage.is_some());
                if s.burst_bad==0{s.burst_first=elapsed;}s.burst_last=elapsed;s.burst_bad+=1;
                s.bad+=1;s.injected+=plan::BAD_BYTES as u32;s.rx_events+=1;
            });
            uart_io::receive(&bytes);gate::uart_irq(UartRole::AppUart);
        }
    }
    if elapsed!=0&&elapsed<=plan::DURATION&&elapsed%plan::WINDOW==0{window(tick);}
    if elapsed<plan::DURATION{return;}
    let ids=free(|cs|STATE.borrow(cs).borrow().ids);let(w,pending)=gate::probe_wait_snapshot();let q=gate::reference_queues();let io=uart_io::app_stats();
    if pending!=2||q!=[0;5]||io.rx_pending!=0||io.tx_pending!=0||!gate::queue_probe_waiting(ids[0],5)||
        !(gate::queue_probe_waiting(ids[2],8)||gate::queue_probe_waiting(ids[2],9))||scheduler::task_diagnostics_cached(ids[3]).unwrap().state!=TaskState::Sleeping{return;}
    free(|cs|{
        let mut s=STATE.borrow(cs).borrow_mut();let c=s.counts;
        if s.received!=s.sent||s.len!=0||s.cr||s.stat_header||s.stage.is_some()||s.clients!=[0;2]||s.oracle.len()!=0||
            c.d_wire!=c.log_accepted.iter().sum()||c.server_accept!=c.submit.iter().sum(){return;}
        assert!(gate::reference_copies_zero());assert_eq!(s.windows,10);assert!(s.sent>=80&&s.bad>=80);
        assert_eq!((c.cmd_sent,c.cmd_received),(s.sent as u32,s.sent as u32));
        let reliable=(s.echoes+s.stats*6)as u32;assert_eq!((c.r_sent,c.r_received,c.r_committed,c.r_wire),(reliable,reliable,reliable,reliable));
        assert_eq!((c.d_received,c.d_committed,c.d_wire),(c.log_accepted.iter().sum(),c.log_accepted.iter().sum(),c.log_accepted.iter().sum()));
        assert_eq!(c.log_attempt[0],s.bad as u32);assert_eq!(s.drop_lines as u32,c.log_accepted[0]);
        for i in 0..2{assert_eq!(c.log_attempt[i],c.log_accepted[i]+c.log_dropped[i]);assert_eq!(c.submit[i],c.reply_ok[i]+c.reply_unknown[i]);assert!(c.submit[i]>0);}
        assert_eq!((c.server_ok,c.server_stale),(c.reply_ok.iter().sum(),c.reply_unknown.iter().sum()));
        assert_eq!(s.unknown_headers as u32,c.not_submitted[0]+c.reply_unknown[0]);assert_eq!(c.submit[0]+c.not_submitted[0],s.stats as u32);
        assert_eq!(io.rx_bytes-s.rx_start,s.injected);assert_eq!(c.rx_read,s.injected);assert_eq!(io.tx_bytes-s.tx_start,s.wire);
        assert_eq!((io.rx_overflows,io.tx_overflows,io.rx_errors,io.tx_errors),(0,0,0,0));
        assert_eq!((w.failed,w.cancelled),(0,0));assert_eq!(w.started,w.granted+w.timed_out+2);
        assert_eq!((s.high[1],s.high[2]),(8,8));
        assert!(c.log_dropped.iter().sum::<u32>()>0&&c.tx_blocks>0,
            "reference coverage missing: log_dropped={} tx_blocks={} attempts={} accepted={} sent={} received={} high_log={} max_run={} full_bursts={}",
            c.log_dropped.iter().sum::<u32>(),c.tx_blocks,c.log_attempt.iter().sum::<u32>(),c.log_accepted.iter().sum::<u32>(),s.sent,s.received,s.high[2],s.max_run,s.full_bursts);
        assert_eq!(s.max_run,8);assert!(s.full_bursts>0);
        assert_eq!(s.burst_bad,plan::BURST_LINES);assert!(s.burst_first<s.burst_last&&s.burst_last<plan::HOLD);
        assert_eq!(c.full_refused,c.log_dropped.iter().sum::<u32>());assert!(c.held_refused>=4);
        assert_eq!(scheduler::probe_full_stack_scans(),0);assert_eq!(c.feed_refused,0);assert_eq!(crate::health_io::app_stats().4-s.feeds_start,c.feeds);
        s.done=true;
        hprintln!("REFERENCE_PRESSURE_BURST lines=12 bytes=2328 first={} last={} tx_blocked=true held_refused={} full_refused={} valid=true",
            s.burst_first,s.burst_last,c.held_refused,c.full_refused);
        hprintln!("REFERENCE_PRESSURE_RPC command_submitted={} command_ok={} command_unknown={} command_not_submitted={} health_submitted={} health_ok={} health_unknown={} health_not_submitted={} server_requests={} server_ok={} server_stale={} valid=true",
            c.submit[0],c.reply_ok[0],c.reply_unknown[0],c.not_submitted[0],c.submit[1],c.reply_ok[1],c.reply_unknown[1],c.not_submitted[1],c.server_accept,c.server_ok,c.server_stale);
        hprintln!("REFERENCE_PRESSURE_RESULT selector={} ticks=10000 windows=10 sent={} received={} echoes={} stats={} unknown_headers={} bad={} log_attempts={} log_accepted={} log_dropped={} diagnostic={} health_lines={} reliable_records={} rx_bytes={} tx_bytes={} tx_blocks={} feeds={} high_command={} high_reliable=8 high_log=8 max_run=8 full_bursts={} rx_events={} tx_events={} started={} granted={} timed_out={} failed=0 cancelled=0 pending=2 queues=0 copies_zero=true prototype=false normal_watchdog=true valid=true",
            s.selector,s.sent,s.received,s.echoes,s.stats,s.unknown_headers,s.bad,c.log_attempt.iter().sum::<u32>(),c.log_accepted.iter().sum::<u32>(),c.log_dropped.iter().sum::<u32>(),c.d_wire,s.health_lines,c.r_wire,s.injected,s.wire,c.tx_blocks,c.feeds,s.high[0],s.full_bursts,s.rx_events,s.tx_events,w.started,w.granted,w.timed_out);
        hprintln!("PASS MPU case=reference-app result=0");crate::finish(true)
    });
}
