#![no_std]
#![no_main]
#![allow(dead_code, unused_imports)]
#[cfg(any(not(feature = "mpu-reference"), feature = "mpu-probe"))]
compile_error!("reference CPU fixture requires its dedicated binary without prototype dispatch");
#[cfg(all(feature="reference-rpc-late", any(feature="reference-pressure", feature="reference-preflight", feature="reference-authorization", feature="reference-isolation", feature="mpu-timing")))]
compile_error!("reference-rpc-late requires its exclusive four-worker fixture");

use cortex_m_rt::entry;
use cortex_m_semihosting::{debug, hprintln};
#[path = "../../../src/app_protocol.rs"]
mod app_protocol;
#[path = "../../../src/app_state.rs"]
mod app_state;
#[path = "../../../src/cnc_engine.rs"]
mod cnc_engine;
#[path = "../../../src/cnc_gcode.rs"]
mod cnc_gcode;
#[path = "../../../src/cnc_output.rs"]
mod cnc_output;
#[path = "../../../src/cnc_rpc.rs"]
mod cnc_rpc;
#[path = "../../../src/cnc_state.rs"]
mod cnc_state;
#[path = "../../../src/command_output.rs"]
mod command_output;
#[path = "../../../src/command_worker.rs"]
mod command_worker;
#[path = "../../../src/platform/diagnostics.rs"]
mod diagnostics_backend;
mod health_io;
#[path = "../../../src/health_worker.rs"]
mod health_worker;
#[path = "../../../src/kernel.rs"]
mod kernel;
#[path = "../../../src/monitor.rs"]
mod monitor;
#[path = "../../../src/output.rs"]
mod output;
#[path = "../../../src/protected_startup.rs"]
mod protected_startup;
#[path = "../../../src/reference_app.rs"]
mod reference_app;
#[path = "../../../src/reference_app_config.rs"]
mod reference_app_config;
#[path = "../../../src/reference_boot.rs"]
mod reference_boot;
mod reference_case;
mod reference_fixture;
#[cfg(feature="mpu-queue-cost")]
#[path="../../../src/queue_cost_fixture.rs"]
mod queue_cost_fixture;
#[cfg(feature="mpu-queue-cost")]
mod queue_cost_qemu;
#[cfg(feature="mpu-lse-reference")]
mod lse_fixture;
#[cfg(feature="reference-rpc-late")]
mod reference_rpc_late_case;
#[cfg(feature="reference-rpc-late")]
mod reference_rpc_late_fixture;
#[cfg(feature="reference-authorization")]
mod reference_authorization_fixture;
#[cfg(feature="reference-preflight")]
mod reference_preflight_fixture;
#[cfg(feature="reference-isolation")]
mod reference_isolation_fixture;
#[cfg(feature="reference-pressure")]
mod reference_pressure_case;
#[cfg(feature="reference-pressure")]
mod reference_pressure_fixture;
#[cfg(feature="mpu-timing")]
mod timing_fixture;
#[cfg(feature="mpu-svc-envelope")]
mod svc_envelope_fixture;
#[cfg(feature="svc-entry-scratch")]
mod svc_entry_scratch;
#[path = "../../../src/ipc/ringbuf_core.rs"]
mod ringbuf_core;
#[path = "../../../src/rx_stats.rs"]
mod rx_stats;
#[path = "../../../src/rx_worker.rs"]
mod rx_worker;
#[cfg(not(any(feature="reference-pressure", feature="reference-preflight", feature="reference-authorization", feature="reference-rpc-late")))]
#[path = "../../../src/task/mod.rs"]
mod task;
#[cfg(feature="reference-preflight")]
#[path="reference_preflight_task.rs"]
mod task;
#[cfg(any(feature="reference-pressure", feature="reference-authorization", feature="reference-rpc-late"))]
#[path="reference_pressure_task.rs"]
mod task;
#[path = "../../../src/timer/mod.rs"]
mod timer;
#[path = "../../../src/tx_worker.rs"]
mod tx_worker;
mod uart_io;
mod platform {
    pub(crate) use crate::health_io::{controls, watchdog};
    pub(crate) use crate::{diagnostics_backend as diagnostics, uart_io as uart};
}
mod bsp {
    pub mod current {
        pub use crate::reference_fixture::BoardContext;
        #[cfg(feature="mpu-timing")]
        pub fn timing_checkpoint(){crate::timing_fixture::checkpoint();}
    }
}
mod uart_fixture {
    pub fn on_tick(now: u32) {
        #[cfg(feature="mpu-queue-cost")]
        { crate::queue_cost_qemu::on_tick(now); }
        #[cfg(not(feature="mpu-queue-cost"))]
        crate::reference_fixture::on_tick(now);
    }
}

fn finish(ok: bool) -> ! {
    debug::exit(if ok {
        debug::EXIT_SUCCESS
    } else {
        debug::EXIT_FAILURE
    });
    loop {
        cortex_m::asm::bkpt();
    }
}
mod log {
    use super::*;
    pub fn init() {}
    pub struct Forbidden;
    impl core::fmt::Write for Forbidden {
        fn write_str(&mut self, _: &str) -> core::fmt::Result {
            panic!("legacy logger used by reference task");
        }
    }
    pub fn with_logger(f: impl FnOnce(&mut Forbidden)) {
        f(&mut Forbidden);
    }
    pub fn emergency_log_line(s: &str) {
        hprintln!("{}", s);
    }
    pub fn emergency_write_str(s: &str) {
        cortex_m_semihosting::hprint!("{}", s);
    }
    pub fn emergency_write_fmt(args: core::fmt::Arguments<'_>) {
        cortex_m_semihosting::hprint!("{}", args);
    }
    pub fn fault_write_record(r: &task::fault::Record, privilege: Option<task::domain::TaskPrivilege>) {
        #[cfg(feature="reference-isolation")]
        reference_isolation_fixture::fault(r, privilege);
        #[cfg(not(feature="reference-isolation"))]
        {
        hprintln!("FAIL REFERENCE_FAULT {:?}", r);
        finish(false);
        }
    }
}
unsafe extern "C" {
    fn __real___cortexos_syscall(sp: *mut u32, exc: u32);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn __wrap___cortexos_syscall(sp: *mut u32, exc: u32) {
    #[cfg(feature="mpu-queue-cost")]
    { unsafe { queue_cost_qemu::dispatch(sp, exc); } }
    #[cfg(not(feature="mpu-queue-cost"))]
    {
    reference_fixture::before_svc(sp, exc);
    #[cfg(feature="mpu-svc-envelope")]
    let envelope=svc_envelope_fixture::before(sp,exc);
    #[cfg(feature="reference-authorization")]
    let authorization = reference_authorization_fixture::exercise(sp, exc);
    #[cfg(feature="reference-isolation")]
    let isolate=reference_isolation_fixture::before(sp,exc);
    #[cfg(feature="reference-pressure")]
    let pressure=reference_pressure_fixture::before(sp,exc);
    #[cfg(feature="reference-rpc-late")]
    let late=reference_rpc_late_fixture::before(sp,exc);
    let basepri = cortex_m::register::basepri::read();
    let primask = cortex_m::register::primask::read().is_active();
    let pending = unsafe { (0xE000_ED04 as *const u32).read_volatile() } & (1 << 28);
    unsafe {
        __real___cortexos_syscall(sp, exc);
    }
    #[cfg(feature="mpu-svc-envelope")]
    svc_envelope_fixture::after(sp,envelope);
    #[cfg(feature="reference-authorization")]
    if authorization { reference_authorization_fixture::returned(sp); }
    assert_eq!(cortex_m::register::basepri::read(), basepri);
    assert_eq!(cortex_m::register::primask::read().is_active(), primask);
    assert_eq!(unsafe { (0xE000_ED04 as *const u32).read_volatile() } & pending, pending);
    #[cfg(feature="reference-isolation")]
    if isolate { reference_isolation_fixture::after(sp); }
    #[cfg(feature="reference-pressure")]
    reference_pressure_fixture::after(pressure);
    #[cfg(feature="reference-rpc-late")]
    reference_rpc_late_fixture::after(late);
    }
}
#[panic_handler]
fn panic(info: &core::panic::PanicInfo<'_>) -> ! {
    if task::protection::is_unprivileged_thread() {
        let line = info.location().map_or(0, |l| l.line());
        unsafe {
            core::arch::asm!("udf #0", in("r0") line, options(noreturn));
        }
    }
    hprintln!("FAIL reference panic: {}", info);
    finish(false)
}
#[entry]
fn main() -> ! {
    #[cfg(feature="mpu-queue-cost")]
    { queue_cost_qemu::run() }
    #[cfg(not(feature="mpu-queue-cost"))]
    {
    hprintln!("MPU native runtime case=reference-app");
    reference_fixture::run()
    }
}
