//! Normal grants, real copied RPC payloads, and deferred short-buffer recovery.
use crate::{normal_rpc_cases::{Case,COUNT,GROUPS},normal_abi_cases::ROLES,
    protected_app_config::*,task::{domain::{Domain,Region,F411_DOMAINS},protection as gate,
        diagnostics::{TraceEvent,TraceEventKind},rpc::{RequestId,RpcRequest},scheduler,
        syscall_abi::{self as abi,Reply},user_buffer,wait::Wait}};
use core::cell::RefCell;
use cortex_m::interrupt::{free,Mutex};
use cortex_m_semihosting::hprintln;
static REQUEST:[u8;192]=[0xA5;192];
static RX_REQUEST:[u8;16]=[0x6D;16];
static RESPONSE:[u8;192]=[0x5A;192];
static RX_RESPONSE:[u8;32]=[0xD6;32];
#[derive(Clone,Copy)]
pub struct Call{role:usize,operation:u8,handle:u32,words:[u32;5],frame:usize}
pub enum Match{Error(Case,Option<(usize,u32)>),Call(Call)}
#[derive(Clone,Copy)]
struct Block{frame:usize,pid:usize,transaction:usize,operation:u8,detail:u32,delivered:bool,selected:bool}
const EMPTY:Block=Block{frame:0,pid:0,transaction:0,operation:0,detail:0,delivered:false,selected:false};
struct State{steps:[usize;GROUPS],replies:[Reply;COUNT],targets:[(u32,u32);15],stale_before:u32,
    ids:[u32;3],submitted:u8,accepted:u8,replied:u8,recovered:u8,short_accept:u8,short_wait:u8,duplicate:u8,stale_wait:u8,
    blocks:[Block;4],block_count:usize}
static STATE:Mutex<RefCell<State>>=Mutex::new(RefCell::new(State{steps:[0;GROUPS],replies:[Reply{status:0,value:0};COUNT],
    targets:[(0,0);15],stale_before:0,ids:[0;3],submitted:0,accepted:0,replied:0,recovered:0,short_accept:0,short_wait:0,duplicate:0,stale_wait:0,
    blocks:[EMPTY;4],block_count:0}));
fn word(address:usize,index:usize)->u32{unsafe{((address+index*4)as *const u32).read_unaligned()}}
fn role(pid:usize)->usize{crate::normal_abi_fixture::ids().as_array().iter().position(|p|*p==pid).unwrap()}
fn target_index(c:Case)->usize{
    let preceding=(0..c.group()).map(|g|if Case::for_group(g,0).unwrap().input(){1}else{2}).sum::<usize>();
    preceding+usize::from(c.frame_offset()==Some(136))
}
pub fn before(r:usize,d:Domain,frame:usize,selector:u32,handle:u32,pointer:usize,len:usize)->Option<Match>{
    let operation=(selector&255)as u8;if selector!=0x4358_0100|operation as u32||!(9..=12).contains(&operation){return None;}
    let bytes=match operation{9|12=>20,10=>16,_=>12};
    if len!=bytes||user_buffer::validate(d,gate::flash(),Region{start:frame,size:32},pointer,len,user_buffer::Access::Read,1).is_err(){return None;}
    let mut words=[0;5];for(i,w)in words[..len/4].iter_mut().enumerate(){*w=word(pointer,i);}
    free(|cs|{
        let mut state=STATE.borrow(cs).borrow_mut();
        for group in 0..GROUPS{
            let Some(c)=Case::for_group(group,state.steps[group])else{continue;};
            if c.role()!=r||c.selector()!=selector||c.handle()!=handle{continue;}
            let address=words[c.field()]as usize;
            if c.words(address)!=words||address!=c.address(d.arena.start,d.arena.size,d.guard().start,address,frame){continue;}
            if c.frame_offset().is_some(){assert!(d.writable(address,c.length()));}
            crate::normal_rpc_model::capture();state.stale_before=gate::normal_stale_replies();
            return Some(Match::Error(c,c.frame_offset().map(|_|(target_index(c),address as u32))));
        }
        Some(Match::Call(Call{role:r,operation,handle,words,frame}))
    })
}
pub fn rejected(c:Case,reply:Reply,frame:u32,target:Option<(usize,u32)>){
    assert!(crate::normal_rpc_model::unchanged());
    free(|cs|{let mut s=STATE.borrow(cs).borrow_mut();assert_eq!(gate::normal_stale_replies(),s.stale_before);
        assert_eq!(Case::for_group(c.group(),s.steps[c.group()]),Some(c));s.steps[c.group()]+=1;s.replies[c.index]=reply;
        if let Some((index,address))=target{s.targets[index]=(frame,address);}
    });
}
fn transaction(id:u32)->usize{assert!((1..=3).contains(&id));id as usize-1}
fn request_len(i:usize)->usize{if i==0{192}else{16}}
fn response_len(i:usize)->usize{if i==0{192}else{32}}
fn short(s:&mut State,i:usize,op:u8){let bits=if op==10{&mut s.short_accept}else{&mut s.short_wait};assert_eq!(*bits&(1<<i),0);*bits|=1<<i;}
fn payload(address:usize,header:usize,len:usize,value:u8){
    for offset in header..header+len{assert_eq!(unsafe{((address+offset)as *const u8).read_volatile()},value);}
}
pub fn after(call:Call,reply:Reply){
    free(|cs|{let mut s=STATE.borrow(cs).borrow_mut();
        if s.blocks.iter().any(|b|b.frame==call.frame&&!b.delivered){assert_eq!(reply.status,0);return;}
        let w=call.words;
        match call.operation{
            9=>{assert_eq!(reply.status,0);let i=transaction(reply.value);assert_eq!(w[2],0xA001+i as u32);assert_eq!(w[1]as usize,request_len(i));
                assert!(gate::flash().contains(w[0]as usize,w[1]as usize));payload(w[0]as usize,0,request_len(i),if i==0{0xA5}else{0x6D});
                assert_eq!((call.role,call.handle),if i==0{(0,SREQ.raw())}else if i==1{(3,RREQ.raw())}else{(0,RREQ.raw())});
                assert_eq!(s.submitted&(1<<i),0);s.ids[i]=reply.value;s.submitted|=1<<i;
            },
            10=>{if reply.status==14{assert_eq!(call.handle,SREQ.raw());assert_eq!(reply.value,204);short(&mut s,0,10);return;}
                assert_eq!(reply.status,0);let address=w[0]as usize;let i=transaction(word(address,0));
                assert_eq!(reply.value as usize,request_len(i));assert_eq!(word(address,1),0xA001+i as u32);assert_eq!(word(address,2),reply.value);
                payload(address,12,request_len(i),if i==0{0xA5}else{0x6D});assert_eq!(s.accepted&(1<<i),0);s.accepted|=1<<i;
            },
            11=>{let i=transaction(w[0]);assert_eq!(w[2]as usize,response_len(i));assert!(gate::flash().contains(w[1]as usize,w[2]as usize));
                payload(w[1]as usize,0,response_len(i),if i==0{0x5A}else{0xD6});
                if reply.status==18{assert_eq!(s.duplicate&(1<<i),0);s.duplicate|=1<<i;}else{assert_eq!((reply.status,reply.value),(0,0));assert_eq!(s.replied&(1<<i),0);s.replied|=1<<i;}
            },
            _=>{let i=transaction(w[0]);
                if reply.status==14{assert_eq!(reply.value as usize,response_len(i)+8);short(&mut s,i,12);}
                else if reply.status==18{assert_eq!(s.stale_wait&(1<<i),0);s.stale_wait|=1<<i;}
                else{assert_eq!((reply.status,reply.value),(0,response_len(i)as u32));let address=w[1]as usize;
                    assert_eq!((word(address,0),word(address,1)),(w[0],reply.value));payload(address,8,response_len(i),if i==0{0x5A}else{0xD6});
                    assert_eq!(s.recovered&(1<<i),0);s.recovered|=1<<i;
                }
            },
        }
    });
}
pub fn trace(e:TraceEvent)->bool{
    free(|cs|{let mut s=STATE.borrow(cs).borrow_mut();
        if e.kind==TraceEventKind::TaskBlock{
            let frame=cortex_m::register::psp::read()as usize;let op=(word(frame,0)&255)as u8;
            if !matches!(op,10|12){return false;}
            let r=role(e.pid);let d=F411_DOMAINS[[1,3,4,2,0][r]];assert_eq!(frame&7,0);assert!(d.stack_contains(frame,32));
            let pointer=word(frame,2)as usize;
            let i=if op==10{assert_eq!(r,1);if s.short_accept&2==0{1}else{2}}else{assert_eq!(r,0);transaction(word(pointer,0))};
            assert_eq!(word(pointer,if op==10{1}else{2})as usize,if op==10{12}else{response_len(i)+7});
            let index=s.block_count;assert!(index<4);s.blocks[index]=Block{frame,pid:e.pid,transaction:i,operation:op,detail:(if op==10{request_len(i)+12}else{response_len(i)+8})as u32,delivered:false,selected:false};s.block_count+=1;return true;
        }
        if let Some(index)=s.blocks.iter().position(|b|b.frame!=0&&b.pid==e.pid&&!b.selected){
            let b=s.blocks[index];
            if e.kind==TraceEventKind::TaskUnblock{assert!(!b.delivered);assert_eq!((word(b.frame,0),word(b.frame,1)),(14,b.detail));
                s.blocks[index].delivered=true;short(&mut s,b.transaction,b.operation);return true;
            }
            if e.kind==TraceEventKind::ContextSwitch&&b.delivered{s.blocks[index].selected=true;return true;}
        }false
    })
}
pub fn run_errors(buffer:&mut[u8],r:usize){
    let d=F411_DOMAINS[[1,3,4,2,0][r]];
    for group in 0..GROUPS{let base=Case::for_group(group,0).unwrap();if base.role()!=r{continue;}
        for ordinal in 0..17{let Some(c)=Case::for_group(group,ordinal)else{break;};buffer.fill(0xCC);
            let address=if c.frame_offset().is_some(){0}else{c.address(d.arena.start,d.arena.size,d.guard().start,buffer.as_ptr()as usize,0)};
            let mut request=c.wire(address);
            let reply=if let Some(offset)=c.frame_offset(){let(status,value):(u32,u32);
                unsafe{core::arch::asm!("mov r12, sp","sub r12, r12, {offset}","str r12, [r2, {field}]","svc 1",
                    offset=in(reg)offset,field=in(reg)c.field()*4,inout("r0")c.selector()=>status,inout("r1")c.handle()=>value,
                    in("r2")request.as_mut_ptr(),in("r3")c.request_bytes(),out("r12")_,options(nostack));}Reply{status,value}
            }else{gate::call_versioned(c.selector(),c.handle(),request.as_ptr()as usize,c.request_bytes())};
            assert_eq!((reply.status,reply.value),(c.status(),c.detail()));assert!(buffer.iter().all(|b|*b==0xCC));
        }
    }
}
pub fn client(buffer:&mut[u8],i:usize){
    let(req,rep,data)=if i==0{(SREQ,SREP,&REQUEST[..])}else{(RREQ,RREP,&RX_REQUEST[..])};
    let id=gate::rpc_submit(req,0xA001+i as u32,data,Wait::Poll).unwrap();assert_eq!(id.raw(),i as u32+1);
    buffer.fill(0xCC);let n=response_len(i);let e=gate::rpc_wait_reply(rep,id,&mut buffer[..n+7],Wait::Forever).unwrap_err();
    assert_eq!((e.code as u32,e.detail),(14,n as u32+8));assert!(buffer.iter().all(|b|*b==0xCC));
    let response=gate::rpc_wait_reply(rep,id,&mut buffer[..n+8],Wait::Poll).unwrap();assert_eq!((response.tag,response.len),(id.raw(),n));
    assert!(response.payload(buffer).unwrap().iter().all(|b|*b==if i==0{0x5A}else{0xD6}));assert!(buffer[n+8..].iter().all(|b|*b==0xCC));
    let e=gate::rpc_wait_reply(rep,id,buffer,Wait::Poll).unwrap_err();assert_eq!((e.code as u32,e.detail),(18,0));
}
pub fn server(buffer:&mut[u8],i:usize){
    let(req,rep,data)=if i==0{(SREQ,SREP,&RESPONSE[..])}else{(RREQ,RREP,&RX_RESPONSE[..])};
    buffer.fill(0xCC);let n=request_len(i);let cap=if i==0{n+11}else{12};
    let e=gate::rpc_accept(req,&mut buffer[..cap],Wait::Forever).unwrap_err();assert_eq!((e.code as u32,e.detail),(14,n as u32+12));
    assert!(buffer.iter().all(|b|*b==0xCC));
    let request=gate::rpc_accept(req,&mut buffer[..n+12],Wait::Poll).unwrap();assert_eq!((request.id.raw(),request.opcode,request.len),(i as u32+1,0xA001+i as u32,n));
    assert!(request.payload(buffer).unwrap().iter().all(|b|*b==if i==0{0xA5}else{0x6D}));assert!(buffer[n+12..].iter().all(|b|*b==0xCC));
    gate::rpc_reply(rep,request.id,data).unwrap();let e=gate::rpc_reply(rep,request.id,data).unwrap_err();assert_eq!((e.code as u32,e.detail),(18,0));
}
pub fn assert_done(r:usize){free(|cs|{let s=STATE.borrow(cs).borrow();for g in 0..GROUPS{if Case::for_group(g,0).unwrap().role()==r{assert!(Case::for_group(g,s.steps[g]).is_none());}}});}
pub fn report(){
    assert!(crate::normal_rpc_model::clean());assert_eq!(gate::normal_stale_replies(),3);
    free(|cs|{let s=STATE.borrow(cs).borrow();assert_eq!(s.ids,[1,2,3]);
        for mask in [s.submitted,s.accepted,s.replied,s.recovered,s.short_accept,s.short_wait,s.duplicate,s.stale_wait]{assert_eq!(mask,7);}
        assert_eq!(s.block_count,4);
        for index in 0..COUNT{let c=Case::new(index).unwrap();let reply=s.replies[index];assert_eq!((reply.status,reply.value),(c.status(),c.detail()));
            hprintln!("NORMAL_RPC_ERROR index={} group={} role={} operation={} kind={} bytes={} status={} detail={} unchanged=true calls_unchanged=true",index,c.group(),ROLES[c.role()],c.operation(),c.name(),c.length(),reply.status,reply.value);
            if c.frame_offset().is_some(){let(frame,address)=s.targets[target_index(c)];let relative=if c.frame_offset()==Some(8){24}else{-104};assert_ne!(frame,0);assert_eq!(address as i64-frame as i64,relative);
                hprintln!("NORMAL_RPC_TARGET index={} frame={} address={} relative={} bytes={} valid=true",index,frame,address,relative,c.length());}
        }
        for(i,b)in s.blocks.iter().enumerate(){assert!(b.delivered&&b.selected);hprintln!("NORMAL_RPC_BLOCK index={} pid={} transaction={} operation={} frame={} status=14 detail={} delivered=true selected=true",i,b.pid,b.transaction,b.operation,b.frame,b.detail);}
        for i in 0..3{hprintln!("NORMAL_RPC_RECOVERY transaction={} id={} opcode={} request={} response={} short_accept=1 short_wait=1 duplicate_reply=1 stale_wait=1 valid=true",i,s.ids[i],0xA001+i,request_len(i),response_len(i));}
    });
    hprintln!("NORMAL_RPC_SUMMARY errors=141 bad_address=100 invalid_argument=31 short=10 targets=15 transactions=3 blocked=4 added_failed=4 stale_replies=3 pending=0 valid=true");
}
