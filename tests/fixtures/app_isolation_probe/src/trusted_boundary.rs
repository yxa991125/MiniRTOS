use core::sync::atomic::{AtomicU32,Ordering};
use crate::{kernel,ProbeSpec,VARIANT};

const SPEC:ProbeSpec=match ProbeSpec::decode(VARIANT) {Some(value)=>value,None=>panic!("selection")};
#[used]
#[unsafe(no_mangle)]
pub static APP_BOUNDARY_STATE:[AtomicU32;8]=[const {AtomicU32::new(0)};8];

unsafe extern "C" {
    fn __real___cortexos_validate_bootstrap();
    fn app_isolation_kernel_fault() -> !;
}
#[unsafe(no_mangle)]
pub extern "C" fn __wrap___cortexos_validate_bootstrap() {
    unsafe {__real___cortexos_validate_bootstrap();}
    if SPEC.watchdog && kernel::reset_reason()==kernel::ResetReason::IndependentWatchdog {return;}
    let ipsr:u32;
    unsafe {core::arch::asm!("mrs {0}, ipsr",out(reg) ipsr,options(nostack));}
    assert_eq!(ipsr,11);
    let bootstrap_mask=cortex_m::register::basepri::read();
    assert_eq!(bootstrap_mask,0xF0);
    APP_BOUNDARY_STATE[0].store(0x424E4431,Ordering::Release);
    APP_BOUNDARY_STATE[1].store(SPEC.case as u32,Ordering::Release);
    APP_BOUNDARY_STATE[2].store(bootstrap_mask as u32,Ordering::Release);
    APP_BOUNDARY_STATE[3].store(ipsr,Ordering::Release);
    match SPEC.case {
        8=>crate::task::scheduler::boundary_table_fault(|| {
            held_then_fault(crate::task::scheduler::boundary_table_held())
        }),
        9=>{
            crate::log::with_logger(|_|held_then_fault(crate::log::boundary_logger_held()));
            panic!("logger fault returned");
        }
        10=>{
            unsafe {
                let clock=0x4002_3840 as *mut u32;
                clock.write_volatile(clock.read_volatile() & !(1<<17));
            }
            cortex_m::asm::dsb();cortex_m::asm::isb();
        }
        _=>panic!("invalid kernel boundary selection"),
    }
}
pub(crate) fn held_then_fault(held:bool) -> ! {
    assert!(held);
    APP_BOUNDARY_STATE[4].store(1,Ordering::Release);
    unsafe {app_isolation_kernel_fault()}
}
pub(crate) fn record_published(record:&crate::task::fault::Record) {
    assert_eq!(crate::task::fault::RECORD.snapshot(),Some(*record));
    assert!(crate::task::fault::RECORD.claim().is_none());
    APP_BOUNDARY_STATE[5].store(1,Ordering::Release);
    let held=match SPEC.case {
        8=>crate::task::scheduler::boundary_table_held(),
        9=>crate::log::boundary_logger_held(),
        10=>false,
        _=>panic!("invalid fault observer"),
    };
    APP_BOUNDARY_STATE[6].store(held as u32,Ordering::Release);
}
pub(crate) fn diagnostic_returned() {
    APP_BOUNDARY_STATE[7].store(1,Ordering::Release);
}
