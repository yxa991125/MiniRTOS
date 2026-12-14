#![no_std]
#![no_main]
#![allow(dead_code, unused_imports)]
#[cfg(any(feature = "mpu-probe", not(feature = "normal-abi")))]
compile_error!("normal ABI acceptance requires its binary and no mpu-probe");

use cortex_m_rt::entry;
use cortex_m_semihosting::{debug, hprintln};
mod normal_abi_cases;
mod normal_abi_fixture;
mod normal_snapshot_cases;
mod normal_snapshot_fixture;
mod normal_rpc_cases;
mod normal_rpc_fixture;
mod normal_rpc_model;
mod normal_io_cases;
mod normal_io_fixture;
mod normal_message_model;
mod normal_scalar_cases;
mod normal_scalar_fixture;
mod health_io;
mod uart_io;
#[path = "../../../src/ipc/ringbuf_core.rs"]
mod ringbuf_core;
mod fixture_policy;
#[path = "../../../src/monitor.rs"]
mod monitor;
#[path = "../../../src/platform/diagnostics.rs"]
mod diagnostics_backend;
mod backend;
mod platform {
    pub(crate) use crate::backend::Platform;
    pub(crate) use crate::{diagnostics_backend as diagnostics, uart_io as uart};
    pub(crate) use crate::health_io::{controls, watchdog};
}
mod kernel {
    pub use crate::task::protection::*;
    pub use crate::task::service_policy::{Handle, MAX_SERVICE_OBJECTS,
        ObjectKind as ServiceObjectKind, Operation as ServiceOperation,
        PolicyBuilder as ServicePolicyBuilder, PolicyError as ServicePolicyError};
    pub const MAX_TASKS: usize = crate::task::scheduler::MAX_TASKS;
}
mod uart_fixture { pub fn on_tick(now:u32) {crate::normal_abi_fixture::on_tick(now)} }
mod task {
    #[path = "../../../../src/task/critical.rs"] pub(crate) mod critical;
    #[path = "../../../../src/task/domain.rs"] pub mod domain;
    #[path = "../../../../src/task/diagnostics.rs"] pub mod diagnostics;
    #[path = "../../../../src/task/tcb.rs"] pub mod tcb;
    #[path = "../../../../src/task/image.rs"] pub mod image;
    pub mod scheduler {
        pub use cortexos_core::scheduler::*;
        use core::cell::RefCell;
        use cortex_m::interrupt::Mutex;
        use cortexos_arch_cm::critical::free;
        use super::tcb::{TaskState, Tcb};
        static NORMAL_SAMPLE_BEFORE:Mutex<RefCell<[super::stack_sample::Sample;MAX_TASKS]>>=
            Mutex::new(RefCell::new([super::stack_sample::Sample::new();MAX_TASKS]));
        pub fn normal_sample_capture(){free(|cs|{
            let samples=fixture::samples(cs);let mut saved=NORMAL_SAMPLE_BEFORE.borrow(cs).borrow_mut();
            for(dst,src)in saved.iter_mut().zip(samples.iter()){*dst=*src;}
        });}
        pub fn normal_samples_unchanged(except:Option<usize>)->bool{free(|cs|{
            let samples=fixture::samples(cs);let saved=NORMAL_SAMPLE_BEFORE.borrow(cs).borrow();
            samples.iter().zip(saved.iter()).enumerate().all(|(pid,(a,b))|Some(pid)==except||a==b)
        })}
        static NORMAL_HEARTBEAT_BEFORE:Mutex<RefCell<[[u32;3];MAX_TASKS]>>=Mutex::new(RefCell::new([[0;3];MAX_TASKS]));
        fn normal_hb(task:Option<&Tcb>)->[u32;3]{task.map(|t|[t.heartbeat_registered as u32,t.heartbeat_timeout_ticks,t.heartbeat_last_seen_tick]).unwrap_or([0;3])}
        pub fn normal_heartbeat_capture(){free(|cs|{let tasks=fixture::tasks(cs);let mut saved=NORMAL_HEARTBEAT_BEFORE.borrow(cs).borrow_mut();for(pid,row)in saved.iter_mut().enumerate(){*row=normal_hb(tasks[pid].as_ref());}});}
        pub fn normal_heartbeat_saved(pid:usize)->u32{free(|cs|NORMAL_HEARTBEAT_BEFORE.borrow(cs).borrow()[pid][2])}
        pub fn normal_heartbeats_unchanged(except:Option<(usize,u32)>)->bool{free(|cs|{let tasks=fixture::tasks(cs);let saved=NORMAL_HEARTBEAT_BEFORE.borrow(cs).borrow();saved.iter().enumerate().all(|(pid,row)|{
            let mut expected=*row;if let Some((owner,tick))=except{if pid==owner{expected[2]=tick;}}normal_hb(tasks[pid].as_ref())==expected
        })})}
        pub fn normal_sleep_state(pid:usize)->(TaskState,u32,bool,bool){free(|cs|{let tasks=fixture::tasks(cs);let t=tasks[pid].as_ref().unwrap();(t.state,t.wake_tick,t.has_timeout,t.in_timeout_queue)})}
    }
    #[path = "../../../../src/task/health.rs"] pub mod health;
    #[path = "../../../../src/task/stack_sample.rs"] pub mod stack_sample;
    pub mod message {pub use crate::normal_message_model::*;}
    pub mod rpc {pub use crate::normal_rpc_model::*;}
    #[path = "../../../../src/task/uart.rs"] pub mod uart;
    #[path = "../../../../src/task/wait.rs"] pub mod wait;
    #[path = "../../../../src/task/syscall_abi.rs"] pub mod syscall_abi;
    #[path = "../../../../src/task/service_policy.rs"] pub mod service_policy;
    #[path = "../../../../src/task/user_buffer.rs"] pub mod user_buffer;
    #[path = "../../../../src/task/fault.rs"] pub mod fault;
    #[path = "../../../../src/task/fault_text.rs"] pub mod fault_text;
    mod protection_impl {
        include!("../../../src/task/protection.rs");
        use cortexos_services::protection::fixture as channels;
        use cortexos_arch_cm::critical::free;
        use cortexos_isolation::gate::{WAITS, COPIES};
        pub fn assert_deny_storage() {
            free(|cs| {
                assert!(cortexos_isolation::gate::signal_tokens(cs).iter().all(|v|!*v));
                assert!(COPIES.borrow(cs).borrow().iter().all(|copy|copy.iter().all(|b|*b==0)));
            });
        }
        pub fn queue_counts()->[u32;7] {
            [5,6,7,8,9,10,11].map(|slot|channels::inspect(slot).unwrap())
        }
        pub fn normal_stale_replies()->u32{channels::stale_reply_count()}
    }
    pub mod protection {
        pub use super::protection_impl::*;
        pub unsafe fn dispatch<B: cortexos_services::protection::PlatformBackend>(sp:*mut u32, exc:u32) {
            let observed=crate::normal_abi_fixture::before(sp,exc);
            let basepri=cortex_m::register::basepri::read();
            let primask=cortex_m::register::primask::read().is_active();
            let pending=unsafe{(0xE000_ED04 as *const u32).read_volatile()}&(1<<28);
            unsafe {super::protection_impl::dispatch::<B>(sp,exc)};
            assert_eq!(cortex_m::register::basepri::read(),basepri);
            assert_eq!(cortex_m::register::primask::read().is_active(),primask);
            assert_eq!(unsafe{(0xE000_ED04 as *const u32).read_volatile()}&pending,pending);
            crate::normal_abi_fixture::after(observed,sp);
        }
    }
    pub mod context {include!("../../../src/task/context.rs");}
}
mod timer {
    pub mod systick {include!("../../../src/timer/systick.rs");}
    pub mod soft_timer {include!("../../../src/timer/soft_timer.rs");}
}
fn finish(ok:bool)->! {
    debug::exit(if ok {debug::EXIT_SUCCESS}else{debug::EXIT_FAILURE});
    loop {cortex_m::asm::bkpt();}
}
mod log {
    use super::*;
    pub fn emergency_log_line(s:&str) {hprintln!("{}",s);}
    pub fn emergency_write_str(s:&str) {cortex_m_semihosting::hprint!("{}",s);}
    pub fn emergency_write_fmt(a:core::fmt::Arguments<'_>) {cortex_m_semihosting::hprint!("{}",a);}
    pub fn fault_write_record(r:&crate::task::fault::Record,_:Option<crate::task::domain::TaskPrivilege>) {
        hprintln!("FAIL NORMAL_ABI_FAULT {:?}",r);finish(false)
    }
}
#[panic_handler]
fn panic(info:&core::panic::PanicInfo<'_>)->! {
    if task::protection::is_unprivileged_thread() {
        let line=info.location().map_or(0,|l|l.line());
        unsafe {core::arch::asm!("udf #0",in("r0") line,options(noreturn));}
    }
    hprintln!("FAIL panic: {}",info);finish(false)
}
#[entry]
fn main()->! {
    hprintln!("MPU native runtime case=normal-abi");
    hprintln!("NORMAL_ABI_CONFIG probe_compiled=false objects=12 channels=7 prototype_permissions=0 actors=5");
    let mut cp=cortex_m::Peripherals::take().unwrap();
    let tick=task::context::startup::TickConfig::from_cycles(1_600_000).unwrap();
    task::context::startup::configure_systick(&mut cp.SCB,&mut cp.SYST,tick).unwrap();
    task::scheduler::init();timer::soft_timer::init();monitor::reset();
    task::protection::init().unwrap();
    let prepared=task::context::startup::prepare(task::context::startup::ClockStart::StartConfigured).unwrap();
    normal_abi_fixture::register();
    normal_io_fixture::prepare();
    normal_scalar_fixture::prepare();
    task::scheduler::start_prepared(prepared)
}
