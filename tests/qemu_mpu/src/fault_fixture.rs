//! Real exception/record/logger paths; fixed test transport, not physical UART HIL.
use crate::task::{domain::{F411_DOMAINS, Domain, TaskSpec}, fault, scheduler};
use core::{arch::naked_asm, sync::atomic::{AtomicU32, Ordering}};
use cortex_m_semihosting::hprintln;
#[path = "fault_case.rs"]
mod cases;
#[path = "../../../crates/cortexos-bsp/src/fault_uart.rs"]
mod fault_uart;
#[path = "../../../crates/cortexos-bsp/src/usart_v1.rs"]
mod uart_regs;
use cases::Case;
#[path = "pendsv_boundary_fixture.rs"]
mod boundary;
static SELECTED:AtomicU32=AtomicU32::new(u32::MAX);
static CALLS:AtomicU32=AtomicU32::new(0);
static READS:AtomicU32=AtomicU32::new(0);
static WRITES:AtomicU32=AtomicU32::new(0);
static TEXT:[AtomicU32;512]=[const {AtomicU32::new(0)};512];
static FAULT_TICK:AtomicU32=AtomicU32::new(0);
static ORIGINAL_SP:AtomicU32=AtomicU32::new(0);
static ORIGINAL_RETURN:AtomicU32=AtomicU32::new(0);
static NMI_BEFORE:[AtomicU32;18]=[const {AtomicU32::new(0)};18];
static NMI_PREVIOUS_MSP:AtomicU32=AtomicU32::new(0);
fn selected()->Case {Case::from_index(SELECTED.load(Ordering::Acquire) as u8).unwrap()}

unsafe extern "C" {
    fn __real___cortexos_memory_fault(sp:usize,exc_return:u32)->!;
}
// Only the fault-matrix ELF wraps the production collector. The real exception
// still enters through fault.S; injected arguments are never dereferenced here.
#[unsafe(no_mangle)]
pub extern "C" fn __wrap___cortexos_memory_fault(sp:usize,exc_return:u32)->! {
    ORIGINAL_SP.store(sp as u32,Ordering::Release);
    ORIGINAL_RETURN.store(exc_return,Ordering::Release);
    let stack=F411_DOMAINS[0].stack;
    let (supplied_sp,supplied_return)=selected().fault_arguments(sp as u32,exc_return,(stack.start+stack.size) as u32);
    unsafe {__real___cortexos_memory_fault(supplied_sp as usize,supplied_return)}
}

pub fn run()->! {
    let mut buffer=[0;48];
    let mut command=[buffer.as_mut_ptr() as usize,buffer.len()];
    assert_eq!(unsafe {cortex_m_semihosting::syscall1(cortex_m_semihosting::nr::GET_CMDLINE,
        command.as_mut_ptr() as usize)},0);
    assert_eq!(command[0],buffer.as_mut_ptr() as usize);
    assert!(command[1]<buffer.len() && buffer[command[1]]==0);
    let case=Case::parse(&buffer[..command[1]]).expect("invalid fault selector");
    SELECTED.store(case as u32,Ordering::Release);
    if case.pendsv() { boundary::run(case); }
    assert!(cortex_m::register::msp::read()>0x2001E080);
    for i in 0..32 {unsafe {((0x2001E000 as *mut u32).add(i)).write_volatile(0xFA17_CAFE);}}
    let domain=F411_DOMAINS[0];
    let stack=unsafe {core::slice::from_raw_parts_mut((domain.stack.start+Domain::GUARD_BYTES) as *mut u32,
        (domain.stack.size-Domain::GUARD_BYTES)/4)};
    let entry:fn(usize)->! = unsafe {core::mem::transmute(protected_entry as extern "C" fn(usize)->!)};
    let spec=if case.trusted() {TaskSpec::trusted(trusted_entry,case as usize,stack,1)}
        else {TaskSpec::protected(entry,case as usize,stack,1,domain)};
    assert_eq!(scheduler::create_task_spec(spec),Ok(1));
    assert!(fault::RECORD.snapshot().is_none());
    if case==Case::StaleAddresses {
        unsafe {
            assert_eq!((0xE000ED28 as *const u32).read_volatile(),0);
            (0xE000ED34 as *mut u32).write_volatile(cases::STALE_MMFAR);
            (0xE000ED38 as *mut u32).write_volatile(cases::STALE_BFAR);
        }
        cortex_m::asm::dsb();cortex_m::asm::isb();
    }
    FAULT_TICK.store(crate::timer::systick::now(),Ordering::Release);
    hprintln!("FAULT_MATRIX_ARMED index={} name={} trusted={} watchdog=false",case as u8,case.name(),case.trusted());
    if case==Case::ThreadMsp {thread_deep_msp();}
    scheduler::start_first_task_with_systick()
}
#[unsafe(naked)]
extern "C" fn protected_entry(_:usize)->! {
    naked_asm!(
        "cmp r0, #1", "beq 2f",
        ".global __fault_usage_pc", "__fault_usage_pc:", "udf #0", "b .",
        "2:", "ldr r0, =0x20016010", "mov sp, r0", "svc 1", "b .",
    );
}
fn trusted_entry(_:usize)->! {
    if selected()==Case::BusPrecise {bus_fault();}
    if selected()==Case::HandlerMsp {
        unsafe {
            (0xE000E104 as *mut u32).write_volatile(1<<5);
            (0xE000E204 as *mut u32).write_volatile(1<<5);
        }
        cortex_m::asm::dsb();cortex_m::asm::isb();
        loop {cortex_m::asm::nop();}
    }
    if selected()==Case::TableHeld {scheduler::fault_with_borrowed_tasks();}
    assert_eq!(selected(),Case::LoggerHeld);
    crate::production_log::with_logger(|_|trusted_fault());
    panic!("fault unexpectedly returned");
}

#[unsafe(naked)]
extern "C" fn thread_deep_msp()->! {
    naked_asm!("cpsid i","ldr r2, ={deep}","msr msp, r2","movs r2, #0",
        "msr control, r2","isb","udf #0","b .",deep=const cases::DEEP_MSP);
}

#[unsafe(naked)]
#[unsafe(no_mangle)]
extern "C" fn DefaultHandler()->! {
    naked_asm!("mrs r3, ipsr","cmp r3, #2","bne 2f",
        "ldr r2, ={selected}","ldr r2, [r2]","cmp r2, #18","bne .",
        "mrs r0, msp","mov r1, lr","b {observe}",
        "2:","cmp r3, #53","bne .",
        "cpsid i","ldr r2, ={deep}","msr msp, r2","isb","udf #0","b .",
        deep=const cases::DEEP_MSP,selected=sym SELECTED,observe=sym observe_nmi);
}

fn record_words(record:fault::Record)->[u32;18] {
    let r=record.registers;
    [fault::MAGIC,fault::VERSION,record.valid,r.exception,r.cfsr,r.hfsr,
        record.exc_return,record.frame_sp,r.control,record.pid,record.arena[0],
        record.arena[1],record.arena[2],r.mmfar,r.bfar,record.pc,r.msp,r.psp]
}

#[unsafe(naked)]
extern "C" fn request_nmi()->! {
    naked_asm!("mrs r2, msp","ldr r3, ={saved}","str r2, [r3]",
        "ldr r0, =0xE000ED04","ldr r1, =0x80000000",
        ".global __fault_nmi_request_start","__fault_nmi_request_start:",
        "str r1, [r0]","dsb","isb",
        ".global __fault_nmi_request_end","__fault_nmi_request_end:",
        "udf #0","b .",saved=sym NMI_PREVIOUS_MSP);
}

extern "C" fn observe_nmi(frame:usize,exc_return:u32)->! {
    assert_eq!(selected(),Case::NmiPublished);
    let ipsr:u32;let primask:u32;let faultmask:u32;
    unsafe {core::arch::asm!("mrs {0}, ipsr","mrs {1}, primask","mrs {2}, faultmask",
        out(reg) ipsr,out(reg) primask,out(reg) faultmask,options(nostack));}
    assert_eq!((ipsr,primask,faultmask,exc_return),(2,1,0,0xFFFFFFF1));
    assert!(frame>=0x2001E080 && frame.checked_add(32).unwrap()<=0x20020000 && frame&7==0);
    let previous=NMI_PREVIOUS_MSP.load(Ordering::Acquire);
    assert_eq!(frame+32,previous as usize);
    let parent=unsafe {((frame+28) as *const u32).read_volatile()};
    let pc=unsafe {((frame+24) as *const u32).read_volatile()};
    unsafe extern "C" {static __fault_nmi_request_start:u8;static __fault_nmi_request_end:u8;}
    let low=core::ptr::addr_of!(__fault_nmi_request_start) as u32;
    let high=core::ptr::addr_of!(__fault_nmi_request_end) as u32;
    assert_eq!(parent&0x1ff,6);
    assert_eq!(parent&(1<<9),0);
    assert!(low<=pc && pc<=high && pc&1==0);
    let record=fault::RECORD.snapshot().expect("NMI must not expose an incomplete record");
    for (before,after) in NMI_BEFORE.iter().zip(record_words(record)) {
        assert_eq!(before.load(Ordering::Acquire),after);
    }
    assert!(fault::RECORD.claim().is_none());
    assert_eq!(fault::RECORD.snapshot(),Some(record));
    assert_eq!((record.registers.exception,record.registers.cfsr,record.registers.hfsr,record.valid,record.pid),
        (6,0x10000,0,19,1));
    assert_eq!(record.exc_return,0xFFFFFFFD);
    assert_eq!(record.pc&!1,core::ptr::addr_of!(__fault_usage_pc) as u32&!1);
    assert_eq!(crate::timer::systick::now(),FAULT_TICK.load(Ordering::Acquire));
    assert_eq!(crate::health_io::app_stats().4,0);
    assert_eq!((CALLS.load(Ordering::Acquire),READS.load(Ordering::Acquire),WRITES.load(Ordering::Acquire)),(1,0,0));
    for i in 0..32 {assert_eq!(unsafe {((0x2001E000 as *const u32).add(i)).read_volatile()},0xFA17_CAFE);}
    hprintln!("FAULT_NMI_RESULT index=18 exception=2 parent_exception=6 exc_return=0xfffffff1 frame={:#x} previous_msp={:#x} stacked_pc={:#x} request_low={:#x} request_high={:#x} primask=1 faultmask=0 words=18 record_same=true claim_denied=true canary=true tick=0 feeds=0 test_observer=true valid=true",
        frame,previous,pc,low,high);
    hprintln!("FAULT_MATRIX_RESULT index=18 name=nmi-published exception=6 cfsr=0x10000 hfsr=0x0 valid_flags=19 pc_known=true calls=1 polls=0 writes=0 record_bytes=76 tick=0 feeds=0 diagnostic_returned=false immutable=true nmi_nested=true test_observer=true valid=true");
    hprintln!("PASS MPU case=fault-matrix expected-fault=18");
    crate::finish(true)
}
#[unsafe(naked)]
pub extern "C" fn trusted_fault()->! {
    naked_asm!(".global __fault_trusted_pc","__fault_trusted_pc:","udf #0","b .");
}
#[unsafe(naked)]
extern "C" fn bus_fault()->! {
    naked_asm!("ldr r0, ={target}",
        ".global __fault_bus_pc","__fault_bus_pc:","ldr r1, [r0]",
        "udf #0","b .",target=const cases::BUS_TARGET);
}
unsafe extern "C" {static __fault_usage_pc:u8;static __fault_trusted_pc:u8;static __fault_bus_pc:u8;}

pub fn forbidden_boot_write(_: &[u8]) {
    hprintln!("FAIL fault used unbounded boot UART");
    crate::finish(false);
}
pub fn write_bytes(bytes:&[u8],remaining:&mut u32)->bool {
    CALLS.fetch_add(1,Ordering::Relaxed);
    // The RAM record must already be committed, even if the transport is absent.
    assert!(fault::RECORD.snapshot().is_some());
    if selected()==Case::NmiPublished {
        let record=fault::RECORD.snapshot().unwrap();
        for (saved,word) in NMI_BEFORE.iter().zip(record_words(record)) {saved.store(word,Ordering::Release);}
        hprintln!("FAULT_NMI_ARMED index=18 parent_exception=6 record_ready=true words=18 primask=1 test_observer=true");
        request_nmi();
    }
    if selected()==Case::UartDisabled {
        // Actual QEMU registers, no HAL or fabricated ready bit.
        assert_eq!(unsafe {(0x40023840 as *const u32).read_volatile()}&(1<<17),0);
        return fault_uart::write_with(&mut fault_uart::Port::<0x4000_4400, {1 << 17}>, bytes, remaining);
    }
    struct Port {busy:bool,reads:u32,writes:u32}
    impl fault_uart::Registers for Port {
        fn enabled(&mut self)->bool {true}
        fn status(&mut self)->u32 {self.reads+=1;if self.busy {0}else{0xC0}}
        fn write(&mut self,byte:u8){
            let index=WRITES.load(Ordering::Relaxed)+self.writes;
            assert!((index as usize)<TEXT.len());
            TEXT[index as usize].store(byte as u32,Ordering::Relaxed);
            self.writes+=1;
        }
    }
    let mut io=Port{busy:selected()==Case::UartBusy,reads:0,writes:0};
    let result=fault_uart::write_with(&mut io,bytes,remaining);
    READS.fetch_add(io.reads,Ordering::Relaxed);
    WRITES.fetch_add(io.writes,Ordering::Relaxed);
    result
}

pub fn verify()->! {
    let case=selected();
    if case.pendsv() { boundary::verify_rejection(case); }
    let record=fault::RECORD.snapshot().expect("first fault not published");
    let r=record.registers;
    assert!((0x2001E000..0x20020000).contains(&r.msp) && r.msp&7==0);
    for i in 0..32 {assert_eq!(unsafe {((0x2001E000 as *const u32).add(i)).read_volatile()},0xFA17_CAFE);}
    assert!(cortex_m::register::primask::read().is_inactive());
    assert_eq!(record.pid,if case==Case::ThreadMsp {u32::MAX}else{1});
    assert_eq!(record.valid&fault::PID,if case==Case::ThreadMsp {0}else{fault::PID});
    assert!(fault::RECORD.claim().is_none());
    assert_eq!(fault::RECORD.snapshot(),Some(record));
    if let Some(exc)=case.msp_return() {
        assert_eq!(record.exc_return,exc);
        assert_eq!(record.frame_sp,cases::DEEP_FRAME);
        assert!(r.msp>0x2001F000);
        assert_eq!(record.valid&fault::PC,0);
        let active=unsafe {(0xE000E304 as *const u32).read_volatile()}&(1<<5);
        assert_eq!(active,if case==Case::HandlerMsp {1<<5}else{0});
        unsafe extern "C" {static _stack_start:u8;}
        let top=core::ptr::addr_of!(_stack_start) as u32;
        assert_eq!(top,0x20020000);
        hprintln!("FAULT_MSP_REBASE_RESULT index={} original_frame={:#x} exc_return={:#x} sampled_msp={:#x} linked_top={:#x} active_irq={} valid=true",
            case as u8,record.frame_sp,record.exc_return,r.msp,top,active);
    } else if case.injected() {
        let sp=ORIGINAL_SP.load(Ordering::Acquire);
        let exc=ORIGINAL_RETURN.load(Ordering::Acquire);
        assert_eq!(exc,0xFFFFFFFD);
        assert_eq!(r.psp,sp);
        assert_eq!(sp&7,0);
        assert_eq!(fault::thread_frame_bytes(exc,r.cfsr),Some(32));
        assert!(F411_DOMAINS[0].stack_contains(sp as usize,32));
        assert_eq!(record.valid,fault::PID|fault::DOMAIN);
        assert_eq!(record.pc,0);
        let stack=F411_DOMAINS[0].stack;
        assert_eq!((record.frame_sp,record.exc_return),case.fault_arguments(sp,exc,(stack.start+stack.size) as u32));
        // Only read the authentic, fully bounded CPU frame, never supplied_sp.
        let original_pc=unsafe {((sp+24) as *const u32).read_volatile()};
        assert_eq!(original_pc,core::ptr::addr_of!(__fault_usage_pc) as u32&!1);
        hprintln!("FAULT_CONTEXT_RESULT index={} original_sp={:#x} supplied_sp={:#x} original_return={:#x} supplied_return={:#x} original_pc={:#x} trusted_injection=true pc_known=false valid=true",
            case as u8,sp,record.frame_sp,exc,record.exc_return,original_pc);
    } else {
        assert!(matches!(record.exc_return,0xFFFFFFFD|0xFFFFFFED));
        assert_eq!(record.frame_sp,r.psp);
    }
    if case==Case::BusPrecise {
        assert_eq!(r.bfar,cases::BUS_TARGET);
        assert_ne!(record.valid&fault::BUS_ADDRESS,0);
    } else {
        assert_eq!(r.bfar,0);
        assert_eq!(record.valid&fault::BUS_ADDRESS,0);
    }
    assert_eq!(crate::timer::systick::now(),FAULT_TICK.load(Ordering::Acquire));
    assert_eq!(crate::health_io::app_stats().4,0);
    if case.trusted() {
        assert_eq!((r.exception,r.hfsr,r.cfsr),if case==Case::BusPrecise {(5,0,0x8200)}else{(3,0x40000000,0x10000)});
        assert_eq!(record.valid&fault::DOMAIN,0);
    } else {
        assert_eq!(record.arena,[F411_DOMAINS[0].arena.start as u32,32768,0]);
        assert_ne!(record.valid&fault::DOMAIN,0);
    }
    if case==Case::BusPrecise {
        assert_eq!((r.mmfar,record.valid&fault::ADDRESS),(0,0));
        assert_ne!(record.valid&fault::PC,0);
        assert_eq!(record.pc&!1,core::ptr::addr_of!(__fault_bus_pc) as u32&!1);
        assert_eq!(unsafe {(0xE000ED38 as *const u32).read_volatile()},cases::BUS_TARGET);
        hprintln!("FAULT_BUS_RESULT target={:#x} pc={:#x} exception=5 cfsr=0x8200 bfar_valid=true mmfar_valid=false real_load=true valid=true",r.bfar,record.pc);
    } else if case.msp_return().is_some() {
        assert_eq!(r.cfsr,0x10000);
        assert_eq!((r.mmfar,record.valid&fault::ADDRESS),(0,0));
    } else if case==Case::GuardStack {
        assert_eq!((r.exception,r.cfsr),(4,0x10));
        assert_eq!(record.valid&fault::PC,0);
        assert_eq!(record.valid&fault::ADDRESS,0);
        assert_eq!(r.mmfar,0);
        assert_eq!(record.frame_sp,0x20015FF0);
        assert!(!F411_DOMAINS[0].stack_contains(record.frame_sp as usize,32));
    } else {
        assert_eq!(r.cfsr,0x10000);
        assert_eq!((r.mmfar,record.valid&fault::ADDRESS),(0,0));
        if !case.trusted(){assert_eq!((r.exception,r.hfsr),(6,0));}
        if case.injected() {
            assert_eq!(record.valid&fault::PC,0);
        } else if case==Case::TableHeld {
            scheduler::assert_fault_table_borrowed();
            assert_eq!(record.valid&fault::PC,0);
        } else {
            if case==Case::LoggerHeld {crate::production_log::assert_fault_logger_held();}
            assert_ne!(record.valid&fault::PC,0);
            let pc=if case.trusted(){core::ptr::addr_of!(__fault_trusted_pc)}else{core::ptr::addr_of!(__fault_usage_pc)};
            assert_eq!(record.pc&!1,pc as u32&!1);
        }
    }
    if case==Case::StaleAddresses {
        let mmfar=unsafe {(0xE000ED34 as *const u32).read_volatile()};
        let bfar=unsafe {(0xE000ED38 as *const u32).read_volatile()};
        assert_eq!((mmfar,bfar),(cases::STALE_MMFAR,cases::STALE_BFAR));
        assert_eq!(record.valid&(fault::ADDRESS|fault::BUS_ADDRESS),0);
        assert_eq!((r.mmfar,r.bfar),(0,0));
        hprintln!("FAULT_STALE_RESULT raw_mmfar={:#x} raw_bfar={:#x} published_mmfar=0 published_bfar=0 address_flags=0 valid=true",mmfar,bfar);
    }
    let (calls,reads,writes)=(CALLS.load(Ordering::Acquire),READS.load(Ordering::Acquire),WRITES.load(Ordering::Acquire));
    match case {
        Case::UartDisabled=>assert_eq!((calls,reads,writes),(1,0,0)),
        Case::UartBusy=>assert_eq!((calls,reads,writes),(1,crate::production_log::FAULT_POLL_BUDGET,0)),
        _=>{
            assert!(calls>0 && writes>100 && reads<=crate::production_log::FAULT_POLL_BUDGET);
            struct Expected {bytes:[u8;512],used:usize}
            impl core::fmt::Write for Expected {
                fn write_str(&mut self,text:&str)->core::fmt::Result {
                    let end=self.used.checked_add(text.len()).ok_or(core::fmt::Error)?;
                    self.bytes.get_mut(self.used..end).ok_or(core::fmt::Error)?.copy_from_slice(text.as_bytes());
                    self.used=end;Ok(())
                }
            }
            use core::fmt::Write;
            let privilege=if matches!(case,Case::TableHeld|Case::ThreadMsp) {None}
                else if case.trusted() {Some(crate::task::domain::TaskPrivilege::Trusted)}
                else {Some(crate::task::domain::TaskPrivilege::Protected(F411_DOMAINS[0]))};
            let option=|flag,value|if record.valid&flag!=0 {Some(value)}else{None};
            let mut expected=Expected {bytes:[0;512],used:0};
            write!(&mut expected,"MPU_FAULT pid={:?} domain={:?} exception={} cfsr={:#x} hfsr={:#x} exc_return={:#x} address={:?} bus_address={:?} pc={:?}\r\n",
                option(fault::PID,record.pid),privilege,r.exception,r.cfsr,r.hfsr,record.exc_return,
                option(fault::ADDRESS,r.mmfar),option(fault::BUS_ADDRESS,r.bfar),option(fault::PC,record.pc)).unwrap();
            assert_eq!(writes as usize,expected.used);
            for (i,&byte) in expected.bytes[..expected.used].iter().enumerate() {
                assert_eq!(TEXT[i].load(Ordering::Relaxed),byte as u32);
            }
            assert_eq!(reads,writes+calls);
        },
    }
    hprintln!("FAULT_MATRIX_RESULT index={} name={} exception={} cfsr={:#x} hfsr={:#x} valid_flags={} pc_known={} calls={} polls={} writes={} record_bytes=76 tick=0 feeds=0 diagnostic_returned=true immutable=true valid=true",
        case as u8,case.name(),r.exception,r.cfsr,r.hfsr,record.valid,record.valid&fault::PC!=0,calls,reads,writes);
    hprintln!("PASS MPU case=fault-matrix expected-fault={}",case as u8);
    crate::finish(true)
}
