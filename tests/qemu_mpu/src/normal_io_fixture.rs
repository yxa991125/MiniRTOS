//! Normal UART/log authority, exact copied bytes, and real deferred raw output.
use crate::{normal_io_cases::{Case,COUNT,GROUPS},normal_abi_cases::ROLES,protected_app_config::*,uart_io,
    task::{domain::{Domain,Region,F411_DOMAINS},diagnostics::{TraceEvent,TraceEventKind},protection as gate,
        syscall_abi::Reply,user_buffer,wait::Wait,message::ChannelStats}};
use core::cell::RefCell;
use cortex_m::interrupt::{free,Mutex};
use cortex_m_semihosting::hprintln;
static APP_TX:[u8;512]=[0x5A;512];
static CNC_TX:[u8;192]=[0x6B;192];
static COMMAND_LOG:[u8;512]=[0xA5;512];
static SMALL_LOG:[u8;3]=[0xB6;3];
static HEALTH_LOG:[u8;512]=[0xC7;512];
static RX_LOG:[u8;512]=[0xD8;512];
static SENDER_LOG:[u8;512]=[0xE9;512];
#[derive(Clone,Copy)]
pub struct Call{role:usize,op:u8,handle:u32,address:usize,len:usize,frame:usize,stats:ChannelStats}
pub enum Match{Error(Case,Option<(usize,u32)>),Call(Call)}
#[derive(Clone,Copy)]
struct Block{frame:usize,address:usize,drain:usize,value:u32,delivered:bool,selected:bool}
const EMPTY:Block=Block{frame:0,address:0,drain:0,value:0,delivered:false,selected:false};
struct State{steps:[usize;GROUPS],replies:[Reply;COUNT],targets:[(u32,u32);12],reads:[u32;2],writes:[u32;2],
    submitted:[u32;5],dropped:[u32;5],drains:usize,bytes:usize,blocks:[Block;5],block_count:usize}
static STATE:Mutex<RefCell<State>>=Mutex::new(RefCell::new(State{steps:[0;GROUPS],replies:[Reply{status:0,value:0};COUNT],
    targets:[(0,0);12],reads:[0;2],writes:[0;2],submitted:[0;5],dropped:[0;5],drains:0,bytes:0,blocks:[EMPTY;5],block_count:0}));
fn word(address:usize,index:usize)->u32{unsafe{((address+index*4)as *const u32).read_unaligned()}}
fn stats()->ChannelStats{gate::queue_counts();crate::normal_message_model::log_stats()}
fn target_index(c:Case)->usize{(0..c.group()).map(|g|if Case::for_group(g,0).unwrap().input(){1}else{2}).sum::<usize>()+usize::from(c.frame_offset()==Some(136))}
pub fn prepare(){uart_io::receive(&[0x31;64]);uart_io::receive_control(&[0x42;64]);}
pub fn before(r:usize,d:Domain,frame:usize,selector:u32,handle:u32,pointer:usize,len:usize)->Option<Match>{
    let op=(selector&255)as u8;if selector!=(0x4358_0100|op as u32)||!matches!(op,13|14|19|20){return None;}
    let size=if op==19{8}else{16};
    if len!=size||user_buffer::validate(d,gate::flash(),Region{start:frame,size:32},pointer,len,user_buffer::Access::Read,1).is_err(){return None;}
    let mut words=[0;4];for(i,w)in words[..len/4].iter_mut().enumerate(){*w=word(pointer,i);}
    free(|cs|{let s=STATE.borrow(cs).borrow();for group in 0..GROUPS{let Some(c)=Case::for_group(group,s.steps[group])else{continue;};
        if c.role()!=r||c.selector()!=selector||c.handle()!=handle{continue;}
        let address=words[0]as usize;
        if words!=c.words(address)||address!=c.address(d.arena.start,d.arena.size,d.guard().start,address,frame){continue;}
        if c.frame_offset().is_some(){assert!(d.writable(address,c.length()));}
        return Some(Match::Error(c,c.frame_offset().map(|_|(target_index(c),address as u32))));
    }None}).or_else(||Some(Match::Call(Call{role:r,op,handle,address:words[0]as usize,len:words[1]as usize,frame,stats:stats()})))
}
pub fn rejected(c:Case,reply:Reply,frame:u32,target:Option<(usize,u32)>){free(|cs|{
    let mut s=STATE.borrow(cs).borrow_mut();assert_eq!(Case::for_group(c.group(),s.steps[c.group()]),Some(c));s.steps[c.group()]+=1;s.replies[c.index]=reply;
    if let Some((index,address))=target{s.targets[index]=(frame,address);}
});}
fn check_bytes(address:usize,len:usize,value:u8){for i in 0..len{assert_eq!(unsafe{((address+i)as *const u8).read_volatile()},value);}}
fn drain_len(index:usize)->usize{match index{0|8|10|12=>512,1|9|11|13=>0,2..=7=>3,_=>panic!("unexpected raw log record")}}
fn drain_byte(index:usize)->u8{match index{0=>0xA5,2..=7=>0xB6,8=>0xC7,10=>0xD8,12=>0xE9,_=>0}}
fn drained(s:&mut State,address:usize,value:u32){let i=s.drains;let len=drain_len(i);assert_eq!(value as usize,len);check_bytes(address,len,drain_byte(i));s.drains+=1;s.bytes+=len;}
pub fn after(call:Call,reply:Reply){
    let next=stats();free(|cs|{let mut s=STATE.borrow(cs).borrow_mut();
        if s.blocks.iter().any(|b|b.frame==call.frame&&!b.delivered){assert_eq!(reply.status,0);return;}
        match call.op{
            13=>{let port=usize::from(call.role==4);assert_eq!(call.handle,if port==0{APP.raw()}else{CNC.raw()});assert!(s.reads[port]<2);
                if s.reads[port]==0{assert_eq!((reply.status,reply.value),(0,64));assert_eq!(call.address&3,1);check_bytes(call.address,64,if port==0{0x31}else{0x42});}
                else{assert_eq!((reply.status,reply.value),(8,0));}s.reads[port]+=1;
            },
            14=>{let port=usize::from(call.role==4);assert_eq!(call.handle,if port==0{APP.raw()}else{CNC.raw()});assert!(s.writes[port]<2);
                assert_eq!((reply.status,reply.value),(0,call.len as u32));assert_eq!(call.len,if s.writes[port]==0{if port==0{512}else{192}}else{0});
                if call.len>0{assert!(gate::flash().contains(call.address,call.len));check_bytes(call.address,call.len,if port==0{0x5A}else{0x6B});}else{assert_eq!(call.address,0);}s.writes[port]+=1;
            },
            19=>{assert_eq!(reply.status,0);assert!(reply.value<=1);
                if reply.value==1{assert_eq!(next.sent,call.stats.sent+1);assert_eq!(next.dropped,call.stats.dropped);assert!(next.received==call.stats.received||next.received==call.stats.received+1);s.submitted[call.role]+=1;}
                else{let mut expected=call.stats;expected.dropped+=1;assert_eq!(next,expected);assert_eq!(next.queued,8);s.dropped[call.role]+=1;}
            },
            _=>{assert_eq!(reply.status,0);drained(&mut s,call.address,reply.value);},
        }
    });
}
pub fn trace(e:TraceEvent)->bool{
    if e.pid!=crate::normal_abi_fixture::ids().tx(){return false;}
    free(|cs|{let mut s=STATE.borrow(cs).borrow_mut();
        if e.kind==TraceEventKind::TaskBlock{let frame=cortex_m::register::psp::read()as usize;
            if word(frame,0)!=0x4358_0114{return false;}assert_eq!(word(frame,1),LOG.raw());let pointer=word(frame,2)as usize;let address=word(pointer,0)as usize;
            assert_eq!(word(pointer,1),512);let d=F411_DOMAINS[4];assert_eq!(frame&7,0);assert!(d.stack_contains(frame,32));assert!(d.writable(address,512));
            let i=s.block_count;assert!(i<5);let drain=s.drains;s.blocks[i]=Block{frame,address,drain,value:0,delivered:false,selected:false};s.block_count+=1;return true;
        }
        if let Some(i)=s.blocks.iter().position(|b|b.frame!=0&&!b.selected){let b=s.blocks[i];
            if e.kind==TraceEventKind::TaskUnblock{assert!(!b.delivered);let value=word(b.frame,1);assert_eq!(word(b.frame,0),0);assert_eq!(s.drains,b.drain);
                drained(&mut s,b.address,value);s.blocks[i].value=value;s.blocks[i].delivered=true;return true;
            }
            if e.kind==TraceEventKind::ContextSwitch&&b.delivered{s.blocks[i].selected=true;return true;}
        }false
    })
}
pub fn errors(buffer:&mut[u8],role:usize){let d=F411_DOMAINS[[1,3,4,2,0][role]];
    for group in 0..GROUPS{if Case::for_group(group,0).unwrap().role()!=role{continue;}
        for ordinal in 0..17{let Some(c)=Case::for_group(group,ordinal)else{break;};buffer.fill(0xCC);
            let address=if c.frame_offset().is_some(){0}else{c.address(d.arena.start,d.arena.size,d.guard().start,buffer.as_ptr()as usize,0)};let mut request=c.wire(address);
            let reply=if let Some(offset)=c.frame_offset(){let(status,value):(u32,u32);unsafe{core::arch::asm!("mov r12, sp","sub r12, r12, {offset}","str r12, [r2]","svc 1",offset=in(reg)offset,inout("r0")c.selector()=>status,inout("r1")c.handle()=>value,in("r2")request.as_mut_ptr(),in("r3")c.request_bytes(),out("r12")_,options(nostack));}Reply{status,value}}
                else{gate::call_versioned(c.selector(),c.handle(),request.as_ptr()as usize,c.request_bytes())};
            assert_eq!((reply.status,reply.value),(c.status(),c.detail()));assert!(buffer.iter().all(|b|*b==0xCC));
        }
    }
}
fn read(buffer:&mut[u8],handle:crate::task::service_policy::Handle,value:u8){buffer.fill(0xCC);
    assert_eq!(gate::uart_read(handle,&mut buffer[1..65],Wait::Poll),Ok(64));assert_eq!(buffer[0],0xCC);assert!(buffer[1..65].iter().all(|b|*b==value));assert!(buffer[65..].iter().all(|b|*b==0xCC));
    buffer.fill(0xCC);let e=gate::uart_read(handle,&mut buffer[1..65],Wait::Poll).unwrap_err();assert_eq!((e.code as u32,e.detail),(8,0));assert!(buffer.iter().all(|b|*b==0xCC));
}
pub fn command(){assert!(gate::log_submit(LOG,&COMMAND_LOG).unwrap());assert!(gate::log_submit(LOG,&[]).unwrap());for _ in 0..6{assert!(gate::log_submit(LOG,&SMALL_LOG).unwrap());}assert!(!gate::log_submit(LOG,&COMMAND_LOG).unwrap());}
pub fn rx(buffer:&mut[u8]){read(buffer,APP,0x31);assert!(!gate::log_submit(LOG,&RX_LOG).unwrap());}
pub fn rx_later(){assert!(gate::log_submit(LOG,&RX_LOG).unwrap());assert!(gate::log_submit(LOG,&[]).unwrap());}
pub fn health(){assert!(gate::log_submit(LOG,&HEALTH_LOG).unwrap());assert!(gate::log_submit(LOG,&[]).unwrap());}
pub fn sender(buffer:&mut[u8]){read(buffer,CNC,0x42);assert_eq!(gate::uart_write(CNC,&CNC_TX,Wait::Poll),Ok(192));assert_eq!(gate::uart_write(CNC,&[],Wait::Poll),Ok(0));assert!(gate::log_submit(LOG,&SENDER_LOG).unwrap());assert!(gate::log_submit(LOG,&[]).unwrap());}
pub fn tx(buffer:&mut[u8]){
    assert_eq!(gate::uart_write(APP,&APP_TX,Wait::Forever),Ok(512));assert_eq!(gate::uart_write(APP,&[],Wait::Forever),Ok(0));
    for i in 0..14{buffer.fill(0xCC);let len=drain_len(i);
        let(offset,capacity)=if i==1{(0,0)}else if (2..=7).contains(&i){(1,3)}else{(0,512)};
        let n=gate::log_drain(LOG,&mut buffer[offset..offset+capacity],if i<8{Wait::Poll}else{Wait::Forever}).unwrap();assert_eq!(n,len);
        assert!(buffer[..offset].iter().all(|b|*b==0xCC));assert!(buffer[offset..offset+len].iter().all(|b|*b==drain_byte(i)));assert!(buffer[offset+len..].iter().all(|b|*b==0xCC));
    }
}
pub fn assert_done(role:usize){free(|cs|{let s=STATE.borrow(cs).borrow();for g in 0..GROUPS{if Case::for_group(g,0).unwrap().role()==role{assert!(Case::for_group(g,s.steps[g]).is_none());}}});}
pub fn report(){
    let log=stats();assert_eq!((log.queued,log.high_water,log.sent,log.received,log.dropped,log.saturated),(0,8,14,14,2,false));assert_eq!(uart_io::normal_calls(),[2;4]);
    for(port,len,value)in [(uart_io::UartRole::AppUart,512,0x5A),(uart_io::UartRole::CncUart,192,0x6B)]{for _ in 0..len{assert_eq!(uart_io::normal_pop(port),Some(value));}assert_eq!(uart_io::normal_pop(port),None);let p=uart_io::kernel::stats(port);assert_eq!((p.rx_bytes,p.rx_pending,p.tx_bytes,p.tx_pending),(64,0,len,0));}
    free(|cs|{let s=STATE.borrow(cs).borrow();assert_eq!((s.reads,s.writes),([2;2],[2;2]));assert_eq!(s.submitted,[8,2,0,2,2]);assert_eq!(s.dropped,[1,1,0,0,0]);assert_eq!((s.drains,s.bytes,s.block_count),(14,2066,5));
        for index in 0..COUNT{let c=Case::new(index).unwrap();let r=s.replies[index];assert_eq!((r.status,r.value),(c.status(),c.detail()));hprintln!("NORMAL_IO_ERROR index={} group={} role={} operation={} kind={} bytes={} status={} detail={} unchanged=true",index,c.group(),ROLES[c.role()],c.operation(),c.name(),c.length(),r.status,r.value);
            if c.frame_offset().is_some(){let(frame,address)=s.targets[target_index(c)];let delta=if c.frame_offset()==Some(8){24}else{-104};assert_ne!(frame,0);assert_eq!(address as i64-frame as i64,delta);hprintln!("NORMAL_IO_TARGET index={} frame={} address={} relative={} bytes={} valid=true",index,frame,address,delta,c.length());}
        }
        for(i,b)in s.blocks.iter().enumerate(){assert!(b.delivered&&b.selected);hprintln!("NORMAL_IO_BLOCK index={} drain={} frame={} address={} status=0 value={} delivered=true selected=true",i,b.drain,b.frame,b.address,b.value);}
    });
    hprintln!("NORMAL_IO_SUMMARY errors=123 bad_address=94 invalid_argument=21 denied=6 short=2 targets=12 read_calls=4 write_calls=4 app_rx=64 cnc_rx=64 app_tx=512 cnc_tx=192 records=14 bytes=2066 dropped=2 high_water=8 blocked=5 pending=0 valid=true");
}
