//! Read-only checks of concrete SVC frame targets, never a new service.
use crate::task::{domain::{Region,TaskPrivilege},protection as gate,scheduler,
    diagnostics::TraceCounters,syscall_abi::Operation,wait::WaitStats,user_buffer};
use core::cell::RefCell;
use cortex_m::interrupt::{free,Mutex};
use cortex_m_semihosting::hprintln;

#[derive(Clone,Copy)]
struct Target {frame:u32,address:u32,bytes:u32,exc:u32,hardware:u32,padding:u32}
static TARGETS:Mutex<RefCell<[Option<Target>;2]>>=Mutex::new(RefCell::new([None;2]));
static LEGACY:Mutex<RefCell<Option<(usize,Target)>>>=Mutex::new(RefCell::new(None));
pub struct Observed {index:usize,target:Target,wait:WaitStats,pending:usize,trace:TraceCounters,pendsv:u32,
    data:[u8;64],io:[u32;4]}
fn word(address:usize,index:usize)->u32 {unsafe {((address as *const u8).add(index*4) as *const u32).read_unaligned()}}
fn pendsv()->u32 {(unsafe {(0xE000_ED04 as *const u32).read_volatile()}) & (1<<28)}
fn io()->[u32;4] {let s=crate::uart_io::app_stats();[s.rx_pending as u32,s.tx_pending as u32,s.rx_bytes,s.tx_bytes]}
fn data(address:usize,bytes:usize)->[u8;64] {
    assert!(bytes<=64);let mut out=[0;64];
    for (i,b) in out[..bytes].iter_mut().enumerate(){*b=unsafe{((address+i) as *const u8).read_volatile()};}
    out
}
fn legacy(index:usize,domain:crate::task::domain::Domain,frame:usize,exc:u32,hardware:usize,padding:usize,address:u32,bytes:u32)->Observed {
    let total=hardware+padding;
    let expected=if index==2 {frame+total-8}else{frame+total-40};
    if address as usize!=expected {
        hprintln!("LEGACY_FRAME_OBSERVATION index={} frame={} address={} expected={} bytes={} hardware={} padding={} matched=false",
            index,frame,address,expected,bytes,hardware,padding);
    }
    assert_eq!(address as usize,expected,"legacy SVC target is not the actual frame span");
    assert!(domain.writable(address as usize,bytes as usize));
    let live=Region{start:frame,size:total};let target=Region{start:address as usize,size:bytes as usize};
    if index==2 {assert!(live.contains(target.start,target.size));}
    else {
        assert_eq!((hardware,padding),(32,0));
        assert!(target.end().unwrap()<=frame && !live.overlaps(target));
        assert!(Region{start:frame-user_buffer::PENDSV_SOFTWARE_BYTES,size:user_buffer::PENDSV_SOFTWARE_BYTES}.contains(target.start,target.size));
        assert!(Region{start:frame-40,size:40}.contains(target.start,target.size));
    }
    assert!(user_buffer::validate(domain,gate::flash(),live,target.start,target.size,
        if index==2{user_buffer::Access::Read}else{user_buffer::Access::Write},1).is_err());
    let (wait,pending)=gate::probe_wait_snapshot();
    Observed {index,target:Target{frame:frame as u32,address,bytes,exc,hardware:hardware as u32,padding:padding as u32},
        wait,pending,trace:scheduler::trace_counters(),pendsv:pendsv(),data:data(address as usize,bytes as usize),io:io()}
}
pub fn before(sp:*mut u32,exc:u32)->Option<Observed> {
    if scheduler::current_pid()!=Some(1){return None;}
    let frame=sp as usize;
    let Some(TaskPrivilege::Protected(domain))=scheduler::current_privilege() else{return None;};
    assert_eq!(exc,if domain.allows_fpu(){0xFFFF_FFED}else{0xFFFF_FFFD});
    let hardware=if exc&0x10==0 {104}else{32};
    assert_eq!(frame&7,0);assert!(domain.stack_contains(frame,hardware));
    let padding=if word(frame,7)&(1<<9)!=0 {4}else{0};let total=hardware+padding;
    assert!(domain.stack_contains(frame,total));
    let selector=word(frame,0);
    if selector==Operation::ProbeScalar.selector() && word(frame,1)==0 && word(frame,3)==4 {
        let address=word(frame,2);
        if address as usize==frame+total-8 || address==0xFFFF_FFF8 {
            return Some(legacy(2,domain,frame,exc,hardware,padding,address,4));
        }
    }
    if selector==Operation::UartRead.selector() && word(frame,1)==0xC001_0300 && word(frame,3)==16 {
        let request=word(frame,2) as usize;
        if user_buffer::validate(domain,gate::flash(),Region{start:frame,size:total},request,16,user_buffer::Access::Read,1).is_ok() {
            let address=word(request,0);
            if word(request,1)==1 && (address as usize==frame+total-40 || address==0xFFFF_FF90) {
                assert_eq!((word(request,2),word(request,3)),(0,0));
                return Some(legacy(3,domain,frame,exc,hardware,padding,address,1));
            }
        }
    }
    let send=selector==Operation::QueueSend.selector();
    if !send && selector!=Operation::QueueReceive.selector(){return None;}
    if word(frame,1)!=0xC001_020A{return None;}
    let len=if send {20}else{16};if word(frame,3)!=len as u32{return None;}
    let request=word(frame,2) as usize;
    if user_buffer::validate(domain,gate::flash(),Region {start:frame,size:total},request,len,user_buffer::Access::Read,1).is_err(){return None;}
    let address=word(request,0);let bytes=word(request,1);
    let is_target=if send {word(request,2)==702}else{bytes==200 && address as usize==frame+total-8};
    if !is_target{return None;}
    assert_eq!(address as usize,frame+total-8);assert_eq!(bytes,if send {4}else{200});
    assert!(domain.writable(address as usize,bytes as usize));
    let wait=if send {3}else{2};assert_eq!((word(request,wait),word(request,wait+1)),(0,0));
    let (stats,pending)=gate::probe_wait_snapshot();
    Some(Observed {index:usize::from(send),target:Target {frame:frame as u32,address,bytes,exc,hardware:hardware as u32,padding:padding as u32},
        wait:stats,pending,trace:scheduler::trace_counters(),pendsv:pendsv(),data:[0;64],io:io()})
}
pub fn after(observed:Option<Observed>,sp:*mut u32) {
    let Some(o)=observed else{return;};assert_eq!(sp as u32,o.target.frame);
    assert_eq!((word(sp as usize,0),word(sp as usize,1)),(7,0));
    assert_eq!(gate::probe_wait_snapshot(),(o.wait,o.pending));
    assert_eq!(scheduler::trace_counters(),o.trace);assert_eq!(pendsv(),o.pendsv);
    if o.index<2 {
        free(|cs|{let mut rows=TARGETS.borrow(cs).borrow_mut();assert!(rows[o.index].is_none());rows[o.index]=Some(o.target);});
    } else {
        assert_eq!(data(o.target.address as usize,o.target.bytes as usize),o.data);assert_eq!(io(),o.io);
        free(|cs| {let mut row=LEGACY.borrow(cs).borrow_mut();assert!(row.is_none());*row=Some((o.index,o.target));});
    }
}
pub fn emit() {
    free(|cs| {
        #[cfg(not(cortexos_case="uart"))]
        {
        let rows=TARGETS.borrow(cs).borrow();
        for (index,row) in rows.iter().enumerate() {
            let row=row.expect("missing actual probe frame target");
            hprintln!("PROBE_FRAME_TARGET index={} operation={} frame={} address={} bytes={} exc_return={} hardware={} padding={} status=7 detail=0 unchanged=true",
                index,if index==0 {7}else{6},row.frame,row.address,row.bytes,row.exc,row.hardware,row.padding);
        }
        }
        let (index,row)=LEGACY.borrow(cs).borrow().expect("missing actual legacy frame target");
        assert_eq!(index,if crate::task::probe::CASE=="uart" {3}else{2});
        hprintln!("LEGACY_FRAME_TARGET index={} operation={} frame={} address={} bytes={} exc_return={} hardware={} padding={} status=7 detail=0 data_unchanged=true state_unchanged=true",
            index,if index==2 {240}else{13},row.frame,row.address,row.bytes,row.exc,row.hardware,row.padding);
    });
}
