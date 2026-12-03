//! Hardware IRQ preemption of the production SysTick, with explicit test actors.
use crate::{kernel, task::{context::startup, domain::{Domain, F411_DOMAINS, TaskSpec},
    protection as gate, scheduler, service_policy::{Handle, MAX_SERVICE_OBJECTS, ObjectKind, Operation, PolicyBuilder}}};
use core::{cell::UnsafeCell, ptr, sync::atomic::{AtomicU32, Ordering}};
use cortex_m_semihosting::hprintln;
#[path = "irq_case.rs"]
mod layout;
use layout::{Case,Packet,State,ROUNDS};
struct Shared(UnsafeCell<Packet>);
// One core; volatile packet fields are handed from SysTick to its nested IRQ.
// No Rust reference into this packet survives the assembly handoff.
unsafe impl Sync for Shared {}
static PACKET:Shared=Shared(UnsafeCell::new(Packet {before_msp:0,after_msp:0,entry_sp:0,
    exc_return:0,xpsr:0,active:0,ipsr:0,count:0,control_before:0,fp_after:[0;17],
    thread_parent:0,pid:0,rejected:0,expected_count:0}));
static SELECTED:AtomicU32=AtomicU32::new(u32::MAX);
static CHECKED:[AtomicU32;2]=[const {AtomicU32::new(0)};2];
static ROLE_IRQS:[AtomicU32;2]=[const {AtomicU32::new(0)};2];
static INITIAL:[AtomicU32;2]=[const {AtomicU32::new(0)};2];
const PENDING:u32=(1<<28)|(1<<26);
static POLICY:startup::InterruptPolicy=startup::InterruptPolicy {implemented_bits:8,
    irqs:&[startup::IrqPriority{number:37,priority:0}]};
fn read(address:usize)->u32 {unsafe {(address as *const u32).read_volatile()}}
fn write(address:usize,value:u32) {unsafe {(address as *mut u32).write_volatile(value)};cortex_m::asm::dsb();cortex_m::asm::isb();}
fn selected()->Case {Case::from_index(SELECTED.load(Ordering::Acquire) as u8).unwrap()}
fn state(role:usize)->*mut State {F411_DOMAINS[role].arena.start as *mut State}
fn basepri()->u32 {let value:u32;unsafe {core::arch::asm!("mrs {0}, basepri",out(reg)value,options(nostack));}value}
unsafe extern "C" {
    fn __nested_fp_entry(arg:usize)->!;
    fn __nested_basic_entry(arg:usize)->!;
    fn __nested_exercise(packet:*mut Packet,mode:u32);
    static __nested_resume_begin:u8;
    static __nested_resume_end:u8;
}

pub fn run()->! {
    let mut text=[0;48];let mut command=[text.as_mut_ptr() as usize,text.len()];
    assert_eq!(unsafe {cortex_m_semihosting::syscall1(cortex_m_semihosting::nr::GET_CMDLINE,command.as_mut_ptr() as usize)},0);
    assert_eq!(command[0],text.as_mut_ptr() as usize);
    assert!(command[1]<text.len() && text[command[1]]==0);
    let case=Case::parse(&text[..command[1]]).expect("invalid IRQ selector");
    SELECTED.store(case.index as u32,Ordering::Release);
    assert_eq!(read(0xE000EF34)&(3<<30),1<<31,"requires eager FP stacking");
    assert_eq!(read(0xE000ED14)&(1<<9),1<<9,"requires STKALIGN");
    assert_eq!(read(0xE000E104),0);
    let ipr=(0xE000E400usize+37) as *mut u8;
    unsafe {ipr.write_volatile(0xFF);assert_eq!(ipr.read_volatile(),0xFF,"QEMU priority model unsupported");ipr.write_volatile(0);}
    startup::configure_irqs(8,POLICY.irqs).unwrap();
    write(0xE000E104,1<<5);
    let reply=gate::call_versioned(u32::MAX,u32::MAX,usize::MAX,usize::MAX);
    assert_eq!(reply.decode().unwrap_err().code,crate::task::syscall_abi::ErrorCode::WrongContext);
    for (index,entry) in [__nested_fp_entry as unsafe extern "C" fn(usize)->!,__nested_basic_entry].into_iter().enumerate() {
        let mut domain=F411_DOMAINS[index];
        if index==0 {domain.permissions=Domain::FPU;}
        unsafe {
            ptr::write_bytes(domain.arena.start as *mut u8,0,domain.arena.size);
            ptr::addr_of_mut!((*state(index)).padding).write_volatile(case.padding());
        }
        let stack=unsafe {core::slice::from_raw_parts_mut((domain.stack.start+32) as *mut u32,(domain.stack.size-32)/4)};
        let entry:fn(usize)->! = unsafe {core::mem::transmute(entry)};
        assert_eq!(scheduler::create_task_spec(TaskSpec::protected(entry,domain.arena.start,stack,1,domain)),Ok(index+1));
    }
    let mut policy=PolicyBuilder::<MAX_SERVICE_OBJECTS,8>::new();
    let clock=Handle::from_raw(0xC0010700);
    policy.define(0,ObjectKind::Clock).unwrap();
    for pid in 1..=2 {policy.grant(pid,clock,Operation::ClockSleep).unwrap();}
    gate::install_services(policy.finish()).unwrap();
    assert!(cortex_m::register::msp::read()>0x2001E080);
    for i in 0..32 {unsafe {((0x2001E000 as *mut u32).add(i)).write_volatile(0x1A2B_3C4D);}}
    let prepared=startup::prepare_with_interrupts(&POLICY).unwrap();
    // Force a real tail-chain before the first task's first instruction. Its
    // constructed frame has no runtime padding yet, even in padded cases.
    write(0xE000ED04,1<<26);
    assert_ne!(read(0xE000ED04)&(1<<26),0);
    assert_eq!(crate::timer::systick::now(),0);
    hprintln!("IRQ_CONTEXT_ARMED index={} name={} irq=37 priority_bits=8 actors=2 prototype_permissions=0",case.index,case.name());
    scheduler::start_prepared(prepared)
}

#[unsafe(no_mangle)]
extern "C" fn __nested_irq_observe(sp:u32,exc_return:u32) {
    let case=selected();let p=PACKET.0.get();
    let before=unsafe {ptr::addr_of!((*p).before_msp).read_volatile()};
    assert_eq!(exc_return,if case.floating(){0xFFFFFFE1}else{0xFFFFFFF1});
    assert!(sp>=0x2001E080 && sp.checked_add(case.bytes()+case.padding()).is_some_and(|end|end<=0x20020000));
    assert_eq!(sp&7,0);
    assert_eq!(before.checked_sub(sp),Some(case.bytes()+case.padding()));
    let words=sp as *const u32;
    let xpsr=unsafe {words.add(7).read_volatile()};
    assert_eq!(xpsr&0x1FF,15);
    assert_eq!(u32::from(xpsr&(1<<9)!=0)*4,case.padding());
    assert_eq!(unsafe {words.read_volatile()},p as u32);
    assert_eq!(unsafe {words.add(1).read_volatile()},case.index as u32);
    let pc=unsafe {words.add(6).read_volatile()} as usize;
    assert!((ptr::addr_of!(__nested_resume_begin) as usize..=ptr::addr_of!(__nested_resume_end) as usize).contains(&pc));
    if case.floating() {
        for i in 0..16 {assert_eq!(unsafe {words.add(8+i).read_volatile()},layout::kernel_fp(i));}
        assert_eq!(unsafe {words.add(24).read_volatile()},0x00C00002);
    }
    let exception:u32;unsafe {core::arch::asm!("mrs {0}, ipsr",out(reg)exception,options(nostack));}
    let active=read(0xE000E304)&(1<<5);
    assert_eq!((exception,active),(53,1<<5));
    // PendSV cannot run inside this higher-priority IRQ. Require a real old
    // request to survive; a fresh SysTick may legitimately pend during checks.
    write(0xE000ED04,1<<28);
    let pending=read(0xE000ED04)&PENDING;
    assert_ne!(pending&(1<<28),0);
    let reply=gate::call_versioned(u32::MAX,u32::MAX,usize::MAX,usize::MAX);
    assert_eq!(reply.decode().unwrap_err().code,crate::task::syscall_abi::ErrorCode::WrongContext);
    assert!(matches!(kernel::prepare_start_with_systick(),Err(startup::StartError::WrongContext)));
    assert_eq!(read(0xE000ED04)&pending,pending);
    assert_eq!(basepri(),0);
    assert!(cortex_m::register::primask::read().is_active());
    unsafe {
        ptr::addr_of_mut!((*p).entry_sp).write_volatile(sp);
        ptr::addr_of_mut!((*p).exc_return).write_volatile(exc_return);
        ptr::addr_of_mut!((*p).xpsr).write_volatile(xpsr);
        ptr::addr_of_mut!((*p).active).write_volatile(active);
        ptr::addr_of_mut!((*p).ipsr).write_volatile(exception);
        let count=ptr::addr_of!((*p).count).read_volatile();
        ptr::addr_of_mut!((*p).count).write_volatile(count+1);
        let rejects=ptr::addr_of!((*p).rejected).read_volatile();
        ptr::addr_of_mut!((*p).rejected).write_volatile(rejects+2);
    }
}

fn check_round(role:usize) {
    let s=unsafe {ptr::read_volatile(state(role))};
    let old=CHECKED[role].load(Ordering::Relaxed);
    if s.rounds==old {return;}
    assert_eq!(s.rounds,old+1,"a context round was not checked");
    let control=if role==0 {7}else{3};
    assert_eq!((s.initial_control,s.control,s.argument),(control,control,F411_DOMAINS[role].arena.start as u32));
    assert!(s.initial.iter().all(|&r|r==0));
    for (i,&register) in s.actual.iter().enumerate(){assert_eq!(register,layout::gpr(role as u32+1,i));}
    assert_eq!((s.status,s.forged),(0,u32::MAX));
    assert_eq!(s.padding,0x80000000|selected().padding());
    if role==0 {
        assert!(s.initial_fp.iter().all(|&r|r==0));
        for i in 0..32 {assert_eq!(s.actual_fp[i],layout::fp(i));}
        assert_eq!(s.actual_fp[32],0x00400001);
    }
    CHECKED[role].store(s.rounds,Ordering::Release);
}
pub fn on_tick(now:u32) {
    if SELECTED.load(Ordering::Acquire)==u32::MAX {return;}
    assert!(startup::completed());assert_eq!(basepri(),0);
    for role in 0..2 {check_round(role);}
    let case=selected();let p=PACKET.0.get();
    let parent=read(0xE000ED04)&(1<<11)!=0;
    let pid=if parent {scheduler::current_pid().unwrap_or(0)}else{0};
    let old=unsafe {ptr::addr_of!((*p).count).read_volatile()};
    unsafe {
        ptr::addr_of_mut!((*p).thread_parent).write_volatile(parent as u32);
        ptr::addr_of_mut!((*p).pid).write_volatile(pid as u32);
        ptr::addr_of_mut!((*p).expected_count).write_volatile(old+1);
        __nested_exercise(p,case.index as u32);
    }
    let packet=unsafe {ptr::read_volatile(p)};
    assert_eq!(packet.count,old+1,"real IRQ did not preempt SysTick");
    assert_eq!(packet.before_msp,packet.after_msp);
    if old==0 {
        hprintln!("IRQ_CONTEXT_FRAME index={} before={:#x} entry={:#x} after={:#x} exc_return={:#x} xpsr={:#x} ipsr={} active={} parent_thread={} pid={}",
            case.index,packet.before_msp,packet.entry_sp,packet.after_msp,packet.exc_return,packet.xpsr,packet.ipsr,packet.active,packet.thread_parent,packet.pid);
    }
    assert_eq!(read(0xE000E304)&(1<<5),0);
    assert_eq!(read(0xE000ED28),0);
    if case.floating() {
        for i in 0..16 {assert_eq!(packet.fp_after[i],layout::kernel_fp(i));}
        assert_eq!(packet.fp_after[16],0x00C00002);
    }
    if (1..=2).contains(&pid) {
        let role=pid-1;let sp=cortex_m::register::psp::read() as usize;
        let bytes=if role==0 {104}else{32};
        assert!(F411_DOMAINS[role].stack_contains(sp,bytes));
        let xpsr=read(sp+28);
        assert_eq!(xpsr&0x1FF,0);
        let actual_padding=u32::from(xpsr&(1<<9)!=0)*4;
        assert!(F411_DOMAINS[role].stack_contains(sp,bytes+actual_padding as usize));
        let initialized=unsafe {ptr::addr_of!((*state(role)).padding).read_volatile()}&0x80000000!=0;
        if initialized {
            assert_eq!(actual_padding,case.padding());
            ROLE_IRQS[role].fetch_add(1,Ordering::Relaxed);
            unsafe {let q=ptr::addr_of_mut!((*state(role)).irq_seen);q.write_volatile(q.read_volatile()+1);}
        } else {INITIAL[role].fetch_add(1,Ordering::Relaxed);}
    }
    let checked=core::array::from_fn::<_,2,_>(|i|CHECKED[i].load(Ordering::Acquire));
    if checked.iter().all(|&n|n>=ROUNDS) {
        let irqs=core::array::from_fn::<_,2,_>(|i|ROLE_IRQS[i].load(Ordering::Acquire));
        let initial=core::array::from_fn::<_,2,_>(|i|INITIAL[i].load(Ordering::Acquire));
        assert!(initial[0]>=1,"initial pending SysTick was lost");
        assert!(irqs.iter().all(|&n|n>=ROUNDS));
        assert_eq!(packet.rejected,packet.count*2);
        for i in 0..32 {assert_eq!(read(0x2001E000+i*4),0x1A2B3C4D);}
        assert!(scheduler::trace_counters().context_switches>=ROUNDS*2);
        hprintln!("IRQ_CONTEXT_RESULT index={} name={} irq=37 handler_bytes={} padding={} fp_rounds={} basic_rounds={} fp_irqs={} basic_irqs={} initial_fp={} initial_basic={} nested={} handler_denied={} trusted_denied=1 gpr_errors=0 fp_errors=0 cfsr=0 guard=true valid=true",
            case.index,case.name(),case.bytes(),case.padding(),checked[0],checked[1],irqs[0],irqs[1],initial[0],initial[1],packet.count,packet.rejected);
        hprintln!("PASS MPU case=irq-context nested=true");
        crate::finish(true);
    }
    assert!(now<10_000,"context actors failed to progress");
}
