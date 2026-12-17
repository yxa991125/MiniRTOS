#![no_std]
#![no_main]
#![allow(dead_code, unused_imports)]
#[cfg(any(not(feature = "mpu-reference"), feature = "mpu-probe"))]
compile_error!("reference CPU fixture requires its dedicated binary without prototype dispatch");
#[cfg(all(feature = "p4-parse-remote", any(feature = "reference-pressure", feature = "reference-preflight",
    feature = "reference-authorization", feature = "reference-isolation", feature = "reference-rpc-late")))]
compile_error!("P4 requires the five-worker fixture, not a four-worker fault injection");
#[cfg(all(feature="reference-rpc-late", any(feature="reference-pressure", feature="reference-preflight", feature="reference-authorization", feature="reference-isolation")))]
compile_error!("reference-rpc-late requires its exclusive four-worker fixture");

use cortex_m_rt::entry;
#[path = "../../fixtures/f411_memory.rs"]
pub mod test_memory;
use cortex_m_semihosting::{debug, hprintln};
#[path = "../../../apps/app-protected-ref/src/app_protocol.rs"]
mod app_protocol;
#[path = "../../../apps/app-protected-ref/src/app_state.rs"]
mod app_state;
#[path = "../../../apps/app-protected-ref/src/command_output.rs"]
mod command_output;
#[path = "../../../apps/app-protected-ref/src/command_worker.rs"]
mod command_worker;
#[path = "diagnostics.rs"]
mod diagnostics_backend;
mod health_io;
#[path = "../../../apps/app-protected-ref/src/health_worker.rs"]
mod health_worker;
#[path = "../../../apps/shared/kernel.rs"]
mod kernel;
#[path = "../../../apps/shared/monitor.rs"]
mod monitor;
#[path = "../../../apps/app-protected-ref/src/output.rs"]
mod output;
#[path = "../../../apps/app-protected-ref/src/protected_startup.rs"]
mod protected_startup;
#[path = "../../../apps/app-protected-ref/src/reference_app.rs"]
mod reference_app;
#[path = "../../../apps/app-protected-ref/src/reference_app_config.rs"]
mod reference_app_config;
#[path = "../../../apps/app-protected-ref/src/reference_boot.rs"]
mod reference_boot;
mod reference_case;
mod reference_fixture;
#[cfg(feature = "p4-parse-remote")]
mod reference_p4;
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
use cortexos_types::ringbuf_core;
#[path = "../../../apps/app-protected-ref/src/rx_stats.rs"]
mod rx_stats;
#[path = "../../../apps/app-protected-ref/src/rx_worker.rs"]
mod rx_worker;
#[cfg(not(any(feature="reference-pressure", feature="reference-preflight", feature="reference-authorization", feature="reference-rpc-late")))]
#[path = "../../../apps/shared/task.rs"]
mod task;
#[cfg(feature="reference-preflight")]
#[path="reference_preflight_task.rs"]
mod task;
#[cfg(any(feature="reference-pressure", feature="reference-authorization", feature="reference-rpc-late"))]
#[path="reference_pressure_task.rs"]
mod task;
use cortexos_core::timer;
#[path = "../../../apps/app-protected-ref/src/tx_worker.rs"]
mod tx_worker;
mod uart_io;
mod backend;
mod platform {
    pub(crate) use crate::backend::Platform;
    pub(crate) use crate::health_io::{controls, watchdog};
    pub(crate) use crate::{diagnostics_backend as diagnostics, uart_io as uart};
}
mod bsp {
    // Only the boot console is redirected; the audit still reads the CPU's MPU.
    #[cfg(feature = "p4-mpu-audit")]
    pub mod uart {
        pub fn boot_write_bytes(bytes: &[u8]) {
            cortex_m_semihosting::hprint!("{}", core::str::from_utf8(bytes).unwrap());
        }
    }
    #[cfg(feature = "p4-parse-remote")]
    pub use crate::board_memory::REFERENCE_DOMAINS_P4;
    pub mod current {
        pub use crate::reference_fixture::BoardContext;
        use crate::test_memory::{Domain, F411_DOMAINS as D};
        pub const REFERENCE_DOMAINS: [Domain; 4] = [D[1], D[3], D[4], D[2]];
        pub const BENCH_DOMAINS: [Domain; 2] = [D[1], D[2]];
    }
}
#[cfg(feature = "p4-parse-remote")]
#[path = "../../../crates/cortexos-bsp/src/f4_memory.rs"]
mod board_memory;
mod uart_fixture {
    pub fn on_tick(now: u32) {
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
    pub fn fault_write_record(r: &task::fault::Record, _privilege: Option<task::domain::TaskPrivilege>) {
        #[cfg(feature="reference-isolation")]
        reference_isolation_fixture::fault(r, _privilege);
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
    reference_fixture::before_svc(sp, exc);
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
    hprintln!("MPU native runtime case=reference-app");
    reference_fixture::run()
}
