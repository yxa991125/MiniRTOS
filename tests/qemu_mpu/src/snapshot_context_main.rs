#![no_std]
#![no_main]
#![allow(dead_code, unused_imports)]
#[cfg(any(feature="mpu-probe", not(feature="snapshot-context")))]
compile_error!("snapshot context requires its dedicated non-probe binary");
use cortex_m_rt::entry;
#[path = "../../fixtures/f411_memory.rs"]
pub mod test_memory;
use cortex_m_semihosting::{debug,hprintln};
mod snapshot_context_case;
mod snapshot_context_fixture;
mod trusted_stack;
mod health_io;
mod uart_io;
use cortexos_types::ringbuf_core;
#[path="../../../apps/shared/monitor.rs"] mod monitor;
#[path="diagnostics.rs"] mod diagnostics_backend;
mod backend;
mod platform {
    pub(crate) use crate::backend::Platform;
    pub(crate) use crate::{diagnostics_backend as diagnostics,uart_io as uart};
    pub(crate) use crate::health_io::{controls,watchdog};
}
mod kernel {pub use crate::task::protection::*;}
mod uart_fixture {pub fn on_tick(now:u32){crate::snapshot_context_fixture::on_tick(now)}}
mod task {
    pub(crate) use cortexos_arch_cm::critical;
    pub use crate::test_memory as domain;
    pub use cortexos_types::diagnostics;
    pub use cortexos_core::task::tcb;
    pub use cortexos_core::task::image;
    pub mod scheduler {
        pub use cortexos_core::scheduler::*;
        use cortexos_arch_cm::critical::free;
        pub fn edge_samples()->[super::stack_sample::Sample;MAX_TASKS]{free(|cs|*fixture::samples(cs))}
    }
    pub use cortexos_types::health;
    pub use cortexos_types::stack_sample;
    pub use cortexos_types::message;
    pub use cortexos_types::rpc;
    pub use cortexos_types::uart;
    pub use cortexos_types::wait;
    pub use cortexos_types::syscall_abi;
    pub use cortexos_types::service_policy;
    pub use cortexos_types::user_buffer;
    pub use cortexos_isolation::fault;
    pub use cortexos_types::fault_text;
    mod protection_impl {include!("../../../apps/shared/protection.rs");}
    pub mod protection {
        pub use super::protection_impl::*;
        pub unsafe fn dispatch<B: cortexos_services::protection::PlatformBackend>(sp:*mut u32,exc:u32){
            let observed=crate::snapshot_context_fixture::before(sp,exc);
            unsafe{super::protection_impl::dispatch::<B>(sp,exc)};
            crate::snapshot_context_fixture::after(observed,sp);
        }
    }
    pub mod context {include!("../../../apps/shared/context.rs");}
}
mod timer {
    pub mod systick {pub use cortexos_core::timer::systick::*;}
    pub mod soft_timer {pub use cortexos_core::timer::soft_timer::*;}
}
mod log {
    use super::*;
    pub fn emergency_log_line(s:&str){hprintln!("{}",s);}
    pub fn emergency_write_str(s:&str){cortex_m_semihosting::hprint!("{}",s);}
    pub fn emergency_write_fmt(a:core::fmt::Arguments<'_>){cortex_m_semihosting::hprint!("{}",a);}
    pub fn fault_write_record(r:&crate::task::fault::Record,_:Option<crate::task::domain::TaskPrivilege>){hprintln!("FAIL SNAPSHOT_CONTEXT_FAULT {:?}",r);finish(false)}
}
fn finish(ok:bool)->!{debug::exit(if ok{debug::EXIT_SUCCESS}else{debug::EXIT_FAILURE});loop{cortex_m::asm::bkpt();}}
#[panic_handler]
fn panic(info:&core::panic::PanicInfo<'_>)->!{
    if task::protection::is_unprivileged_thread(){let line=info.location().map_or(0,|l|l.line());unsafe{core::arch::asm!("udf #0",in("r0")line,options(noreturn));}}
    hprintln!("FAIL panic: {}",info);finish(false)
}
#[entry]
fn main()->!{
    hprintln!("MPU native runtime case=snapshot-context");
    let mut cp=cortex_m::Peripherals::take().unwrap();
    let tick=task::context::startup::TickConfig::from_cycles(1_600_000).unwrap();
    task::context::startup::configure_systick(&mut cp.SCB,&mut cp.SYST,tick).unwrap();
    task::scheduler::init();timer::soft_timer::init();monitor::reset();task::protection::init(test_memory::TOPOLOGY).unwrap();
    snapshot_context_fixture::register();
    trusted_stack::assert_boundary("snapshot-context");
    let start=task::context::startup::prepare(task::context::startup::ClockStart::StartConfigured).unwrap();
    task::scheduler::start_prepared(start)
}
