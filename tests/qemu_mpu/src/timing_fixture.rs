//! Functional CPU/MPU fixture only. This sequence is NOT DWT/TIM2 or elapsed time.
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use crate::task::timing;
use cortex_m_semihosting::hprintln;

static INITIALIZED: AtomicBool = AtomicBool::new(false);
static SEQUENCE: AtomicU32 = AtomicU32::new(0);
static MASK_CHECKED: AtomicBool = AtomicBool::new(false);
#[cfg(feature="mpu-reference")]
static NESTED_CASES:AtomicU32=AtomicU32::new(0);

#[cfg(feature="mpu-reference")]
pub fn svc_nested_probe() {
    if NESTED_CASES.load(Ordering::Relaxed)!=0{return}
    let cases=cortexos_timing_runtime::test_svc_nested_observer();
    if cases!=0{assert_eq!(cases,15);NESTED_CASES.store(cases,Ordering::Relaxed);}
}

pub fn initialize() {
    assert!(!INITIALIZED.swap(true, Ordering::AcqRel));
    timing::test_svc_cost_publication();
    hprintln!("TIMING_SVC_COST_LOCAL cases=10 native_asm=true bytes=32 source=test-io target_timing=false");
    timing::test_svc_published_publication();
    hprintln!("TIMING_SVC_PUBLISHED_LOCAL boundaries=7 invalid=5 maximum=true owner=true native_asm=true source=test-io target_timing=false");
    #[cfg(feature="mpu-svc-envelope")]
    {
        assert_eq!(cortexos_timing_runtime::test_svc_handler_publication(),2000);
        hprintln!("TIMING_SVC_HANDLER_LOCAL cases=2000 phases=5 guards=true maxima=true native_asm=true source=test-io target_timing=false");
    }
    #[cfg(not(feature="mpu-queue-cost"))]
    hprintln!("TIMING_HOOK_SOURCE trusted-test-io target_timing=false mpu=true span=10000-sequence-units");
    #[cfg(feature="mpu-queue-cost")]
    hprintln!("TIMING_HOOK_SOURCE trusted-test-io target_timing=false mpu=true span=1000000000-sequence-units");
}

#[unsafe(no_mangle)]
#[unsafe(naked)]
pub extern "C" fn __cortexos_timing_fixture_sequence() -> u32 {
    // Test I/O only: no PSP frame or recursive interrupt::free. The exclusive
    // retry belongs to this synthetic sequence, never to the hardware reader.
    core::arch::naked_asm!(
        "movw r1, #:lower16:{initialized}","movt r1, #:upper16:{initialized}",
        "ldrb r2, [r1]","movs r0, #0","cmp r2, #0","beq 3f",
        "movw r1, #:lower16:{sequence}","movt r1, #:upper16:{sequence}",
        "2:","ldrex r0, [r1]","adds r0, #1","strex r2, r0, [r1]",
        "cmp r2, #0","bne 2b","3:","bx lr",
        initialized=sym INITIALIZED,sequence=sym SEQUENCE,
    );
}

#[cfg(not(feature="mpu-reference"))]
pub fn checkpoint() {
    if !MASK_CHECKED.swap(true, Ordering::AcqRel) {
        assert!(cortex_m::register::primask::read().is_active());
        cortex_m::interrupt::free(|_| {
            assert!(cortex_m::register::primask::read().is_inactive());
            cortex_m::peripheral::SCB::set_pendsv();
            cortex_m::interrupt::free(|_| {
                assert!(cortex_m::register::primask::read().is_inactive());
                assert!(cortex_m::peripheral::SCB::is_pendsv_pending());
            });
            assert!(cortex_m::register::primask::read().is_inactive());
            assert!(cortex_m::peripheral::SCB::is_pendsv_pending());
        });
        assert!(cortex_m::register::primask::read().is_active());
    }
}

#[cfg(feature="mpu-reference")]
pub fn checkpoint() {
    #[cfg(feature="mpu-lse-reference")]
    crate::lse_fixture::checkpoint();
    if MASK_CHECKED.swap(true,Ordering::AcqRel){return}
    assert!(cortexos_timing_runtime::test_nested_context_denied());
    assert!(cortex_m::register::primask::read().is_active());
    assert_eq!(cortex_m::register::basepri::read(),0);
    let before=timing::context_mask_count();
    crate::task::critical::free(|_| {
        assert_eq!(cortex_m::register::basepri::read(),0x10);
        cortex_m::interrupt::free(|_| {
            assert!(cortex_m::register::primask::read().is_inactive());
            unsafe{cortex_m::register::basepri::write(0)};
            assert_eq!(cortex_m::register::basepri::read(),0);
            cortex_m::register::basepri_max::write(0x20);
            assert_eq!(cortex_m::register::basepri::read(),0x20);
            unsafe{cortex_m::register::basepri::write(0x10)};
            cortex_m::register::basepri_max::write(0x20);
            assert_eq!(cortex_m::register::basepri::read(),0x10);
            cortex_m::peripheral::SCB::set_pendsv();
        });
        assert!(cortex_m::register::primask::read().is_active());
        assert_eq!(cortex_m::register::basepri::read(),0x10);
        crate::task::critical::free(|_| {
            assert_eq!(cortex_m::register::basepri::read(),0x10);
            assert!(cortex_m::peripheral::SCB::is_pendsv_pending());
        });
    });
    assert_eq!(cortex_m::register::basepri::read(),0);
    assert!(cortex_m::register::primask::read().is_active());
    assert!(cortex_m::peripheral::SCB::is_pendsv_pending());
    cortex_m::register::basepri_max::write(0);
    unsafe{cortex_m::register::basepri::write(0);cortex_m::interrupt::enable();}
    assert_eq!(cortex_m::register::basepri::read(),0);
    assert_eq!(timing::context_mask_count(),before+1);
    hprintln!("TIMING_REFERENCE_MASK union=true nested=true restored=true max_preserved=true noop=true pendsv_preserved=true samples=1 target_timing=false");
}

pub fn verify_frozen() -> bool {
    let Some((svc,masks,ready,invalid)) = timing::frozen() else {return false};
    #[cfg(feature="mpu-reference")]
    {
        assert_eq!(NESTED_CASES.load(Ordering::Relaxed),15);
        hprintln!("TIMING_SVC_NESTED_LOCAL cases=15 wrappers=4 context=svc context_denied=true state_preserved=true source=test-io target_timing=false");
    }
    #[cfg(feature="mpu-lse-reference")]
    if !crate::lse_fixture::verify_frozen(){return false}
    #[cfg(feature="mpu-svc-envelope")]
    if !crate::svc_envelope_fixture::verify_frozen(){return false}
    let cycles=timing::svc_cost_max_cycles().expect("missing or invalid SVC cost observation");
    assert!(u32::from(cycles)>=svc.largest().sample.cycles,"SVC cost missed the original largest-cycle witness");
    hprintln!("TIMING_SVC_COST_WINDOW maximum={} frozen=true source=test-io target_timing=false",cycles);
    let published=timing::svc_published_max_cycles().expect("missing SVC published observation");
    assert!(published>=u32::from(cycles));
    hprintln!("TIMING_SVC_PUBLISHED_WINDOW maximum_upper_cycles={} quantum=64 frozen=true source=test-io target_timing=false",published);
    let r=ready.readiness();let t=ready.totals();
    let calls:u64=(0..30).map(|op|svc.class(op).histogram().count()).sum();
    let blocked:u64=(0..30).map(|op|u64::from(svc.class(op).blocked())).sum();
    let mask_count:u64=masks.iter().map(|b|b.histogram().count()).sum();
    hprintln!("TIMING_HOOK_RESULT invalid={} svc={} blocked={} masks={} published={} selected={} started={} completed={} queued={} responses={} observed={} conserved={} source=trusted-test-io target_timing=false",
        invalid,calls,blocked,mask_count,t.published,t.selected,t.responses_started,
        t.responses_completed,r.queued,r.responses,r.observed_tasks,r.conserved);
    assert!(!invalid);
    assert!(MASK_CHECKED.load(Ordering::Acquire));
    assert!(calls>0 && blocked>0 && mask_count>0);
    assert_eq!(svc.faults().rejected_samples(),0);
    for bank in masks {
        assert!(!bank.active() && !bank.publishing());
        assert_eq!(bank.faults().rejected_samples(),0);
    }
    let workers=if cfg!(feature="mpu-reference"){4}else{5};
    assert!(r.conserved && r.observed_tasks==workers && r.queued==0 && r.responses==0);
    assert_eq!(ready.faults().rejected_samples(),0);
    #[cfg(not(feature="mpu-reference"))]
    assert!(crate::task::protection::timing_sender_accept());
    #[cfg(feature="mpu-reference")]
    {
        assert_eq!(masks.len(),6);
        assert!(masks[4].histogram().count()>0,"completion IRQ bank was not observed");
        assert_eq!(masks[5].histogram().count(),0,"fast capture IRQ must not use timing banks");
    }
    let mut minimum=usize::MAX;
    for pid in 0..=workers as usize {
        let task=crate::task::scheduler::task_diagnostics_cached(pid).unwrap();
        minimum=minimum.min(task.stack_free_low_water_words);
    }
    assert!(minimum>64,"timing fixture stack warning");
    hprintln!("TIMING_HOOK_STACK tasks={} minimum_free_words={} warning=false gate=64 source=test-io",workers+1,minimum);
    true
}

pub fn panic_if_unprivileged(info:&core::panic::PanicInfo<'_>) {
    if !crate::task::protection::is_unprivileged_thread(){return}
    let line=info.location().map_or(0,|at|at.line());
    let file=info.location().map_or("",|at|at.file());
    // A fixture-only scalar failure trap, never compiled into product firmware.
    unsafe {core::arch::asm!("svc 127",in("r0")line,in("r1")file.as_ptr(),in("r2")file.len(),options(nostack));}
    loop {core::hint::spin_loop();}
}

#[cfg(not(feature="mpu-reference"))]
pub unsafe fn report_panic(sp:*mut u32,exc_return:u32) {
    if exc_return!=0xffff_fffd || !crate::task::scheduler::current_stack_contains(sp as usize,32){return}
    let pc=unsafe{sp.add(6).read()};
    let Some(instruction)=pc.checked_sub(2)else{return};
    if instruction&1==0 && crate::task::protection::flash().contains(instruction as usize,2)
        && unsafe{(instruction as *const u16).read()}==0xdf7f {
        let address=unsafe{sp.add(1).read()}as usize;let len=unsafe{sp.add(2).read()}as usize;
        let file=if len<=256 && crate::task::protection::flash().contains(address,len){
            core::str::from_utf8(unsafe{core::slice::from_raw_parts(address as *const u8,len)}).unwrap_or("invalid-utf8")
        }else{"invalid-file"};
        hprintln!("FAIL_TIMING_UNPRIV_PANIC file={} line={}",file,unsafe{sp.read()});
        let (low,high)=crate::task::scheduler::timing_idle_bounds();
        hprintln!("TIMING_IDLE_BOUNDARY low={} high={}",low,high);
        hprintln!("TIMING_FAILURE_POLICY caller={:?} sender_accept={}",
            crate::task::scheduler::current_pid(),crate::task::protection::timing_sender_accept());
        crate::finish(false)
    }
}
