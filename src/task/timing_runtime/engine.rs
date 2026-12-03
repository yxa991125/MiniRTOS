//! Trusted, per-context observers. No aggregate mutable borrow, callback or lock.
use core::cell::UnsafeCell;
use super::{timing_state::*,timing_window::*,domain::{Domain,F411_DOMAINS}};
use super::clock::{self as timing_clock,Endpoint};

#[repr(transparent)]
struct Bank<T>(UnsafeCell<T>);
// Only the protocol below accesses a bank: READY under the kernel mask,
// SVC in SVC0, each mask bank in its non-reentrant execution context.
unsafe impl<T:Send> Sync for Bank<T>{}
#[used] #[unsafe(no_mangle)] static CORTEXOS_TIMING_SVC:Bank<SvcBank>=Bank(UnsafeCell::new(SvcBank::new()));
#[cfg(any(not(feature="reference-mask"), feature="queue-cost"))]
const DOMAINS:[Domain;5]=F411_DOMAINS;
#[cfg(all(feature="reference-mask",not(feature="queue-cost")))]
const DOMAINS:[Domain;4]=[F411_DOMAINS[1],F411_DOMAINS[2],F411_DOMAINS[3],F411_DOMAINS[4]];
#[cfg(feature="lse-reference")]
const _: ()=assert!(APP_TASKS==DOMAINS.len());
#[cfg(feature="lse-reference")]
pub(super) fn lse_failed(){CORTEXOS_TIMING_WINDOW.fail();}
#[used] #[unsafe(no_mangle)] static CORTEXOS_TIMING_MASK:[Bank<MaskBank>;MASK_CONTEXTS]=[const{Bank(UnsafeCell::new(MaskBank::new()))};MASK_CONTEXTS];
#[used] #[unsafe(no_mangle)] static CORTEXOS_TIMING_READY:Bank<ReadyBank>=Bank(UnsafeCell::new(ReadyBank::new()));
#[used] #[unsafe(no_mangle)] static CORTEXOS_TIMING_WINDOW:WindowStorage<{MASK_CONTEXTS+1}>=WindowStorage::new();
#[cfg(feature="svc-envelope")]
#[used] #[unsafe(no_mangle)]
static CORTEXOS_TIMING_SPAN:Bank<super::envelope_state::Envelope>=
    Bank(UnsafeCell::new(super::envelope_state::Envelope::new()));
#[cfg(feature="svc-envelope")]
#[used] #[unsafe(no_mangle)]
static CORTEXOS_TIMING_SPAN_WITNESS:Bank<super::envelope_state::Witness>=
    Bank(UnsafeCell::new(super::envelope_state::Witness::new()));
#[cfg(feature="svc-envelope")]
#[used] #[unsafe(no_mangle)]
static CORTEXOS_TIMING_SVC_DEFERRED:Bank<super::envelope_state::Deferred>=
    Bank(UnsafeCell::new(super::envelope_state::Deferred::new()));
#[cfg(feature="svc-envelope")]
pub const DEFERRED_PHASE_OFFSET:usize=PHASE_OFFSET;
#[cfg(feature="svc-envelope")]
pub fn envelope_phase()->u32 { CORTEXOS_TIMING_WINDOW.phase() }
/// Called from masked HealthRead; SysTick cannot change the window. IRQ failure
/// flags are sampled last and checked again at frozen readout.
#[cfg(feature="lse-reference")]
#[inline(never)]
pub fn window_observation(configuration_ok: bool) -> [u32; 8] {
    if !configuration_ok { timing_clock::fail(); }
    let stamp = timing_clock::capture(Endpoint::Start);
    let now = stamp.as_ref().map_or(0, |s| s.micros);
    let deadline = CORTEXOS_TIMING_WINDOW.end();
    let raw_phase = CORTEXOS_TIMING_WINDOW.phase();
    let lse_failed = super::lse::is_failed();
    let phase = if raw_phase == FROZEN && !lse_failed && !super::lse::is_frozen() { DRAIN } else { raw_phase };
    let invalid = CORTEXOS_TIMING_WINDOW.failed() || lse_failed;
    [1, phase, u32::from(invalid),
        u32::from(configuration_ok && stamp.is_ok()), now as u32, (now >> 32) as u32,
        deadline as u32, (deadline >> 32) as u32]
}
#[cfg(feature="svc-envelope")]
#[unsafe(naked)]
#[unsafe(no_mangle)]
pub extern "C" fn __cortexos_svc_handler_report(_cycles:u32,_outcome:u32) {
    // The reference policy does not allow the tick/window owner to preempt SVC.
    // Pass only the existing packed word; other mask-bank fields are untouched.
    core::arch::naked_asm!(
        "ldr r2, ={window}","ldr r3, ={mask}+{word}","b {publish}",
        window=sym CORTEXOS_TIMING_WINDOW,mask=sym CORTEXOS_TIMING_MASK,
        word=const core::mem::size_of::<Bank<MaskBank>>()+HANDLER_CYCLES_OFFSET,
        publish=sym svc_handler_publish,
    );
}
#[cfg(feature="svc-envelope")]
const _:()=assert!(cfg!(target_endian="little")&&core::mem::size_of::<Bank<MaskBank>>()==112);
#[cfg(feature="svc-envelope")]
#[unsafe(naked)]
unsafe extern "C" fn svc_handler_publish(_cycles:u32,_outcome:u32,_window:*const Window,_word:*mut u32) {
    // SVC is the only word writer. Aligned halfword stores preserve the other
    // outcome's maximum; the window owner cannot freeze until SVC returns.
    core::arch::naked_asm!(
        "ldrb.w r12, [r2, #{phase}]","dmb","cmp r12, #{capture}","bne 9f",
        "cmp r1, #2","bhi 8f",
        "cbz r0, 8f","movw r12, #65535","cmp r0, r12","bhs 8f",
        "cmp r1, #2","it eq","addeq r3, #2",
        "ldrh.w r12, [r3]","cmp r0, r12","it hi","strhhi r0, [r3]",
        "9:","bx lr",
        "8:","ldrb.w r12, [r2, #{phase}]","dmb","cmp r12, #{frozen}","beq 9b",
        "movs r0, #1","dmb","strb r0, [r2, #{invalid}]","bx lr",
        phase=const PHASE_OFFSET,invalid=const INVALID_OFFSET,capture=const CAPTURE,frozen=const FROZEN,
    );
}
#[cfg(all(feature="svc-envelope",feature="test-io"))]
pub fn test_svc_handler_maxima()->(u32,u32) {
    unsafe{(&*CORTEXOS_TIMING_MASK[1].0.get()).handler_cycle_maxima()}
}
#[cfg(all(feature="svc-envelope",feature="test-io"))]
pub fn test_svc_handler_publication()->u32 {
    #[repr(C)]
    struct Guarded {before:u32,word:u32,after:u32}
    let mut cases=0;
    for phase in [OFF,BUILDING,CAPTURE,DRAIN,FROZEN] {
        for (low,high) in [(0,0),(1,65534),(32768,32767),(65534,65534)] {
            for outcome in [0,1,2,3,u32::MAX] {
                for cycles in [0,1,2,63,64,65,127,128,255,256,257,32767,32768,
                    65533,65534,65535,65536,0x7fff_ffff,0x8000_0000,u32::MAX] {
                    let w=Window::new();
                    if phase!=OFF {assert!(w.begin(0,10));}
                    if matches!(phase,CAPTURE|DRAIN|FROZEN) {assert!(w.runtime());}
                    if phase==DRAIN {assert!(w.claim(6));w.service(10,0,0,true);}
                    if phase==FROZEN {w.service(10,0,0,true);}
                    assert_eq!(w.phase(),phase);
                    let mut expected=MaskBank::new();
                    if low!=0 {expected.record_handler(low,0).unwrap();}
                    if high!=0 {expected.record_handler(high,2).unwrap();}
                    let invalid=phase==CAPTURE&&expected.record_handler(cycles,outcome).is_err();
                    let mut guarded=Guarded{before:0x1357_9bdf,word:(high<<16)|low,after:0x2468_ace0};
                    unsafe{svc_handler_publish(cycles,outcome,&w,&mut guarded.word)};
                    let (a,b)=expected.handler_cycle_maxima();
                    assert_eq!(guarded.word,a|(b<<16));
                    assert_eq!((guarded.before,guarded.after),(0x1357_9bdf,0x2468_ace0));
                    assert_eq!(w.failed(),invalid);
                    assert_eq!(w.phase(),phase);
                    assert_eq!(w.owner(6),phase==DRAIN);
                    cases+=1;
                }
            }
        }
    }
    cases
}
#[cfg(all(feature="svc-envelope",feature="test-io"))]
pub fn test_envelope_word()->u32 {
    unsafe{(&*CORTEXOS_TIMING_SPAN.0.get()).raw()}
}
#[cfg(feature="svc-envelope")]
pub fn envelope_start(arena:usize,switches:u32)->bool {
    if CORTEXOS_TIMING_WINDOW.phase()!=CAPTURE{return false}
    let Some(slot)=envelope_slot(arena) else{return false};
    let b=unsafe{&mut *CORTEXOS_TIMING_SPAN.0.get()};
    if b.start(slot){
        let page=deferred_page(slot);
        let armed=unsafe{(&mut *CORTEXOS_TIMING_SVC_DEFERRED.0.get()).start(page)};
        if !armed {envelope_fail();return false}
        unsafe{(&mut *CORTEXOS_TIMING_SPAN_WITNESS.0.get()).start(slot,switches)}
    }else{CORTEXOS_TIMING_WINDOW.fail();false}
}
#[cfg(feature="svc-envelope")]
pub fn envelope_blocked(arena:usize) {
    if !matches!(CORTEXOS_TIMING_WINDOW.phase(),CAPTURE|DRAIN){return}
    if let Some(slot)=envelope_slot(arena) {
        unsafe{(&mut *CORTEXOS_TIMING_SPAN.0.get()).blocked(slot)};
        let page=deferred_page(slot);
        unsafe{(&mut *CORTEXOS_TIMING_SVC_DEFERRED.0.get()).blocked(page)};
    }
}
#[cfg(feature="svc-envelope")]
pub fn envelope_finish(arena:usize,cycles:u32,ticks:u32,switches:u32)->bool {
    if !matches!(CORTEXOS_TIMING_WINDOW.phase(),CAPTURE|DRAIN){return false}
    let Some(slot)=envelope_slot(arena) else{return false};
    let b=unsafe{&mut *CORTEXOS_TIMING_SPAN.0.get()};
    let ok=b.finish(slot,cycles,ticks);
    let page=deferred_page(slot);
    let paired=unsafe{(&mut *CORTEXOS_TIMING_SVC_DEFERRED.0.get()).finish(page,cycles)};
    if !paired {envelope_fail();return false}
    if ok {
        if !unsafe{(&mut *CORTEXOS_TIMING_SPAN_WITNESS.0.get()).record(slot,cycles,ticks,switches)} {
            envelope_fail();return false
        }
    }
    if !ok{CORTEXOS_TIMING_WINDOW.fail()} ok
}
#[cfg(feature="svc-envelope")]
pub fn envelope_fail() {
    if CORTEXOS_TIMING_WINDOW.phase()==FROZEN{return}
    unsafe{(&mut *CORTEXOS_TIMING_SPAN.0.get()).fail()};
    CORTEXOS_TIMING_WINDOW.fail();
}
#[cfg(all(feature="svc-envelope",feature="test-io"))]
pub fn envelope_witness()->super::envelope_state::MaximumWitness {
    unsafe{(&*CORTEXOS_TIMING_SPAN_WITNESS.0.get()).maximum()}
}
#[cfg(all(feature="svc-envelope",feature="test-io"))]
pub fn envelope_zero_switch_witness()->super::envelope_state::ZeroSwitchWitness {
    unsafe{(&*CORTEXOS_TIMING_SPAN_WITNESS.0.get()).zero_switch()}
}
#[cfg(all(feature="svc-envelope",feature="test-io"))]
pub fn deferred_maximum()->u32 {
    unsafe{(&*CORTEXOS_TIMING_SVC_DEFERRED.0.get()).maximum()}
}
#[cfg(all(feature="svc-envelope",feature="test-io"))]
pub fn deferred_words()->[u32;9] {
    unsafe{(&*CORTEXOS_TIMING_SVC_DEFERRED.0.get()).words()}
}
/// # Safety
/// Caller has checked unprivileged Thread context. Selectors/pointers remain
/// untrusted inputs to the original SVC gate. This crate is optimized in both
/// profiles so marker bookkeeping does not spill an unoptimized task frame.
#[cfg(feature="svc-envelope")]
#[inline(never)]
pub unsafe extern "C" fn envelope_call(selector:u32,handle:u32,pointer:u32,len:u32)->u64 {
    let (start,ticks,admitted):(u32,u32,u32);
    unsafe {
        core::arch::asm!("svc 1",inout("r0")250u32=>start,
            lateout("r1")ticks,lateout("r2")admitted,lateout("r3")_,lateout("r12")_,options(nostack));
    }
    let (status,value,outcome):(u32,u32,u32);
    unsafe {
        core::arch::asm!("svc 1",inout("r0")selector=>status,inout("r1")handle=>value,
            in("r2")pointer,in("r3")len,inout("r12")3u32=>outcome,options(nostack));
        core::arch::asm!("svc 1",inout("r0")251u32=>_,inout("r1")start=>_,
            inout("r2")ticks=>_,inout("r3")(outcome|(admitted<<8))=>_,lateout("r12")_,options(nostack));
    }
    u64::from(status)|(u64::from(value)<<32)
}
#[cfg(not(feature="test-io"))]
const SPAN_US:u32=120_000_000;
#[cfg(all(feature="test-io",not(feature="queue-cost")))]
const SPAN_US:u32=10_000;
#[cfg(all(feature="test-io",feature="queue-cost"))]
const SPAN_US:u32=1_000_000_000;
const SCALE:Scale=match Scale::for_hz(84_000_000){Some(s)=>s,None=>panic!("timing scale")};
#[inline(always)]
fn aligned_stamp(p:*const Stamp)->bool { !p.is_null() && p as usize&7==0 }

#[inline(always)]
fn sample(endpoint:Endpoint)->Option<Stamp>{
    match timing_clock::capture(endpoint){
        Ok(t)=>Some(Stamp{micros:t.micros,cycles:t.cycles}),
        Err(_)=>{CORTEXOS_TIMING_WINDOW.fail();None}
    }
}
// Keep clock capture temporaries out of the readiness accounting frame.
#[inline(never)]
fn end_micros()->Option<u64>{sample(Endpoint::End).map(|t|t.micros)}
#[inline(always)]
fn note<T>(r:Result<T,Error>)->Option<T>{match r{Ok(v)=>Some(v),Err(_)=>{CORTEXOS_TIMING_WINDOW.fail();None}}}
fn masked()->bool{let p:u32;unsafe{core::arch::asm!("mrs {0}, primask",out(reg)p,options(nostack,nomem,preserves_flags))};
    #[cfg(feature="reference-mask")]
    let protected={let b:u32;unsafe{core::arch::asm!("mrs {0}, basepri",out(reg)b,options(nostack,nomem,preserves_flags))};
        p==1 || (b!=0 && b<=0x10)};
    #[cfg(not(feature="reference-mask"))]
    let protected=p==1;
    if !protected{CORTEXOS_TIMING_WINDOW.fail();false}else{true}}
#[inline(always)]
fn context()->Option<usize>{
    let n:u32;unsafe{core::arch::asm!("mrs {0}, ipsr",out(reg)n,options(nostack,nomem,preserves_flags))};
    let c=MaskContext::from_exception(n).and_then(|c|c.bank_index(cfg!(feature="reference-mask")));
    if c.is_none(){CORTEXOS_TIMING_WINDOW.fail()} c
}
// Mask banks own slots 0..6; the separate SVC sample owns slot six.
fn mask_owner(c:usize)->usize {c}
fn slot(arena:usize)->Option<usize>{
    if arena==0{return None}
    let found=DOMAINS.iter().position(|p|p.arena.start==arena);
    if found.is_none(){CORTEXOS_TIMING_WINDOW.fail()}found
}
#[cfg(feature="svc-envelope")]
fn envelope_slot(arena: usize) -> Option<usize> {
    #[cfg(feature="queue-cost")]
    {
        // Keep the original four-slot envelope and witness format. The extra
        // Sender-arena peer uses real services but is not an envelope subject.
        // All five tasks remain covered by the READY and SVC/mask observers.
        if arena == F411_DOMAINS[0].arena.start { return None; }
        slot(arena).and_then(|s| s.checked_sub(1))
    }
    #[cfg(not(feature="queue-cost"))]
    { slot(arena) }
}
#[cfg(feature="svc-envelope")]
fn deferred_page(slot: usize) -> usize {
    #[cfg(feature="queue-cost")]
    let domain = F411_DOMAINS[slot + 1];
    #[cfg(not(feature="queue-cost"))]
    let domain = DOMAINS[slot];
    super::envelope_state::Deferred::page(domain.stack.start)
}
/// The only accepted runtime topology is the validated, boot-static F411 APP.
pub fn validate_layout(index:usize,arena:usize,bytes:usize,stack:usize,stack_bytes:usize,permissions:u32){
    let valid=DOMAINS.get(index).is_some_and(|d|d.arena.start==arena&&d.arena.size==bytes
        &&d.stack.start==stack&&d.stack.size==stack_bytes&&d.permissions==permissions);
    if !valid{CORTEXOS_TIMING_WINDOW.fail()}
    #[cfg(feature="svc-envelope")]
    {
        #[cfg(feature="queue-cost")]
        if index == 0 { return; }
        // The late assembly indexes a bounded table, not a user-supplied pointer.
        // Its ownership is armed only after SVC validates this registered stack.
        let page=super::envelope_state::Deferred::page(stack);
        let same_page=stack.checked_add(stack_bytes).and_then(|n|n.checked_sub(1))
            .is_some_and(|end|end>>12==stack>>12);
        let unique=DOMAINS.iter().filter(|d|super::envelope_state::Deferred::page(d.stack.start)==page).count()==1;
        if !same_page||!unique{CORTEXOS_TIMING_WINDOW.fail()}
    }
}
pub fn begin(){
    let t=sample(Endpoint::Start).map_or(0,|s|s.micros);
    CORTEXOS_TIMING_WINDOW.begin(t,SPAN_US);
}
pub fn runtime(){CORTEXOS_TIMING_WINDOW.runtime();}
pub const NO_STAMP:u64=u64::MAX;
pub fn ready_start(arena:usize)->u64{
    if !CORTEXOS_TIMING_WINDOW.ready_admitted()||slot(arena).is_none(){return NO_STAMP}
    sample(Endpoint::Start).map_or(NO_STAMP,|s|s.micros)
}
pub fn ready_commit(arena:usize,since:u64){
    if !masked()||!CORTEXOS_TIMING_WINDOW.ready_admitted(){return}
    let Some(slot)=slot(arena)else{return};
    if since==NO_STAMP{return}
    let b=unsafe{&mut *CORTEXOS_TIMING_READY.0.get()};
    if !b.bound(slot){note(b.bind(slot,1));}
    note(b.publish(slot,1,since));
}
pub fn selected(arena:usize){
    if !masked()||!matches!(CORTEXOS_TIMING_WINDOW.phase(),BUILDING|CAPTURE|DRAIN){return}
    let Some(slot)=slot(arena)else{return};let Some(now)=end_micros()else{return};
    selected_at(slot,now);
}
#[inline(never)]
fn selected_at(slot:usize,now:u64){
    let b=unsafe{&mut *CORTEXOS_TIMING_READY.0.get()};
    if CORTEXOS_TIMING_WINDOW.phase()==DRAIN&&!b.queued(slot){return}
    note(b.selected(slot,1,now));
}
/// Origin/frame/instruction and versioned opcode already validated; request
/// authorization changes the reply, not the fact that this task executed.
pub fn valid_svc(arena:usize){
    if !masked()||!matches!(CORTEXOS_TIMING_WINDOW.phase(),CAPTURE|DRAIN){return}
    let Some(slot)=slot(arena)else{return};let Some(now)=end_micros()else{return};
    first_svc_at(slot,now);
}
#[inline(never)]
fn first_svc_at(slot:usize,now:u64){
    let b=unsafe{&mut *CORTEXOS_TIMING_READY.0.get()};
    note(b.first_svc(slot,1,now));
}
pub fn tick_masked(){
    if !masked()||!matches!(CORTEXOS_TIMING_WINDOW.phase(),CAPTURE|DRAIN){return}
    let t=end_micros().unwrap_or(0);
    tick_at(t);
}
#[inline(never)]
fn tick_at(t:u64){
    if t!=0{note(unsafe{(&mut *CORTEXOS_TIMING_READY.0.get()).check_deadlines(t)});}
    service_ready(t);
}
#[inline(never)]
fn service_ready(t:u64){
    if !CORTEXOS_TIMING_WINDOW.needs_drain_progress(t){return}
    let r=unsafe{(&*CORTEXOS_TIMING_READY.0.get()).readiness()};
    #[cfg(feature="svc-envelope")]
    let responses=r.responses.saturating_add(unsafe{(&*CORTEXOS_TIMING_SPAN.0.get()).pending()})
        .saturating_add(unsafe{(&*CORTEXOS_TIMING_SVC_DEFERRED.0.get()).pending()});
    #[cfg(not(feature="svc-envelope"))]
    let responses=r.responses;
    CORTEXOS_TIMING_WINDOW.service(t,r.queued,responses,r.conserved);
}
extern "C" fn svc_begin(){
    if !CORTEXOS_TIMING_WINDOW.claim(6){return}
    if let Some(t)=sample(Endpoint::Start){CORTEXOS_TIMING_WINDOW.svc_started(t.micros,t.cycles);}
}
pub fn svc_report(operation:u32,outcome:u32){CORTEXOS_TIMING_WINDOW.svc_result(operation,outcome);}
extern "C" fn svc_end()->u32{
    if !CORTEXOS_TIMING_WINDOW.owner(6){return 0}
    let end=sample(Endpoint::End);
    if let(Some((micros,cycles,report)),Some(end))=(CORTEXOS_TIMING_WINDOW.svc_sample(),end){
        let start=Stamp{micros,cycles};
        let outcome=match report>>8{0=>Outcome::Returned,2=>Outcome::Blocked,_=>Outcome::Rejected};
        note(unsafe{(&mut *CORTEXOS_TIMING_SVC.0.get()).record(report&255,outcome,start,end,SCALE)});
    }
    // The wrapper publishes its extra observation before releasing this owner.
    1
}

unsafe extern "C" {fn __cortexos_timing_fixture_sequence()->u32;}

#[unsafe(naked)]
unsafe extern "C" fn svc_cost_publish(_window:*const Window,_cycles:u32){
    core::arch::naked_asm!(
        "ldrb r2, [r0, #{owner}]","cbz r2, 9f",
        "cbz r1, 8f","movw r2, #65535","cmp r1, r2","bhs 8f",
        "ldrh r2, [r0, #{cost}]","cmp r1, r2","bls 7f",
        "strh r1, [r0, #{cost}]","b 7f",
        "8:","movw r1, #65535","strh r1, [r0, #{cost}]",
        "movs r1, #1","strb r1, [r0, #{invalid}]",
        // The enclosing observation still owns this sample until its publication.
        "7:","dmb",
        "9:","bx lr",
        owner=const SVC_OWNER_OFFSET,cost=const SVC_COST_OFFSET,invalid=const INVALID_OFFSET,
    );
}

#[unsafe(naked)]
unsafe extern "C" fn svc_published_publish(_window:*const Window,_cycles:u32){
    core::arch::naked_asm!(
        "ldrb r2, [r0, #{owner}]","cbz r2, 9f",
        "cbz r1, 8f","movw r2, #16256","cmp r1, r2","bhi 8f",
        "adds r1, #63","lsrs r1, r1, #6",
        "ldrb r2, [r0, #{cost}]","cmp r1, r2","bls 7f",
        "strb r1, [r0, #{cost}]","b 7f",
        "8:","movs r1, #255","strb r1, [r0, #{cost}]",
        "movs r1, #1","strb r1, [r0, #{invalid}]",
        "7:","dmb","movs r1, #0","strb r1, [r0, #{owner}]",
        "9:","bx lr",
        owner=const SVC_OWNER_OFFSET,cost=const SVC_PUBLISHED_OFFSET,invalid=const INVALID_OFFSET,
    );
}

#[unsafe(naked)]
pub unsafe extern "C" fn timed_syscall(_sp:*mut u32,_exc_return:u32) {
    // r4 holds the entry stamp across C ABI calls; the outer 8 B retain the
    // original r4 and EXC_RETURN. Test I/O is explicitly not a hardware clock.
    core::arch::naked_asm!(
        "push {{r4,lr}}","push {{r0,r1}}",
        ".if {test_io}","bl {sequence}","movs r1, #84","mul r4, r0, r1",
        ".else","ldr r4, =0xe0001004","ldr r4, [r4]",".endif",
        ".if {stages}","bl {stage_bb}",".endif",
        "bl {begin}",
        ".if {stages}","bl {stage_ba}",".endif",
        "pop {{r0,r1}}","bl __cortexos_timing_dispatch",
        ".if {stages}","bl {stage_eb}",".endif",
        "bl {end}",
        ".if {stages}","push {{r0,r1}}","bl {stage_ea}","pop {{r0,r1}}",".endif",
        "cbz r0, 9f",
        ".if {test_io}","bl {sequence}","movs r1, #84","mul r1, r0, r1",
        ".else","ldr r1, =0xe0001004","ldr r1, [r1]",".endif",
        "subs r1, r1, r4","ldr r0, ={window}","bl {publish}",
        ".if {test_io}","bl {sequence}","movs r1, #84","mul r1, r0, r1",
        ".else","ldr r1, =0xe0001004","ldr r1, [r1]",".endif",
        "subs r1, r1, r4","ldr r0, ={window}","bl {published}",
        "9:",".if {stages}","bl {stage_pa}",".endif","pop.w {{r4,lr}}","bx lr",
        test_io=const cfg!(feature="test-io") as u32,sequence=sym __cortexos_timing_fixture_sequence,
        begin=sym svc_begin,end=sym svc_end,window=sym CORTEXOS_TIMING_WINDOW,publish=sym svc_cost_publish,
        published=sym svc_published_publish,
        stages=const cfg!(feature="svc-stages") as u32,
        stage_bb=sym super::stages::begin_before,stage_ba=sym super::stages::begin_after,
        stage_eb=sym super::stages::end_before,stage_ea=sym super::stages::end_after,
        stage_pa=sym super::stages::publish_after,
    );
}

#[cfg(feature="test-io")]
pub fn svc_cost_max_cycles()->Option<u16>{CORTEXOS_TIMING_WINDOW.svc_cost_max_cycles()}
#[cfg(feature="test-io")]
pub fn svc_published_max_cycles()->Option<u32>{CORTEXOS_TIMING_WINDOW.svc_published_max_cycles()}

#[cfg(feature="test-io")]
pub fn test_svc_cost_publication(){
    let w=Window::new();assert!(w.begin(0,1)&&w.runtime());
    unsafe{svc_cost_publish(&w,0)}; // No owner: no write, including no error flag.
    assert_eq!(w.svc_cost_raw_cycles(),0);assert!(!w.failed());
    for cycles in [10,9,65534,1] {
        assert!(w.claim(6));
        unsafe{svc_cost_publish(&w,cycles)};
        assert!(w.owner(6)&&!w.failed());
        w.release(6);
        assert!(!w.owner(6)&&!w.failed());
    }
    assert_eq!(w.svc_cost_raw_cycles(),65534);
    assert_eq!(w.svc_cost_max_cycles(),None);
    w.service(1,0,0,true);assert_eq!(w.svc_cost_max_cycles(),Some(65534));
    unsafe{svc_cost_publish(&w,0)};
    assert_eq!(w.svc_cost_max_cycles(),Some(65534));
    for cycles in [0,65535,65536,u32::MAX] {
        let w=Window::new();assert!(w.begin(0,1)&&w.runtime()&&w.claim(6));
        w.service(1,0,0,true);assert_eq!(w.phase(),DRAIN);
        unsafe{svc_cost_publish(&w,cycles)};
        assert!(w.owner(6)&&w.failed());
        w.release(6);
        assert!(!w.owner(6)&&w.failed());
        assert_eq!(w.svc_cost_raw_cycles(),u16::MAX);
        w.service(1,0,0,true);assert_eq!(w.phase(),FROZEN);
        assert_eq!(w.svc_cost_max_cycles(),None);
    }
}

#[cfg(feature="test-io")]
pub fn test_svc_published_publication(){
    for cycles in [1,63,64,65,8052,16255,16256] {
        let w=Window::new();assert!(w.begin(0,1)&&w.runtime()&&w.claim(6));
        unsafe{svc_cost_publish(&w,cycles)};
        assert!(w.owner(6));w.service(1,0,0,true);assert_eq!(w.phase(),DRAIN);
        unsafe{svc_published_publish(&w,cycles)};
        assert!(!w.owner(6)&&!w.failed());w.service(1,0,0,true);
        assert_eq!(w.svc_cost_max_cycles(),Some(cycles as u16));
        assert_eq!(w.svc_published_max_cycles(),Some(cycles.div_ceil(64)*64));
    }
    let w=Window::new();assert!(w.begin(0,1)&&w.runtime());
    for cycles in [100,0,u32::MAX]{unsafe{svc_published_publish(&w,cycles)};}
    assert!(!w.failed()&&!w.owner(6));
    for cycles in [8052,65,8064,1] {
        assert!(w.claim(6));unsafe{svc_published_publish(&w,cycles)};
    }
    w.service(1,0,0,true);assert_eq!(w.svc_published_max_cycles(),Some(8064));
    for cycles in [0,16257,16320,65535,u32::MAX] {
        let w=Window::new();assert!(w.begin(0,1)&&w.runtime()&&w.claim(6));
        unsafe{svc_published_publish(&w,cycles)};
        assert!(!w.owner(6)&&w.failed());w.service(1,0,0,true);
        assert_eq!(w.svc_published_max_cycles(),None);
    }
}

#[cfg(feature="test-io")]
pub fn frozen() -> Option<(&'static SvcBank, [&'static MaskBank;MASK_CONTEXTS], &'static ReadyBank, bool)> {
    if CORTEXOS_TIMING_WINDOW.phase()!=FROZEN{return None}
    // The tick froze only with all writers released. Every admission path now
    // rejects writes; these shared references cannot overlap mutable borrows.
    Some(unsafe{(&*CORTEXOS_TIMING_SVC.0.get(),core::array::from_fn(|i| &*CORTEXOS_TIMING_MASK[i].0.get()),
        &*CORTEXOS_TIMING_READY.0.get(),CORTEXOS_TIMING_WINDOW.failed())})
}

#[cfg(feature="test-io")]
pub fn context_mask_count() -> u64 {
    // Trusted test I/O reads only its current, non-reentrant context's bank,
    // between observer calls. Higher-priority contexts write different banks.
    let c=context().expect("unsupported timing fixture context");
    unsafe {(&*CORTEXOS_TIMING_MASK[c].0.get()).histogram().count()}
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn __cortexos_timing_mask_before(out:*mut Stamp,original:u32)->u32{
    if original!=0||CORTEXOS_TIMING_WINDOW.phase()!=CAPTURE{return 0}
    unsafe{__cortexos_timing_mask_capture(out,0)}
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn __cortexos_timing_mask_capture(out:*mut Stamp,endpoint:u32)->u32{
    if !aligned_stamp(out){CORTEXOS_TIMING_WINDOW.fail();return 0}
    let endpoint=if endpoint==0{Endpoint::Start}else{Endpoint::End};
    match timing_clock::capture(endpoint){
        Ok(t)=>{unsafe{out.write(Stamp{micros:t.micros,cycles:t.cycles})};1},
        Err(_)=>{CORTEXOS_TIMING_WINDOW.fail();0}
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn __cortexos_timing_mask_begin(start:*const Stamp,packed:u32){
    if CORTEXOS_TIMING_WINDOW.phase()!=CAPTURE{return}
    let Some(c)=context()else{return};
    if packed&1!=0{
        note(unsafe{(&mut *CORTEXOS_TIMING_MASK[c].0.get()).begin(1,Stamp{micros:0,cycles:0})});return
    }
    let owner=mask_owner(c);
    if !CORTEXOS_TIMING_WINDOW.claim(owner){return}
    if packed>>8==0 || !aligned_stamp(start){CORTEXOS_TIMING_WINDOW.fail();CORTEXOS_TIMING_WINDOW.release(owner);return}
    note(unsafe{(&mut *CORTEXOS_TIMING_MASK[c].0.get()).begin(0,start.read())});
}
#[unsafe(no_mangle)]
pub extern "C" fn __cortexos_timing_mask_take(primask:u32)->u32{
    if !matches!(CORTEXOS_TIMING_WINDOW.phase(),CAPTURE|DRAIN){return 0}
    let Some(c)=context()else{return 0};
    let owner=mask_owner(c);
    if !CORTEXOS_TIMING_WINDOW.owner(owner){
        // New critical sections after admission closes are deliberately untracked.
        if CORTEXOS_TIMING_WINDOW.phase()==CAPTURE{CORTEXOS_TIMING_WINDOW.fail()}
        return 0
    }
    let result=note(unsafe{(&mut *CORTEXOS_TIMING_MASK[c].0.get()).open_publication(primask)});
    match result{Some(())=>c as u32+1,None=>{CORTEXOS_TIMING_WINDOW.release(owner);0}}
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn __cortexos_timing_mask_end(end:*const Stamp,packed:u32){
    let Some(c)=context()else{return};
    let owner=mask_owner(c);
    if packed&255!=c as u32+1 || !CORTEXOS_TIMING_WINDOW.owner(owner){CORTEXOS_TIMING_WINDOW.fail();return}
    if packed>>8!=0 && aligned_stamp(end){note(unsafe{(&mut *CORTEXOS_TIMING_MASK[c].0.get()).record_end(end.read(),SCALE)});}
    else {CORTEXOS_TIMING_WINDOW.fail()}
    CORTEXOS_TIMING_WINDOW.release(owner);
}

#[cfg(feature="reference-mask")]
#[unsafe(naked)]
#[unsafe(no_mangle)]
unsafe extern "C" fn __cortexos_timing_svc_nested_ready()->u32 {
    core::arch::naked_asm!(
        "ldr r0, ={window}","ldr r1, ={masks}+{svc}","b {check}",
        window=sym CORTEXOS_TIMING_WINDOW,masks=sym CORTEXOS_TIMING_MASK,
        svc=const core::mem::size_of::<Bank<MaskBank>>(),check=sym svc_nested_ready,
    );
}

#[cfg(feature="reference-mask")]
#[unsafe(naked)]
unsafe extern "C" fn svc_nested_ready(_window:*const Window,_bank:*const MaskBank)->u32 {
    // SVC excludes the tick and other kernel metadata writers. Capture IRQs
    // use their own atomic state, so these predicates remain valid until apply.
    core::arch::naked_asm!(
        "mrs r2, ipsr","cmp r2, #11","bne 9f",
        "ldrb r2, [r0, #{phase}]","dmb","cmp r2, #{capture}","bne 9f",
        "ldrh r0, [r1, #{active}]","cmp r0, #1","ite eq","moveq r0, #1","movne r0, #0","bx lr",
        "9:","movs r0, #0","bx lr",
        phase=const PHASE_OFFSET,capture=const CAPTURE,active=const MASK_ACTIVE_OFFSET,
    );
}

#[cfg(all(feature="reference-mask",feature="test-io"))]
pub fn test_nested_context_denied()->bool {
    unsafe{svc_nested_ready(core::ptr::null(),core::ptr::null())==0}
}

#[cfg(all(feature="reference-mask",feature="test-io"))]
pub fn test_svc_nested_observer()->u32 {
    if CORTEXOS_TIMING_WINDOW.phase()!=CAPTURE{return 0}
    let n:u32;unsafe{core::arch::asm!("mrs {0}, ipsr",out(reg)n,options(nostack,nomem,preserves_flags))};
    assert_eq!(n,11);
    let mut cases=0;
    for phase in [OFF,BUILDING,CAPTURE,DRAIN,FROZEN] {
        for state in 0..3 {
            let w=Window::new();
            if phase!=OFF{assert!(w.begin(0,10));}
            if matches!(phase,CAPTURE|DRAIN|FROZEN){assert!(w.runtime());}
            if phase==DRAIN{assert!(w.claim(6));w.service(10,0,0,true);}
            if phase==FROZEN{w.service(10,0,0,true);}
            assert_eq!(w.phase(),phase);
            let mut bank=MaskBank::new();
            if state!=0{assert_eq!(bank.begin(0,Stamp{micros:0,cycles:0}),Ok(true));}
            if state==2{assert_eq!(bank.open_publication(1),Ok(()));}
            let before=(bank.active(),bank.publishing(),bank.histogram().count(),bank.largest(),
                bank.faults().flags(),bank.faults().rejected_samples());
            assert_eq!(unsafe{svc_nested_ready(&w,&bank)},u32::from(phase==CAPTURE&&state==1));
            assert_eq!((bank.active(),bank.publishing(),bank.histogram().count(),bank.largest(),
                bank.faults().flags(),bank.faults().rejected_samples()),before);
            assert_eq!(w.phase(),phase);assert!(!w.failed());
            cases+=1;
        }
    }
    assert_eq!(unsafe{__cortexos_timing_svc_nested_ready()},1);
    assert_eq!(cortex_m::register::basepri::read(),0x10);
    assert!(cortex_m::register::primask::read().is_active());
    let before={let bank=unsafe{&*CORTEXOS_TIMING_MASK[1].0.get()};
        (bank.active(),bank.publishing(),bank.histogram().count(),bank.faults().flags())};
    assert_eq!((before.0,before.1),(true,false));
    let owner=CORTEXOS_TIMING_WINDOW.owner(1);
    cortex_m::register::basepri_max::write(0x20);
    unsafe{cortex_m::register::basepri::write(0x10)};
    cortex_m::interrupt::disable();
    unsafe{cortex_m::interrupt::enable()};
    assert_eq!(cortex_m::register::basepri::read(),0x10);
    assert!(cortex_m::register::primask::read().is_active());
    let after={let bank=unsafe{&*CORTEXOS_TIMING_MASK[1].0.get()};
        (bank.active(),bank.publishing(),bank.histogram().count(),bank.faults().flags())};
    assert_eq!(after,before);
    assert_eq!(CORTEXOS_TIMING_WINDOW.owner(1),owner);
    cases
}
