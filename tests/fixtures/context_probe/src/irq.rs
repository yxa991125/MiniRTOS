//! Native stimulus for the existing QEMU IRQ frame/actor contract.
use crate::{board_policy, kernel, log, monitor, task::{context::startup,
    domain::{Domain, TaskSpec}, protection as gate, scheduler,
    service_policy::{Handle, MAX_SERVICE_OBJECTS, ObjectKind, Operation, PolicyBuilder}}, VARIANT};
use crate::test_memory::F411_DOMAINS;
use core::{cell::UnsafeCell, ptr, sync::atomic::{AtomicU32, Ordering}};
#[path = "../../../qemu_mpu/src/irq_case.rs"]
pub mod layout;
use layout::{Case, Packet, State, ROUNDS};

struct Shared<T>(UnsafeCell<T>);
// Single-core handoff: assembly receives raw pointers, never a live Rust borrow.
unsafe impl<T> Sync for Shared<T> {}
#[unsafe(no_mangle)]
static NATIVE_IRQ_PACKET:Shared<Packet> = Shared(UnsafeCell::new(Packet {
    before_msp:0,after_msp:0,entry_sp:0,exc_return:0,xpsr:0,active:0,ipsr:0,count:0,
    control_before:0,fp_after:[0;17],thread_parent:0,pid:0,rejected:0,expected_count:0}));
static FIRST_PACKET:Shared<[u32;30]> = Shared(UnsafeCell::new([0;30]));
static FRAMES:Shared<[[u32;26];2]> = Shared(UnsafeCell::new([[0;26];2]));
static PSP_RECORDS:Shared<[[u32;8];3]> = Shared(UnsafeCell::new([[0;8];3]));
static CHECKED:[AtomicU32;2] = [const {AtomicU32::new(0)};2];
static ROLE_IRQS:[AtomicU32;2] = [const {AtomicU32::new(0)};2];
static INITIAL:[AtomicU32;2] = [const {AtomicU32::new(0)};2];
#[repr(C)]
pub struct Store {status:AtomicU32,words:[AtomicU32;512]}
#[unsafe(no_mangle)]
pub static NATIVE_IRQ_RESULT:Store = Store {status:AtomicU32::new(0),words:[const {AtomicU32::new(0)};512]};
#[repr(C)]
pub struct Descriptor {
    header:[u32;8],domains:[[u32;4];2],entries:[unsafe extern "C" fn(usize)->!;2],
    proof:&'static Store,fault:&'static crate::task::fault::Store,packet:&'static Shared<Packet>,reserved:[u32;11],
}
const fn domain(index:usize)->[u32;4] {let d=F411_DOMAINS[index];
    [d.arena.start as u32,d.arena.size as u32,d.stack.start as u32,d.stack.size as u32]}
#[used]
#[unsafe(no_mangle)]
pub static CONTEXT_SPEC:Descriptor = Descriptor {
    header:[0x43584943,1,VARIANT,2,360,512,6,ROUNDS], domains:[domain(0),domain(1)],
    entries:[__nested_fp_entry,__nested_basic_entry], proof:&NATIVE_IRQ_RESULT,
    fault:&crate::task::fault::RECORD,packet:&NATIVE_IRQ_PACKET,reserved:[0;11],
};
const _:()=assert!(core::mem::size_of::<Descriptor>()==128);
unsafe extern "C" {
    fn __nested_fp_entry(arg:usize)->!;
    fn __nested_basic_entry(arg:usize)->!;
    fn __nested_exercise(packet:*mut Packet,mode:u32);
    static __nested_resume_begin:u8;
    static __nested_resume_end:u8;
}
fn case()->Case {Case::from_index((VARIANT-5) as u8).unwrap()}
fn read(at:usize)->u32 {unsafe {(at as *const u32).read_volatile()}}
fn write(at:usize,v:u32) {unsafe {(at as *mut u32).write_volatile(v)};cortex_m::asm::dsb();cortex_m::asm::isb();}
fn state(role:usize)->*mut State {F411_DOMAINS[role].arena.start as *mut State}
fn basepri()->u32 {let v:u32;unsafe {core::arch::asm!("mrs {0}, basepri",out(reg)v,options(nostack));}v}
fn ipsr()->u32 {let v:u32;unsafe {core::arch::asm!("mrs {0}, ipsr",out(reg)v,options(nostack));}v}

pub fn run()->! {
    assert_eq!(read(0xE000EF34)&(3<<30),1<<31);
    assert_eq!(read(0xE000ED14)&0x203,0x200);
    assert_eq!(gate::call_versioned(u32::MAX,u32::MAX,usize::MAX,usize::MAX).decode().unwrap_err().code,
               crate::task::syscall_abi::ErrorCode::WrongContext);
    for (index,entry) in [__nested_fp_entry as unsafe extern "C" fn(usize)->!,__nested_basic_entry].into_iter().enumerate() {
        let mut d=F411_DOMAINS[index]; d.permissions=if index==0 {Domain::FPU}else{0};
        unsafe {ptr::write_bytes(d.arena.start as *mut u8,0,d.arena.size);
            ptr::addr_of_mut!((*state(index)).padding).write_volatile(case().padding());}
        let stack=unsafe {core::slice::from_raw_parts_mut((d.stack.start+32) as *mut u32,(d.stack.size-32)/4)};
        let entry:fn(usize)->! = unsafe {core::mem::transmute(entry)};
        assert_eq!(scheduler::create_task_spec(TaskSpec::protected(entry,d.arena.start,stack,1,d)),Ok(index+1));
    }
    let mut policy=PolicyBuilder::<MAX_SERVICE_OBJECTS,8>::new();
    policy.define(0,ObjectKind::Clock).unwrap();
    for pid in 1..=2 {policy.grant(pid,Handle::from_raw(0xC0010700),Operation::ClockSleep).unwrap();}
    gate::install_services(policy.finish()).unwrap();
    assert!(!monitor::watchdog_enabled());
    assert!(cortex_m::register::msp::read()>0x2001E080);
    for i in 0..32 {unsafe {((0x2001E000 as *mut u32).add(i)).write_volatile(0x1A2B3C4D);}}
    let prepared=kernel::prepare_start_with_interrupts(&board_policy::POLICY).unwrap();
    write(0xE000ED04,1<<26);
    assert_ne!(read(0xE000ED04)&(1<<26),0);
    assert_eq!(crate::timer::systick::now(),0);
    log::fault_write_fmt(format_args!("IRQ_NATIVE_ARMED variant={} actors=2 watchdog=false\r\n",VARIANT));
    kernel::start_prepared(prepared)
}

#[unsafe(no_mangle)]
extern "C" fn __nested_irq_observe(sp:u32,exc_return:u32) {
    let c=case();let p=NATIVE_IRQ_PACKET.0.get();
    let before=unsafe {ptr::addr_of!((*p).before_msp).read_volatile()};
    assert_eq!(exc_return,if c.floating(){0xFFFFFFE1}else{0xFFFFFFF1});
    assert!(sp>=0x2001E080 && sp.checked_add(c.bytes()+c.padding()).is_some_and(|end|end<=0x20020000));
    assert_eq!(sp&7,0);assert_eq!(before.checked_sub(sp),Some(c.bytes()+c.padding()));
    let words=sp as *const u32;
    let xpsr=unsafe {words.add(7).read_volatile()};
    assert_eq!(xpsr&0x1FF,15);assert_ne!(xpsr&(1<<24),0);
    assert_eq!(u32::from(xpsr&(1<<9)!=0)*4,c.padding());
    assert_eq!(unsafe {words.read_volatile()},p as u32);
    assert_eq!(unsafe {words.add(1).read_volatile()},c.index as u32);
    let pc=unsafe {words.add(6).read_volatile()} as usize;
    assert!((ptr::addr_of!(__nested_resume_begin) as usize..=ptr::addr_of!(__nested_resume_end) as usize).contains(&pc));
    if c.floating() {
        for i in 0..16 {assert_eq!(unsafe {words.add(8+i).read_volatile()},layout::kernel_fp(i));}
        assert_eq!(unsafe {words.add(24).read_volatile()},0x00C00002);
    }
    let exception=ipsr();let active=read(0xE000E300)&64;
    assert_eq!((exception,active),(22,64));
    write(0xE000ED04,1<<28);
    let pending=read(0xE000ED04)&((1<<28)|(1<<26));
    assert_ne!(pending&(1<<28),0);
    assert_eq!(gate::call_versioned(u32::MAX,u32::MAX,usize::MAX,usize::MAX).decode().unwrap_err().code,
               crate::task::syscall_abi::ErrorCode::WrongContext);
    assert!(matches!(kernel::prepare_start_with_systick(),Err(startup::StartError::WrongContext)));
    assert_eq!(read(0xE000ED04)&pending,pending);
    assert_eq!(basepri(),0);assert!(cortex_m::register::primask::read().is_active());
    unsafe {
        ptr::addr_of_mut!((*p).entry_sp).write_volatile(sp);
        ptr::addr_of_mut!((*p).exc_return).write_volatile(exc_return);
        ptr::addr_of_mut!((*p).xpsr).write_volatile(xpsr);
        ptr::addr_of_mut!((*p).active).write_volatile(active);
        ptr::addr_of_mut!((*p).ipsr).write_volatile(exception);
        let old=ptr::addr_of!((*p).count).read_volatile();
        ptr::addr_of_mut!((*p).count).write_volatile(old+1);
        let rejects=ptr::addr_of!((*p).rejected).read_volatile();
        ptr::addr_of_mut!((*p).rejected).write_volatile(rejects+2);
        for i in 0..26 {
            let word=if i<c.bytes() as usize/4 {words.add(i).read_volatile()}else{0};
            (*FRAMES.0.get())[0][i]=word;
            if old==0 {(*FRAMES.0.get())[1][i]=word;}
        }
    }
}

fn check_round(role:usize) {
    let s=unsafe {ptr::read_volatile(state(role))};let old=CHECKED[role].load(Ordering::Relaxed);
    if s.rounds==old {return;}
    assert_eq!(s.rounds,old+1);
    let control=if role==0 {7}else{3};
    assert_eq!((s.initial_control,s.control,s.argument),(control,control,F411_DOMAINS[role].arena.start as u32));
    assert!(s.initial.iter().all(|&r|r==0));
    for (i,&r) in s.actual.iter().enumerate() {assert_eq!(r,layout::gpr(role as u32+1,i));}
    assert_eq!((s.status,s.forged),(0,u32::MAX));assert_eq!(s.padding,0x80000000|case().padding());
    if role==0 {
        assert!(s.initial_fp.iter().all(|&r|r==0));
        for i in 0..32 {assert_eq!(s.actual_fp[i],layout::fp(i));}
        assert_eq!(s.actual_fp[32],0x00400001);
    }
    CHECKED[role].store(s.rounds,Ordering::Release);
}

pub fn on_tick(now:u32) {
    assert!(startup::completed());assert_eq!(basepri(),0);
    for role in 0..2 {check_round(role);}
    let c=case();let p=NATIVE_IRQ_PACKET.0.get();
    let parent=read(0xE000ED04)&(1<<11)!=0;
    let pid=if parent {scheduler::current_pid().unwrap_or(0)}else{0};
    let old=unsafe {ptr::addr_of!((*p).count).read_volatile()};
    unsafe {
        ptr::addr_of_mut!((*p).thread_parent).write_volatile(parent as u32);
        ptr::addr_of_mut!((*p).pid).write_volatile(pid as u32);
        ptr::addr_of_mut!((*p).expected_count).write_volatile(old+1);
        __nested_exercise(p,c.index as u32);
    }
    let packet=unsafe {ptr::read_volatile(p)};
    assert_eq!(packet.count,old+1);assert_eq!(packet.before_msp,packet.after_msp);
    if old==0 {unsafe {ptr::copy_nonoverlapping(p.cast::<u32>(),FIRST_PACKET.0.get().cast::<u32>(),30);}}
    assert_eq!(read(0xE000E300)&64,0);assert_eq!(read(0xE000ED28),0);
    if c.floating() {
        for i in 0..16 {assert_eq!(packet.fp_after[i],layout::kernel_fp(i));}
        assert_eq!(packet.fp_after[16],0x00C00002);
    }
    if (1..=2).contains(&pid) {
        let role=pid-1;let sp=cortex_m::register::psp::read() as usize;
        let bytes=if role==0 {104}else{32};
        assert!(F411_DOMAINS[role].stack_contains(sp,bytes));
        let xpsr=read(sp+28);assert_eq!(xpsr&0x1FF,0);
        let padding=u32::from(xpsr&(1<<9)!=0)*4;
        assert!(F411_DOMAINS[role].stack_contains(sp,bytes+padding as usize));
        let initialized=unsafe {ptr::addr_of!((*state(role)).padding).read_volatile()}&0x80000000!=0;
        let evidence=[sp as u32,bytes as u32,xpsr,padding,u32::from(initialized),pid as u32,read(0xE000ED88),1];
        unsafe {(*PSP_RECORDS.0.get())[role]=evidence;if old==0 {(*PSP_RECORDS.0.get())[2]=evidence;}}
        if initialized {
            assert_eq!(padding,c.padding());ROLE_IRQS[role].fetch_add(1,Ordering::Relaxed);
            unsafe {let q=ptr::addr_of_mut!((*state(role)).irq_seen);q.write_volatile(q.read_volatile()+1);}
        } else {INITIAL[role].fetch_add(1,Ordering::Relaxed);}
    }
    if CHECKED.iter().all(|v|v.load(Ordering::Acquire)>=ROUNDS) {
        assert!(INITIAL[0].load(Ordering::Relaxed)>=1);
        assert!(ROLE_IRQS.iter().all(|v|v.load(Ordering::Relaxed)>=ROUNDS));
        assert_eq!(packet.rejected,packet.count*2);
        for i in 0..32 {assert_eq!(read(0x2001E000+i*4),0x1A2B3C4D);}
        assert!(scheduler::trace_counters().context_switches>=ROUNDS*2);
        cortex_m::interrupt::disable();publish(now);
        log::fault_write_fmt(format_args!("IRQ_NATIVE_RESULT 0\r\n"));
        loop {cortex_m::asm::nop();}
    }
    assert!(now<10_000);
}

fn publish(now:u32) {
    assert_eq!(NATIVE_IRQ_RESULT.status.compare_exchange(0,1,Ordering::AcqRel,Ordering::Acquire),Ok(0));
    let set=|i:usize,v:u32|NATIVE_IRQ_RESULT.words[i].store(v,Ordering::Relaxed);
    let mut tasks=[usize::MAX;8];let task_count=scheduler::list_tasks(&mut tasks);
    let header=[0x43584952,1,VARIANT,0,now,ipsr(),cortex_m::register::control::read().bits(),
        u32::from(cortex_m::register::primask::read().is_inactive()),basepri(),u32::from(monitor::watchdog_enabled()),
        2,task_count as u32,CHECKED[0].load(Ordering::Relaxed),CHECKED[1].load(Ordering::Relaxed),
        ROLE_IRQS[0].load(Ordering::Relaxed),ROLE_IRQS[1].load(Ordering::Relaxed),
        INITIAL[0].load(Ordering::Relaxed),INITIAL[1].load(Ordering::Relaxed),1,case().index as u32,
        read(0xE000ED28),read(0xE000ED2C),read(0xE000ED88),read(0xE000EF34),
        cortex_m::register::psp::read(),cortex_m::register::msp::read(),read(0xE000E300),
        read(0xE000EDFC),read(0xE000ED14),1,6,4];
    for (i,v) in header.into_iter().enumerate() {set(i,v);}
    for (offset,pointer,count) in [(32,NATIVE_IRQ_PACKET.0.get().cast::<u32>(),30),
        (62,FIRST_PACKET.0.get().cast::<u32>(),30),(92,state(0).cast::<u32>(),90),(182,state(1).cast::<u32>(),90),
        (272,0x2001E000 as *mut u32,32),(304,PSP_RECORDS.0.get().cast::<u32>(),24),
        (328,FRAMES.0.get().cast::<u32>(),52)] {
        for i in 0..count {set(offset+i,unsafe {pointer.add(i).read_volatile()});}
    }
    NATIVE_IRQ_RESULT.status.store(2,Ordering::Release);
}
