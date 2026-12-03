//! Native counterpart of the existing QEMU 16/17 test-owned PSP island.
use super::{CONTEXT_RESULT, Descriptor, VARIANT, board_policy, domain, ipsr, kernel,
    log, monitor, read, scheduler, task, timer, Domain, F411_DOMAINS, TaskSpec};
use core::{arch::naked_asm, ptr, sync::atomic::{AtomicU32, Ordering}};

const STATE:usize=0x20011000;
const FRAME:usize=0x20012040;
const PREFIX:usize=FRAME-40;
const SENTINEL:u32=0xA55A17E0;
const MAGIC:u32=0x43585042;
static SWITCHES:AtomicU32=AtomicU32::new(0);

#[used]
#[unsafe(no_mangle)]
pub static CONTEXT_SPEC:Descriptor=Descriptor {
    header:[0x43584350,1,VARIANT,1,64,256,0,2],
    domains:[domain(0),domain(1),domain(2)],entries:[actor;3],
    proof:&CONTEXT_RESULT,fault:&task::fault::RECORD,policy:None,mixed:None,
    reserved:[STATE as u32,FRAME as u32,PREFIX as u32,SENTINEL,10],
};

fn write(at:usize,value:u32){unsafe{(at as *mut u32).write_volatile(value)}}
fn marker()->(u32,u32){
    let(mut changed,mut hash)=(0,2166136261u32);
    for i in 0..10 {
        let value=read(PREFIX+i*4);
        changed+=u32::from(value!=SENTINEL+i as u32);
        hash=(hash^value).wrapping_mul(16777619);
    }
    (changed,hash)
}

pub fn run()->! {
    assert!(matches!(VARIANT,9|10));
    let d=F411_DOMAINS[0];
    assert_eq!(d.permissions,0);
    assert!(d.arena.contains(STATE,64)&&d.arena.contains(PREFIX,72));
    assert!(STATE+64<=PREFIX&&FRAME+32<d.stack.start);
    unsafe{ptr::write_bytes(d.arena.start as *mut u8,0,d.arena.size)};
    for i in 0..10{write(PREFIX+i*4,SENTINEL+i as u32)}
    let stack=unsafe{core::slice::from_raw_parts_mut((d.stack.start+Domain::GUARD_BYTES)as *mut u32,
        (d.stack.size-Domain::GUARD_BYTES)/4)};
    let entry:fn(usize)->! = unsafe{core::mem::transmute(actor as extern "C" fn(usize)->!)};
    assert_eq!(scheduler::create_task_spec(TaskSpec::protected(entry,VARIANT as usize,stack,1,d)),Ok(1));
    assert!(task::fault::RECORD.snapshot().is_none()&&!monitor::watchdog_enabled());
    log::fault_write_fmt(format_args!("PENDSV_NATIVE_ARMED variant={} actors=1 watchdog=false trusted_injection=false\r\n",VARIANT));
    let prepared=kernel::prepare_start_with_interrupts(&board_policy::REFERENCE_POLICY).unwrap();
    kernel::start_prepared(prepared)
}

#[unsafe(naked)]
extern "C" fn actor(_:usize)->! {
    naked_asm!(
        "ldr r4, =0x44440004","ldr r5, =0x44440005","ldr r6, =0x44440006","ldr r7, =0x44440007",
        "ldr r8, =0x44440008","ldr r9, =0x44440009","ldr r10, =0x4444000a","ldr r11, =0x4444000b",
        "cmp r0, #10","bne 2f","ldr r1, ={thread_sp}","mov sp, r1",
        "2:","ldr r0, ={state}","mrs r1, control","str r1, [r0, #48]",
        "movs r1, #1","str r1, [r0]",
        ".global __native_boundary_loop","__native_boundary_loop:",
        "ldr r1, [r0, #4]","cmp r1, #1","bne __native_boundary_loop",
        "add r1, r0, #8","stmia r1!, {{r4-r11}}","mrs r2, control","str r2, [r0, #40]",
        "mov r2, sp","str r2, [r0, #44]","movs r1, #2","str r1, [r0]",
        ".global __native_boundary_done","__native_boundary_done:","b __native_boundary_done",
        state=const STATE,thread_sp=const FRAME+32,
    )
}

unsafe extern "C" {
    fn __real___cortexos_switch_context(sp:*mut u32)->*mut u32;
    static __native_boundary_loop:u8;
    static __native_boundary_done:u8;
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn __wrap___cortexos_switch_context(sp:*mut u32)->*mut u32 {
    let armed=read(STATE)!=0;
    if armed {
    let saved=sp as usize;
    let psp=cortex_m::register::psp::read()as usize;
    assert_eq!(ipsr(),14);
    assert_eq!(scheduler::current_pid(),Some(1));
    assert_eq!(saved.checked_add(40),Some(psp));
    assert!(F411_DOMAINS[0].arena.contains(saved,72));
    for i in 0..8{assert_eq!(read(saved+i*4),0x44440004+i as u32)}
    assert_eq!(read(saved+32),3);assert_eq!(read(saved+36),0xFFFFFFFD);
    SWITCHES.fetch_add(1,Ordering::AcqRel);
    if VARIANT==10{halt(1,3,psp,0xFFFFFFFD)}
    assert!(scheduler::current_stack_contains(saved,72));
    assert_eq!(marker().0,0);
    if read(STATE)==2 {
        for i in 0..8{assert_eq!(read(STATE+8+i*4),0x44440004+i as u32)}
        assert_eq!(read(STATE+40),3);assert_eq!(read(STATE+44),psp as u32+32);
        assert!(SWITCHES.load(Ordering::Acquire)>=2);
        halt(0,1,psp,0xFFFFFFFD)
    }
    }
    let next=unsafe{__real___cortexos_switch_context(sp)};
    if armed {assert_eq!(next,sp);write(STATE+4,1)}
    next
}

pub fn before_fault(sp:usize,exc_return:u32){
    let passed=VARIANT==10 && ipsr()==14 && sp==FRAME && exc_return==0xFFFFFFFD
        && marker().0==0 && SWITCHES.load(Ordering::Acquire)==0 && read(STATE)==1 && read(STATE+48)==3
        && read(0xE000ED28)==0 && scheduler::current_pid()==Some(1);
    publish(u32::from(!passed),2,sp,exc_return);
    log::fault_write_fmt(format_args!("PENDSV_NATIVE_RESULT variant={} result={}\r\n",VARIANT,u32::from(!passed)));
}

pub fn on_tick(){
    if timer::systick::now()>64{halt(1,0,cortex_m::register::psp::read()as usize,0)}
}

fn halt(result:u32,outcome:u32,psp:usize,exc_return:u32)->! {
    cortex_m::interrupt::disable();
    publish(result,outcome,psp,exc_return);
    log::fault_write_fmt(format_args!("PENDSV_NATIVE_RESULT variant={} result={}\r\n",VARIANT,result));
    loop{cortex_m::asm::nop()}
}

fn publish(result:u32,outcome:u32,psp:usize,exc_return:u32){
    assert_eq!(CONTEXT_RESULT.status.compare_exchange(0,1,Ordering::AcqRel,Ordering::Acquire),Ok(0));
    let(changed,hash)=marker();
    let old=read(0xE000ED98);
    write(0xE000ED98,1);let(arena_base,arena_attr)=(read(0xE000ED9C)&!31,read(0xE000EDA0));
    write(0xE000ED98,2);let(guard_base,guard_attr)=(read(0xE000ED9C)&!31,read(0xE000EDA0));
    write(0xE000ED98,old);
    let pc=if F411_DOMAINS[0].arena.contains(psp,32){read(psp+24)}else{0};
    let first=ptr::addr_of!(__native_boundary_loop)as usize&!1;
    let last=ptr::addr_of!(__native_boundary_done)as usize&!1;
    let result=result|u32::from(!(first..=last).contains(&(pc as usize)));
    let words=[MAGIC,1,VARIANT,result,outcome,ipsr(),scheduler::current_pid().unwrap_or(usize::MAX)as u32,
        timer::systick::now(),cortex_m::register::control::read().bits(),psp as u32,
        psp.checked_sub(40).unwrap_or(0)as u32,exc_return,read(STATE+48),SWITCHES.load(Ordering::Acquire),
        changed,hash,u32::from(read(STATE)==2),read(0xE000ED90),read(0xE000ED94),arena_base,arena_attr,
        guard_base,guard_attr,pc,psp as u32,read(0xE000ED28),read(0xE000ED2C),
        u32::from(monitor::watchdog_enabled()),40,32,read(STATE),0];
    for(i,v)in words.into_iter().enumerate(){CONTEXT_RESULT.words[i].store(v,Ordering::Relaxed)}
    CONTEXT_RESULT.status.store(2,Ordering::Release);
}
