#![no_std]
#![no_main]
#![allow(dead_code, unexpected_cfgs)]
use cortex_m_rt::entry;
#[path = "../../f411_memory.rs"]
mod test_memory;
use panic_halt as _;
use core::{arch::naked_asm, ptr, sync::atomic::{AtomicU32, Ordering}};
mod contract;
mod policy;
mod mixed;
#[cfg(context_native_irq)] mod irq;
#[cfg(context_native_boundary)] mod boundary;
use contract::{Case, State, PROOF_WORDS, ROUNDS};
include!(concat!(env!("OUT_DIR"), "/selection.rs"));

use cortexos_bsp as bsp;
#[cfg(not(context_native_irq))]
#[path = "../../../../apps/shared/exti0.rs"]
mod exti0;
#[path = "../../../../crates/cortexos-bsp/src/f411_interrupt_policy.rs"] mod board_policy;
use cortexos_bsp::device;
use cortexos_core::ipc;
#[path = "../../../../apps/shared/kernel.rs"] mod kernel;
#[path = "../../../../apps/shared/monitor.rs"] mod monitor;
#[path = "../../../../apps/shared/log.rs"] mod log;
use cortexos_core::mem;
use cortexos_bsp::platform;
use cortexos_core::sync;
#[path = "../../../../apps/shared/task.rs"] mod task;
use cortexos_core::timer;
use test_memory::F411_DOMAINS;
use task::{domain::{Domain, TaskSpec}, protection as gate, scheduler,
    service_policy::{Handle, MAX_SERVICE_OBJECTS, ObjectKind, Operation, PolicyBuilder}};

#[used]
#[unsafe(no_mangle)]
#[unsafe(link_section = ".cortexos.identity")]
static CORTEXOS_FIRMWARE_IDENTITY: [u8; 32] = *include_bytes!(concat!(env!("OUT_DIR"), "/firmware_identity.bin"));

#[unsafe(naked)] extern "C" fn first(_:usize)->! { naked_asm!("b __fp_first_entry"); }
#[unsafe(naked)] extern "C" fn second(_:usize)->! { naked_asm!("b __fp_second_entry"); }
#[unsafe(naked)] extern "C" fn basic(_:usize)->! { naked_asm!("b __fp_basic_entry"); }
unsafe extern "C" {
    fn __fp_seed_and_start()->!;
    fn __fp_irq_noise();
    fn __real_SysTick();
    fn __real___cortexos_memory_fault(sp:usize, exc_return:u32)->!;
}

#[repr(C)]
pub struct Proof { status:AtomicU32, words:[AtomicU32;PROOF_WORDS] }
#[unsafe(no_mangle)]
pub static CONTEXT_RESULT:Proof=Proof { status:AtomicU32::new(0), words:[const {AtomicU32::new(0)};PROOF_WORDS] };
#[repr(C)]
pub struct Descriptor {
    header:[u32;8], domains:[[u32;4];3], entries:[extern "C" fn(usize)->!;3],
    proof:&'static Proof, fault:&'static task::fault::Store, policy:Option<&'static policy::Store>,
    mixed:Option<&'static mixed::MixedState>, reserved:[u32;5],
}
const fn domain(index:usize)->[u32;4] {
    let d=F411_DOMAINS[index];
    [d.arena.start as u32,d.arena.size as u32,d.stack.start as u32,d.stack.size as u32]
}
#[used]
#[unsafe(no_mangle)]
#[cfg(all(not(context_native_irq),not(context_native_boundary)))]
pub static CONTEXT_SPEC:Descriptor=Descriptor {
    header:[0x43584350,1,VARIANT,if VARIANT==2 {1}else{3},300,PROOF_WORDS as u32,0,ROUNDS],
    domains:[domain(0),domain(1),domain(2)], entries:[first,second,basic],
    proof:&CONTEXT_RESULT,fault:&task::fault::RECORD,
    policy:if VARIANT==4 {Some(&policy::CONTEXT_POLICY_RESULT)}else{None},
    mixed:if VARIANT==1 {Some(&mixed::MIXED_STATE)}else{None},reserved:[0;5],
};
const _:()=assert!(core::mem::size_of::<Descriptor>()==128);
static IDLE_TICKS:AtomicU32=AtomicU32::new(0);
static IRQ_NOISE:AtomicU32=AtomicU32::new(0);
static NOISE_PID:AtomicU32=AtomicU32::new(0);
static NOISE_IPSR:AtomicU32=AtomicU32::new(0);
static NOISE_CPACR:AtomicU32=AtomicU32::new(0);
fn case()->Case { Case::decode(VARIANT).unwrap() }
fn state(index:usize)->*mut State { F411_DOMAINS[index].arena.start as *mut State }
fn read(address:usize)->u32 { unsafe {(address as *const u32).read_volatile()} }
fn ipsr()->u32 { let v:u32;unsafe {core::arch::asm!("mrs {0}, ipsr",out(reg)v,options(nostack));}v }

#[entry]
fn main()->! {
    let mut cp=cortex_m::Peripherals::take().unwrap();
    let board=bsp::current::BoardContext::take().unwrap();
    board.emit_boot_banner();
    let tick=kernel::TickConfig::for_frequency(board.sysclk_hz(),kernel::TICK_HZ).unwrap();
    kernel::configure_systick(&mut cp.SCB,&mut cp.SYST,tick).unwrap();
    log::init();kernel::init();kernel::set_reset_reason(board.reset_reason());
    assert_eq!(kernel::linked_topology(), test_memory::TOPOLOGY);
    assert_eq!(board.memory_topology(), test_memory::TOPOLOGY);
    kernel::init_protection(test_memory::TOPOLOGY).unwrap();
    #[cfg(context_native_boundary)] boundary::run();
    #[cfg(context_native_irq)] irq::run();
    if VARIANT==4 {policy::check();}
    for (index,entry) in [first as extern "C" fn(usize)->!,second,basic].into_iter().enumerate().take(case().count()) {
        let mut d=F411_DOMAINS[index];
        d.permissions=if case().floating(index) {Domain::FPU}else{0};
        unsafe {
            ptr::write_bytes(d.arena.start as *mut u8,0,d.arena.size);
            ptr::addr_of_mut!((*state(index)).role).write((index+1) as u32);
        }
        let stack=unsafe {core::slice::from_raw_parts_mut((d.stack.start+32) as *mut u32,(d.stack.size-32)/4)};
        let entry:fn(usize)->! = unsafe {core::mem::transmute(entry)};
        assert_eq!(scheduler::create_task_spec(TaskSpec::protected(entry,d.arena.start,stack,1,d)),Ok(index+1));
    }
    #[cfg(context_trusted_mixed)] mixed::register();
    let mut policy=PolicyBuilder::<MAX_SERVICE_OBJECTS,8>::new();
    policy.define(0,ObjectKind::Clock).unwrap();
    for pid in 1..=case().count() {policy.grant(pid,Handle::from_raw(0xC0010700),Operation::ClockSleep).unwrap();}
    gate::install_services(policy.finish()).unwrap();
    assert!(!monitor::watchdog_enabled());
    #[cfg(context_trusted_mixed)]
    log::fault_write_fmt(format_args!("FP_NATIVE_ARMED variant={} actors={} trusted=1 watchdog=false\r\n",VARIANT,case().count()));
    #[cfg(not(context_trusted_mixed))]
    log::fault_write_fmt(format_args!("FP_NATIVE_ARMED variant={} actors={} watchdog=false\r\n",VARIANT,case().count()));
    // The final assembly branch seeds all trusted FP registers without a Rust return.
    unsafe {__fp_seed_and_start()}
}

#[unsafe(no_mangle)]
extern "C" fn __fp_trusted_start()->! {
    let prepared=kernel::prepare_start_with_interrupts(&board_policy::POLICY).unwrap();
    kernel::start_prepared(prepared)
}

#[unsafe(no_mangle)]
extern "C" fn __fp_captured(s:*mut State,initial:u32) {
    unsafe {
        let role=ptr::addr_of!((*s).role).read_volatile();
        let bank=if initial!=0 {ptr::addr_of!((*s).initial)}else{ptr::addr_of!((*s).actual)}.cast::<u32>();
        let mut errors=ptr::addr_of!((*s).mismatches).read_volatile();
        for register in 0..33 {
            let expected=if initial!=0 {0}else{contract::pattern(role,register)};
            errors+=u32::from(bank.add(register).read_volatile()!=expected);
        }
        errors+=u32::from(ptr::addr_of!((*s).status).read_volatile()!=0);
        ptr::addr_of_mut!((*s).mismatches).write_volatile(errors);
        if initial!=0 {ptr::addr_of_mut!((*s).initialized).write_volatile(1);}
        else {let n=ptr::addr_of!((*s).rounds).read_volatile();ptr::addr_of_mut!((*s).rounds).write_volatile(n+1);}
    }
}

#[unsafe(no_mangle)]
extern "C" fn __wrap_SysTick() {
    unsafe {__real_SysTick();}
    #[cfg(context_native_boundary)] {boundary::on_tick();return;}
    #[cfg(context_native_irq)] {irq::on_tick(timer::systick::now());return;}
    if scheduler::current_pid()==Some(0) {IDLE_TICKS.fetch_add(1,Ordering::Relaxed);}
    if case().count()>1 {
        let s=state(1);
        unsafe {
            if ptr::addr_of!((*s).waiting).read_volatile()==1 && ptr::addr_of!((*s).go).read_volatile()==0 {
                NOISE_PID.store(scheduler::current_pid().unwrap_or(usize::MAX) as u32,Ordering::Relaxed);
                NOISE_IPSR.store(ipsr(),Ordering::Relaxed);
                NOISE_CPACR.store(read(0xE000ED88),Ordering::Relaxed);
                __fp_irq_noise();
                IRQ_NOISE.fetch_add(1,Ordering::Relaxed);
                ptr::addr_of_mut!((*s).go).write_volatile(1);
            }
        }
    }
    let now=timer::systick::now();
    let mut done=case().positive();
    for i in 0..case().count() {done &= unsafe {ptr::addr_of!((*state(i)).rounds).read_volatile()}>=ROUNDS;}
    #[cfg(context_trusted_mixed)] {
        done &= mixed::complete() && IDLE_TICKS.load(Ordering::Relaxed)>0;
    }
    if done || now>1000 {
        cortex_m::interrupt::disable();
        #[cfg(context_trusted_mixed)] if done {mixed::assert_complete();}
        publish(u32::from(!done));
        log::fault_write_fmt(format_args!("FP_NATIVE_RESULT {}\r\n",u32::from(!done)));
        loop {cortex_m::asm::nop();}
    }
}

#[unsafe(no_mangle)]
extern "C" fn __wrap___cortexos_memory_fault(sp:usize,exc_return:u32)->! {
    cortex_m::interrupt::disable();
    #[cfg(context_native_boundary)] boundary::before_fault(sp,exc_return);
    #[cfg(not(context_native_boundary))]
    publish(u32::from(case().positive()));
    unsafe {__real___cortexos_memory_fault(sp,exc_return)}
}

fn publish(result:u32) {
    assert_eq!(CONTEXT_RESULT.status.compare_exchange(0,1,Ordering::AcqRel,Ordering::Acquire),Ok(0));
    let set=|i:usize,v:u32|CONTEXT_RESULT.words[i].store(v,Ordering::Relaxed);
    for (i,v) in [0x43584650,1,VARIANT,result,timer::systick::now(),ipsr(),cortex_m::register::control::read().bits(),
        read(0xE000ED88),read(0xE000EF34),IRQ_NOISE.load(Ordering::Relaxed),NOISE_PID.load(Ordering::Relaxed),
        IDLE_TICKS.load(Ordering::Relaxed)].into_iter().enumerate() {set(i,v);}
    let mut tasks=[usize::MAX;8];set(12,scheduler::list_tasks(&mut tasks) as u32);
    set(13,u32::from(cortex_m::register::primask::read().is_inactive()));
    set(14,u32::from(monitor::watchdog_enabled()));set(15,case().count() as u32);
    for index in 0..case().count() {
        let s=state(index).cast::<u32>();
        for j in 0..9 {set(16+index*9+j,unsafe {s.add(66+j).read_volatile()});}
        for j in 0..66 {set(48+index*66+j,unsafe {s.add(j).read_volatile()});}
    }
    set(43,NOISE_IPSR.load(Ordering::Relaxed));set(44,NOISE_CPACR.load(Ordering::Relaxed));
    set(45,read(0xE000ED28));set(46,read(0xE000ED2C));set(47,read(0xE000EF3C));
    CONTEXT_RESULT.status.store(2,Ordering::Release);
}
