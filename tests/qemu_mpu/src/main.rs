#![no_std]
#![no_main]
#![allow(dead_code)]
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
#[path = "../../../src/cnc_rpc.rs"]
mod cnc_rpc;
#[path = "../../../src/cnc_state.rs"]
mod cnc_state;
#[path = "../../../src/output.rs"]
mod output;
#[path = "../../../src/ipc/ringbuf_core.rs"]
mod ringbuf_core;
mod uart_fixture;
#[cfg(cortexos_rpc_identity_fixture)]
mod rpc_identity_fixture;
#[cfg(cortexos_rpc_identity_fixture)]
mod rpc_identity_model;
#[cfg(feature = "uart-pressure")]
mod uart_pressure_case;
#[cfg(feature = "queue-pressure")]
mod queue_pressure_case;
#[cfg(feature = "rpc-reply-pressure")]
mod rpc_reply_pressure_case;
#[cfg(feature = "rpc-submit-pressure")]
mod rpc_submit_pressure_case;
#[cfg(feature = "wait-pressure")]
mod wait_pressure_case;
mod trusted_stack;
#[cfg(cortexos_case = "fp-context")]
#[path = "../../fixtures/context_probe/src/mixed.rs"]
mod mixed;
#[cfg(cortexos_case="queue-wrap")]
mod queue_wrap_case;
#[cfg(cortexos_case="queue-wrap")]
mod queue_wrap_fixture;
#[cfg(cortexos_case="wait-wrap")]
mod wait_wrap_case;
#[cfg(cortexos_case="wait-wrap")]
mod wait_wrap_fixture;
#[cfg(cortexos_probe_frame_fixture)]
mod probe_frame_fixture;
#[cfg(cortexos_case = "uart-multi")]
mod uart_multi_case;
#[cfg(cortexos_case = "uart-multi")]
mod uart_multi_fixture;
#[cfg(any(cortexos_case = "msp-watermark", cortexos_case = "protected-startup"))]
mod msp_fixture;
#[cfg(cortexos_uart_deadline_fixture)]
mod uart_deadline_case;
#[cfg(cortexos_uart_deadline_fixture)]
mod uart_deadline_fixture;
#[cfg(cortexos_case = "uart")]
mod uart_rewait_fixture;
#[cfg(any(cortexos_rpc_deadline_fixture,cortexos_case = "rpc-accept",cortexos_case = "rpc-submit",cortexos_case="uart-wrap",cortexos_case="queue-wrap",cortexos_case="wait-wrap"))]
mod rpc_deadline_case;
#[cfg(cortexos_rpc_deadline_fixture)]
mod rpc_deadline_fixture;
#[cfg(cortexos_case = "rpc-accept")]
mod rpc_accept_case;
#[cfg(cortexos_case = "rpc-accept")]
mod rpc_accept_fixture;
#[cfg(cortexos_case = "rpc-submit")]
mod rpc_submit_case;
#[cfg(cortexos_case = "rpc-submit")]
mod rpc_submit_fixture;
#[cfg(cortexos_case = "irq-context")]
mod irq_fixture;
#[cfg(cortexos_case = "fault-matrix")]
mod fault_fixture;
#[cfg(cortexos_case = "fault-matrix")]
mod production_log {
    include!("../../../src/log.rs");
    pub fn assert_fault_logger_held() {crate::sync::mutex::assert_borrowed(&LOG_LOCK);}
}
#[cfg(cortexos_case = "fault-matrix")]
mod sync {
    pub mod mutex {
        include!("../../../src/sync/mutex.rs");
        pub fn assert_borrowed<T>(lock:&IrqMutex<T>) {
            free(|cs|assert!(lock.inner.borrow(cs).try_borrow().is_err()));
        }
    }
}
#[cfg(cortexos_case = "fault-matrix")]
mod device {
    pub mod uart { pub fn log_bytes(bytes:&[u8])->usize {bytes.len()} }
}
#[cfg(cortexos_case = "protected-startup")]
mod protected_startup_fixture;
#[cfg(cortexos_case = "protected-startup")]
mod capacity_program;
#[cfg(all(cortexos_case = "protected-startup",not(any(feature = "joint-load", feature = "timing-hooks"))))]
mod capacity_fixture;
#[cfg(all(cortexos_case = "protected-startup",not(feature="timing-hooks")))]
mod rpc_timing;
#[cfg(all(cortexos_case = "protected-startup", not(any(feature = "joint-load", feature = "timing-hooks"))))]
mod bridge_program;
#[cfg(all(cortexos_case = "protected-startup", not(any(feature = "joint-load", feature = "timing-hooks"))))]
mod bridge_control_fixture;
#[cfg(all(cortexos_case = "protected-startup", not(any(feature = "joint-load", feature = "timing-hooks"))))]
mod slow_tx_program;
#[cfg(all(cortexos_case = "protected-startup", not(any(feature = "joint-load", feature = "timing-hooks"))))]
mod slow_tx_fixture;
#[cfg(all(cortexos_case = "protected-startup", not(any(feature = "joint-load", feature = "timing-hooks"))))]
mod output_fairness_program;
#[cfg(all(cortexos_case = "protected-startup", not(any(feature = "joint-load", feature = "timing-hooks"))))]
mod output_fairness_fixture;
#[cfg(all(cortexos_case = "protected-startup",feature = "joint-load"))]
mod joint_load_program;
#[cfg(all(cortexos_case = "protected-startup",feature = "joint-load"))]
mod joint_load_fixture;
#[cfg(cortexos_case = "protected-startup")]
#[path = "../../../src/protected_startup.rs"]
mod protected_startup;
#[cfg(cortexos_case = "protected-startup")]
mod bsp {
    pub mod current {
        pub use crate::protected_startup_fixture::BoardContext;
        #[cfg(feature="timing-hooks")]
        pub fn timing_checkpoint() {crate::timing_fixture::checkpoint();}
    }
}
#[cfg(feature="timing-hooks")]
mod timing_fixture;
#[cfg(cortexos_case = "boot-pending")]
mod interrupt_policy_fixture;
#[cfg(cortexos_fp_fixture)]
mod fp_fixture;
#[cfg(cortexos_case = "output")]
mod output_fixture;
#[cfg(cortexos_case = "health")]
mod health_fixture;
#[path = "../../../src/rx_stats.rs"]
mod rx_stats;
#[cfg(cortexos_case = "rx-stats")]
mod rx_stats_fixture;
#[path = "../../../src/health_worker.rs"]
mod health_worker;
#[cfg(cortexos_case = "health-worker")]
mod health_worker_fixture;
#[path = "../../../src/tx_worker.rs"]
mod tx_worker;
#[path = "../../../src/cnc_output.rs"]
mod cnc_output;
#[cfg(all(cortexos_case = "tx-worker",not(feature="output-pressure")))]
mod tx_worker_fixture;
#[cfg(feature="output-pressure")]
mod output_pressure_case;
#[cfg(feature="output-pressure")]
#[path="output_pressure_fixture.rs"]
mod tx_worker_fixture;
#[path = "../../../src/sender_worker.rs"]
mod sender_worker;
#[cfg(cortexos_case = "sender-worker")]
mod sender_worker_fixture;
#[path = "../../../src/rx_worker.rs"]
mod rx_worker;
#[cfg(cortexos_rx_worker_fixture)]
mod rx_worker_fixture;
#[path = "../../../src/command_worker.rs"]
mod command_worker;
#[path = "../../../src/command_output.rs"]
mod command_output;
#[cfg(cortexos_command_worker_fixture)]
mod command_worker_fixture;
#[cfg(cortexos_command_worker_fixture)]
mod baseline_ack_program;
#[cfg(all(cortexos_case = "protected-startup", feature = "joint-load"))]
mod baseline_ack_fixture;
#[cfg(cortexos_case = "boot-rollback")]
mod boot_rollback;
#[cfg(cortexos_case = "domain-matrix")]
mod domain_matrix;
#[cfg(cortexos_command_worker_fixture)]
#[path = "../../../src/protected_app_config.rs"]
mod protected_app_config;
#[cfg(cortexos_command_worker_fixture)]
#[path = "../../../src/protected_app.rs"]
mod protected_app;
#[cfg(cortexos_command_worker_fixture)]
#[path = "../../../src/protected_boot.rs"]
mod protected_boot;
#[path = "../../../src/monitor.rs"]
mod monitor;
#[path = "../../../src/platform/diagnostics.rs"]
pub(crate) mod diagnostics_backend;
pub(crate) mod health_io;
pub(crate) mod uart_io;
#[allow(unused_imports)]
mod kernel {
    #[cfg(feature="timing-hooks")]
    pub(crate) fn timing_begin(){crate::task::timing::begin();}
    pub(crate) use crate::task::context::startup::{TickConfig, configure_systick};
    pub use crate::task::diagnostics::ResetReason;
    pub fn init() {
        crate::task::scheduler::init();
        crate::timer::soft_timer::init();
        crate::monitor::reset();
        #[cfg(cortexos_case = "protected-startup")]
        crate::protected_startup_fixture::kernel_initialized();
    }
    pub fn set_reset_reason(reason: ResetReason) {
        crate::monitor::set_reset_reason(reason);
        #[cfg(cortexos_case = "protected-startup")]
        crate::protected_startup_fixture::reset_installed();
    }
    pub fn init_protection() -> Result<(), crate::task::domain::CreateError> {
        let result = crate::task::protection::init();
        #[cfg(cortexos_case = "protected-startup")]
        crate::protected_startup_fixture::protection_initialized(result.is_ok());
        result
    }
    pub fn start_with_systick() -> ! { crate::task::scheduler::start_first_task_with_systick() }
    pub(crate) use crate::task::context::startup::{Prepared as PreparedStart, StartError};
    pub(crate) use crate::task::context::startup::{InterruptPolicy, IrqPriority};
    pub(crate) fn prepare_start_with_interrupts(policy: &'static InterruptPolicy) -> Result<PreparedStart,StartError> {
        #[cfg(cortexos_case = "protected-startup")]
        {
            let result = crate::task::context::startup::prepare_with_interrupts(policy);
            crate::protected_startup_fixture::prepared(&result);
            result
        }
        #[cfg(not(cortexos_case = "protected-startup"))]
        crate::task::context::startup::prepare_with_interrupts(policy)
    }
    pub(crate) fn prepare_start_with_systick() -> Result<PreparedStart,StartError> {
        crate::task::context::startup::prepare(crate::task::context::startup::ClockStart::StartConfigured)
    }
    pub(crate) fn start_prepared(prepared:PreparedStart) -> ! {
        #[cfg(cortexos_case = "protected-startup")]
        crate::protected_startup_fixture::before_start(&prepared);
        crate::task::scheduler::start_prepared(prepared)
    }
    pub use crate::task::protection::{BootError, ChannelSpec, HealthSpec, RpcSpec, ServicePolicy, UartPort, UartSpec, is_unprivileged_thread};
    pub use crate::task::image::{BootImage, ImageError, StaticTask};
    pub use crate::task::domain::F411_DOMAINS;
    pub use crate::task::service_policy::{MAX_SERVICE_OBJECTS, ObjectKind as ServiceObjectKind, Operation as ServiceOperation, PolicyBuilder as ServicePolicyBuilder, PolicyError as ServicePolicyError};
    pub const MAX_TASKS: usize = crate::task::scheduler::MAX_TASKS;
    pub fn plan_protected_images<const N: usize>(images: &[BootImage; N]) -> Result<[usize; N], ImageError> {
        crate::task::scheduler::preview_boot_images(images)
    }
    pub fn create_protected_health_system<const N: usize>(images: &[BootImage; N], pids: &[usize; N], policy: ServicePolicy, channels: &[ChannelSpec], rpcs: &[RpcSpec], uarts: &[UartSpec], health: HealthSpec) -> Result<[usize; N], BootError> {
        #[cfg(cortexos_case = "protected-startup")]
        {
            let result = crate::task::protection::create_boot_system_with_health(images, pids, policy, channels, rpcs, uarts, Some(health));
            crate::protected_startup_fixture::created(&result);
            result
        }
        #[cfg(not(cortexos_case = "protected-startup"))]
        crate::task::protection::create_boot_system_with_health(images, pids, policy, channels, rpcs, uarts, Some(health))
    }
    pub use crate::task::protection::{queue_receive,control_led,control_pwm,LedAction};
    pub use crate::task::protection::uart_read;
    pub use crate::task::protection::uart_wait_tx;
    pub const TICK_HZ:u32=crate::timer::systick::TICK_HZ;
    pub use crate::task::protection::{clock_now,clock_sleep,watchdog_feed,uart_stats,queue_inspect,HealthSnapshot,TaskInfo,StackSample,UartSnapshot};
    pub use crate::task::protection::{rpc_submit, rpc_accept, rpc_reply, rpc_wait_reply};
    pub use crate::task::rpc::RequestId;
    pub use crate::task::protection::{queue_send, queue_receive_bytes, log_submit, log_drain, uart_write};
    pub use crate::task::service_policy::Handle;
    pub use crate::task::syscall_abi::{Error as ServiceError, ErrorCode as ServiceErrorCode};
    pub use crate::task::wait::Wait;
    pub use crate::task::protection::{heartbeat_own,health_snapshot,health_trace,health_task_info,health_list_tasks,health_sample_stack};
}
mod platform {
    pub(crate) use crate::uart_io as uart;
    pub(crate) use crate::diagnostics_backend as diagnostics;
    pub(crate) use crate::health_io::{controls,watchdog};
}

mod task {
    #[path = "../../../../src/task/critical.rs"] pub(crate) mod critical;
    #[cfg(feature="timing-hooks")]
    #[path="../../../../src/task/timing.rs"]
    pub(crate) mod timing;
    #[path = "../../../../src/task/fault.rs"]
    pub mod fault;
    #[path = "../../../../src/task/fault_text.rs"]
    pub mod fault_text;
    #[path = "../../../../src/task/stack_sample.rs"]
    pub mod stack_sample;
    #[path = "../../../../src/task/health.rs"]
    pub mod health;
    pub mod image {
        include!("../../../src/task/image.rs");
        #[cfg(any(cortexos_case = "boot-pending", cortexos_case = "protected-startup"))]
        include!("boot_binding_image.rs");
    }
    #[path = "../../../../src/task/message.rs"]
    pub mod message;
    #[cfg(not(cortexos_rpc_identity_fixture))]
    #[path = "../../../../src/task/rpc.rs"]
    pub mod rpc;
    #[cfg(cortexos_rpc_identity_fixture)]
    pub mod rpc { pub use crate::rpc_identity_model::*; }
    #[path = "../../../../src/task/syscall_abi.rs"]
    pub mod syscall_abi;
    #[path = "../../../../src/task/uart.rs"]
    pub mod uart;
    #[path = "../../../../src/task/user_buffer.rs"]
    pub mod user_buffer;
    #[path = "../../../../src/task/wait.rs"]
    pub mod wait;
    pub mod domain {
        include!("../../../src/task/domain.rs");
    }
    pub mod tcb {
        include!("../../../src/task/tcb.rs");
    }
    pub mod diagnostics {
        include!("../../../src/task/diagnostics.rs");
    }
    pub mod scheduler {
        include!("../../../src/task/scheduler.rs");
        #[cfg(feature="timing-hooks")]
        pub(crate) fn timing_idle_bounds()->(u32,u32) {
            let low=unsafe{core::ptr::addr_of!(IDLE_STACK.0)} as u32;
            (low,low+(IDLE_STACK_WORDS*4)as u32)
        }
        #[cfg(cortexos_case="wait-wrap")]
        pub fn wait_wrap_task()->(TaskState,bool,bool,u32,usize,usize){
            free(|cs|{
                let tasks=TASKS.borrow(cs).borrow();let wheel=TIMEOUT_WHEEL.borrow(cs).borrow();let ready=READY_QUEUES.borrow(cs).borrow();
                let mut timed=0;let mut queued=0;
                for head in &wheel.heads{
                    let mut cursor=*head;let mut seen=0;
                    while let Some(pid)=cursor{assert!(pid<MAX_TASKS&&seen<MAX_TASKS);let t=tasks[pid].as_ref().unwrap();timed+=usize::from(pid==2);cursor=t.timeout_next;seen+=1;}
                }
                for head in &ready.heads{
                    let mut cursor=*head;let mut seen=0;
                    while let Some(pid)=cursor{assert!(pid<MAX_TASKS&&seen<MAX_TASKS);let t=tasks[pid].as_ref().unwrap();queued+=usize::from(pid==2);cursor=t.ready_next;seen+=1;}
                }
                let t=tasks[2].as_ref().unwrap();(t.state,t.in_timeout_queue,t.in_ready_queue,t.wake_tick,timed,queued)
            })
        }
        #[cfg(cortexos_case = "rpc-submit")]
        pub fn assert_submit_initial(stage:u32) {
            let(msp,boundary)=crate::trusted_stack::boundary();
            let sane=free(|cs|{let tasks=TASKS.borrow(cs).borrow();(1..=4).all(|pid|{
                match tasks[pid].as_ref(){Some(task)=>stage!=0&&stack_pointer_is_sane(task,task.sp),None=>stage==0}
            })});
            cortex_m_semihosting::hprintln!("RPC_SUBMIT_BOOT stage={} msp={} initial_sane={} boundary={}",stage,msp,sane,boundary);
            assert!(sane&&boundary);
        }
        #[cfg(cortexos_case = "fault-matrix")]
        pub fn fault_with_borrowed_tasks()->! {
            free(|cs| {
                let tasks=TASKS.borrow(cs).borrow_mut();
                core::hint::black_box(&*tasks);
                crate::fault_fixture::trusted_fault()
            })
        }
        #[cfg(cortexos_case = "fault-matrix")]
        pub fn assert_fault_table_borrowed() {
            free(|cs| assert!(TASKS.borrow(cs).try_borrow().is_err()));
        }
        #[cfg(any(cortexos_case = "boot-pending", cortexos_case = "protected-startup"))]
        include!("boot_binding_scheduler.rs");
        #[cfg(cortexos_case = "protected-startup")]
        pub(crate) fn assert_startup_unpublished() {
            free(|cs| {
                assert_eq!(CURRENT_PID.load(Ordering::Relaxed), INVALID_PID);
                assert!(!SCHED_STARTED.load(Ordering::Relaxed));
                assert!(!BOOT_PENDING.load(Ordering::Relaxed));
                assert_eq!(READY_MASK.load(Ordering::Relaxed), 0);
                let tasks = TASKS.borrow(cs).borrow();
                assert!(tasks[0].is_some());
                assert!(tasks[1..].iter().all(Option::is_none));
                assert_eq!(tasks[0].as_ref().unwrap().privilege, TaskPrivilege::Trusted);
            });
        }
        #[cfg(cortexos_case = "protected-startup")]
        pub(crate) fn assert_startup_selected_not_armed() {
            free(|cs| {
                assert_eq!(CURRENT_PID.load(Ordering::Relaxed), 1);
                assert!(!SCHED_STARTED.load(Ordering::Relaxed));
                assert!(!BOOT_PENDING.load(Ordering::Relaxed));
                let tasks = TASKS.borrow(cs).borrow();
                assert_eq!(tasks[1].as_ref().unwrap().state, super::tcb::TaskState::Running);
                assert!(tasks[..6].iter().all(Option::is_some));
                assert!(tasks[6..].iter().all(Option::is_none));
            });
        }
        #[cfg(cortexos_case = "boot-rollback")]
        pub fn assert_unpublished_app() {
            free(|cs| {
                assert_eq!(CURRENT_PID.load(Ordering::Relaxed), INVALID_PID);
                assert!(!SCHED_STARTED.load(Ordering::Relaxed));
                assert!(!BOOT_PENDING.load(Ordering::Relaxed));
                assert_eq!(READY_MASK.load(Ordering::Relaxed), 1 << 7);
                let tasks = TASKS.borrow(cs).borrow();
                for (pid, task) in tasks.iter().enumerate() {
                    if pid > 1 { assert!(task.is_none()); continue; }
                    let task = task.as_ref().unwrap();
                    assert_eq!(task.pid, pid);
                    assert_eq!(task.state, super::tcb::TaskState::Ready);
                    assert_eq!(task.privilege, TaskPrivilege::Trusted);
                    assert_eq!(task.base_priority, 7);
                    assert_eq!(task.priority, 7);
                    assert!(task.priority_boosts.iter().all(|&n| n == 0));
                    assert_eq!(task.remaining_slice, DEFAULT_TIME_SLICE_TICKS);
                    // Idle is a fallback, not a member of the ordinary ready list.
                    assert_eq!(task.in_ready_queue, pid == 1);
                    assert_eq!(task.ready_prev, None);
                    assert_eq!(task.ready_next, None);
                    assert!(!task.has_timeout && !task.in_timeout_queue);
                    assert!(task.timeout_prev.is_none() && task.timeout_next.is_none());
                    assert_eq!(task.timeout_rounds, 0);
                    assert_eq!(task.wake_tick, 0);
                    assert_eq!(task.runtime_ticks, 0);
                    assert!(!task.heartbeat_registered);
                    assert_eq!(task.heartbeat_timeout_ticks, 0);
                    assert_eq!(task.heartbeat_last_seen_tick, 0);
                    assert_eq!(task.sp as usize, (task.stack_end as usize & !7) - 18 * 4);
                }
                let ready = READY_QUEUES.borrow(cs).borrow();
                for priority in 0..MAX_PRIORITY {
                    assert_eq!(ready.heads[priority], if priority == 7 { Some(1) } else { None });
                    assert_eq!(ready.tails[priority], if priority == 7 { Some(1) } else { None });
                    assert_eq!(ready.counts[priority], if priority == 7 { 1 } else { 0 });
                }
                let wheel = TIMEOUT_WHEEL.borrow(cs).borrow();
                assert!(wheel.heads.iter().all(Option::is_none));
                assert!(wheel.tails.iter().all(Option::is_none));
                assert_eq!(wheel.last_tick, 0);
                assert!(STACK_SAMPLES.borrow(cs).borrow().iter().all(|s| s.free().is_none()));
            });
        }
    }
    #[cfg(not(any(cortexos_rpc_identity_fixture,feature="output-pressure",cortexos_case = "protected-startup",cortexos_rpc_deadline_fixture,cortexos_case = "rpc-accept",cortexos_case = "rpc-submit",cortexos_case="uart-wrap",cortexos_case="queue-wrap",cortexos_case="wait-wrap",cortexos_probe_frame_fixture)))]
    #[path = "../../../../src/task/protection.rs"]
    pub mod protection;
    #[cfg(any(cortexos_rpc_identity_fixture,feature="output-pressure",cortexos_case = "protected-startup",cortexos_rpc_deadline_fixture,cortexos_case = "rpc-accept",cortexos_case = "rpc-submit",cortexos_case="uart-wrap",cortexos_case="queue-wrap",cortexos_case="wait-wrap",cortexos_probe_frame_fixture))]
    mod protection_impl {
        include!("../../../src/task/protection.rs");
        #[cfg(feature="output-pressure")]
        pub fn output_pressure_storage()->([u32;2],bool){
            let queues=core::array::from_fn(|slot|channels::inspect(slot).unwrap());
            free(|cs|(queues,COPIES.borrow(cs).borrow().iter().all(|row|row.iter().all(|b|*b==0))))
        }
        #[cfg(feature="output-pressure")]
        pub fn output_pressure_pending(pid:usize)->bool{free(|cs|WAITS.borrow(cs).borrow().ticket(pid).is_some())}
        #[cfg(all(cortexos_case = "protected-startup", not(feature = "mpu-probe")))]
        pub(crate) fn probe_services_installed()->bool {
            free(|cs|SERVICES.borrow(cs).borrow().is_some())
        }
        #[cfg(feature="timing-hooks")]
        pub(crate) fn timing_sender_accept()->bool {
            free(|cs|SERVICES.borrow(cs).borrow().as_ref().is_some_and(|p|
                p.authorize(5,crate::protected_app_config::SREQ,Operation::RpcAccept).is_ok()))
        }
        #[cfg(cortexos_case="wait-wrap")]
        pub fn wait_wrap_ticket()->super::wait::Ticket{free(|cs|WAITS.borrow(cs).borrow().ticket(2).unwrap())}
        #[cfg(cortexos_case="wait-wrap")]
        pub fn wait_wrap_stale(ticket:super::wait::Ticket,key:super::wait::WaitKey)->bool{
            free(|cs|matches!(WAITS.borrow(cs).borrow_mut().finish(ticket,key,super::wait::Outcome::Granted,crate::timer::systick::now()),Err(super::wait::CompleteError::StaleTicket)))
        }
        #[cfg(cortexos_case="wait-wrap")]
        pub fn wait_wrap_storage()->(bool,bool){free(|cs|{
            let token=SIGNALS.borrow(cs).borrow().tokens[0];let copies=COPIES.borrow(cs).borrow().iter().all(|row|row.iter().all(|b|*b==0));(token,copies)
        })}
        #[cfg(cortexos_case="queue-wrap")]
        pub fn queue_wrap_ticket()->super::wait::Ticket{free(|cs|WAITS.borrow(cs).borrow().ticket(2).unwrap())}
        #[cfg(cortexos_case="queue-wrap")]
        pub fn queue_wrap_stale(ticket:super::wait::Ticket,key:super::wait::WaitKey)->bool{
            free(|cs|matches!(WAITS.borrow(cs).borrow_mut().finish(ticket,key,super::wait::Outcome::Granted,crate::timer::systick::now()),Err(super::wait::CompleteError::StaleTicket)))
        }
        #[cfg(cortexos_case="queue-wrap")]
        pub fn queue_wrap_copy(expected:&[u8])->bool{
            queue_wrap_copy_for(2,expected)
        }
        #[cfg(cortexos_case="queue-wrap")]
        pub fn queue_wrap_copy_for(pid:usize,expected:&[u8])->bool{
            free(|cs|{let copies=COPIES.borrow(cs).borrow();copies[pid][..expected.len()]==*expected&&copies[pid][expected.len()..].iter().all(|b|*b==0)})
        }
        #[cfg(cortexos_case="queue-wrap")]
        pub fn queue_wrap_busy_copy_preserved(live:super::domain::Region,expected:&[u8])->bool{
            let Some(super::domain::TaskPrivilege::Protected(domain))=scheduler::task_privilege(2) else{return false;};
            let before=probe_wait_snapshot();
            let result=channels::send(0,domain.arena.start,1,0,super::wait::Wait::Poll,domain,live);
            result==Err(super::syscall_abi::Error::new(super::syscall_abi::ErrorCode::Busy))
                &&before==probe_wait_snapshot()&&queue_wrap_copy(expected)
        }
        #[cfg(cortexos_case="queue-wrap")]
        pub fn queue_wrap_storage()->([u32;2],bool){
            let queues=core::array::from_fn(|slot|channels::inspect(slot).unwrap());
            let zero=free(|cs|COPIES.borrow(cs).borrow().iter().all(|row|row.iter().all(|b|*b==0)));(queues,zero)
        }
        #[cfg(cortexos_rpc_identity_fixture)]
        pub fn rpc_identity_storage()->([u32;2],bool,super::wait::WaitStats,usize) {
            let queues=core::array::from_fn(|slot|channels::inspect(slot).unwrap());
            free(|cs|{
                let zero=COPIES.borrow(cs).borrow().iter().all(|row|row.iter().all(|b|*b==0));
                let waits=WAITS.borrow(cs).borrow();
                (queues,zero,waits.stats(),waits.pending_count())
            })
        }
        #[cfg(feature="rpc-reply-pressure")]
        pub fn rpc_reply_pressure_storage()->([u32;2],bool,bool,bool){
            let queues=core::array::from_fn(|slot|channels::inspect(slot).unwrap());
            free(|cs|{
                let zero=COPIES.borrow(cs).borrow().iter().all(|row|row.iter().all(|b|*b==0));
                let waits=WAITS.borrow(cs).borrow();
                (queues,zero,waits.ticket(1).is_some(),waits.ticket(2).is_some())
            })
        }
        #[cfg(cortexos_case="uart-wrap")]
        pub fn uart_wrap_copies_zero()->bool{free(|cs|COPIES.borrow(cs).borrow().iter().all(|row|row.iter().all(|b|*b==0)))}
        #[cfg(cortexos_case = "rpc-accept")]
        pub fn rpc_accept_queues()->[u32;2] {core::array::from_fn(|slot|channels::inspect(slot).unwrap())}
        #[cfg(cortexos_case = "rpc-submit")]
        pub fn rpc_submit_copy(pid:usize,expected:&[u8])->bool {
            free(|cs|{let copies=COPIES.borrow(cs).borrow();copies[pid][..expected.len()]==*expected&&copies[pid][expected.len()..].iter().all(|b|*b==0)})
        }
        #[cfg(cortexos_case = "rpc-submit")]
        pub fn rpc_submit_storage()->([u32;2],bool) {
            let queues=core::array::from_fn(|slot|channels::inspect(slot).unwrap());
            let zero=free(|cs|COPIES.borrow(cs).borrow().iter().all(|row|row.iter().all(|b|*b==0)));(queues,zero)
        }
        #[cfg(feature="rpc-submit-pressure")]
        pub fn rpc_submit_tickets()->[Option<super::wait::Ticket>;3]{
            free(|cs|{let waits=WAITS.borrow(cs).borrow();core::array::from_fn(|i|waits.ticket(i+2))})
        }
        #[cfg(all(cortexos_case = "protected-startup",feature = "joint-load"))]
        pub fn joint_queues()->[u32;7] {
            [5,6,7,8,9,10,11].map(|slot|channels::inspect(slot).unwrap())
        }
        #[cfg(all(cortexos_case = "protected-startup",feature = "joint-load"))]
        pub fn joint_copies_zero()->bool {
            free(|cs|COPIES.borrow(cs).borrow().iter().all(|row|row.iter().all(|b|*b==0)))
        }
        #[cfg(all(cortexos_case = "protected-startup",feature = "joint-load"))]
        pub fn joint_storage()->([u32;7],bool) {
            (joint_queues(),joint_copies_zero())
        }
    }
    #[cfg(any(cortexos_rpc_identity_fixture,feature="output-pressure",cortexos_case = "protected-startup",cortexos_rpc_deadline_fixture,cortexos_case = "rpc-accept",cortexos_case = "rpc-submit",cortexos_case="uart-wrap",cortexos_case="queue-wrap",cortexos_case="wait-wrap",cortexos_probe_frame_fixture))]
    pub mod protection {
        pub use super::protection_impl::*;
        pub unsafe extern "C" fn dispatch(sp: *mut u32, exc_return: u32) {
            #[cfg(feature="output-pressure")]
            let output=crate::tx_worker_fixture::before(sp,exc_return);
            #[cfg(feature="timing-hooks")]
            unsafe{crate::timing_fixture::report_panic(sp,exc_return);}
            #[cfg(cortexos_case="wait-wrap")]
            let wait=crate::wait_wrap_fixture::before(sp,exc_return);
            #[cfg(cortexos_case="queue-wrap")]
            let queue=crate::queue_wrap_fixture::before(sp,exc_return);
            #[cfg(cortexos_case = "rpc-submit")]
            let submit=crate::rpc_submit_fixture::before(sp,exc_return);
            #[cfg(cortexos_case = "rpc-accept")]
            let accept=crate::rpc_accept_fixture::before(sp,exc_return);
            #[cfg(all(cortexos_case = "protected-startup",not(any(feature="joint-load",feature="timing-hooks"))))]
            let observed = crate::rpc_timing::before(sp, exc_return);
            #[cfg(all(cortexos_case = "protected-startup",not(any(feature="joint-load",feature="timing-hooks"))))]
            let log = crate::output_fairness_fixture::before_log(sp, exc_return);
            #[cfg(all(cortexos_case = "protected-startup",feature = "joint-load"))]
            let joint = crate::joint_load_fixture::before_log(sp, exc_return);
            #[cfg(all(cortexos_case = "protected-startup",feature = "joint-load"))]
            let joint_rpc = crate::joint_load_fixture::rpc_before(sp, exc_return);
            #[cfg(all(cortexos_case = "protected-startup", feature = "joint-load"))]
            let baseline = crate::baseline_ack_fixture::before(sp,exc_return);
            #[cfg(cortexos_rpc_deadline_fixture)]
            let rpc=crate::rpc_deadline_fixture::before(sp,exc_return);
            #[cfg(cortexos_probe_frame_fixture)]
            let frame=crate::probe_frame_fixture::before(sp,exc_return);
            unsafe { super::protection_impl::dispatch(sp, exc_return); }
            #[cfg(feature="output-pressure")]
            crate::tx_worker_fixture::after(output);
            #[cfg(cortexos_case="wait-wrap")]
            crate::wait_wrap_fixture::after(wait);
            #[cfg(cortexos_case="queue-wrap")]
            crate::queue_wrap_fixture::after(queue);
            #[cfg(cortexos_case = "rpc-submit")]
            crate::rpc_submit_fixture::after(submit);
            #[cfg(cortexos_case = "rpc-accept")]
            crate::rpc_accept_fixture::after(accept);
            #[cfg(all(cortexos_case = "protected-startup", feature = "joint-load"))]
            crate::baseline_ack_fixture::after(baseline);
            #[cfg(all(cortexos_case = "protected-startup",not(any(feature="joint-load",feature="timing-hooks"))))]
            crate::output_fairness_fixture::after_log(log);
            #[cfg(all(cortexos_case = "protected-startup",feature = "joint-load"))]
            crate::joint_load_fixture::after_log(joint);
            #[cfg(all(cortexos_case = "protected-startup",feature = "joint-load"))]
            crate::joint_load_fixture::rpc_after(joint_rpc);
            #[cfg(all(cortexos_case = "protected-startup",not(any(feature="joint-load",feature="timing-hooks"))))]
            crate::rpc_timing::after(observed);
            #[cfg(cortexos_rpc_deadline_fixture)]
            crate::rpc_deadline_fixture::after(rpc);
            #[cfg(cortexos_probe_frame_fixture)]
            crate::probe_frame_fixture::after(frame,sp);
        }
        #[cfg(cortexos_rpc_deadline_fixture)]
        pub fn on_tick(now:u32){if !crate::rpc_deadline_fixture::defer_tick(now){super::protection_impl::on_tick(now);}}
        #[cfg(cortexos_case = "rpc-accept")]
        pub fn on_tick(now:u32){if !crate::rpc_accept_fixture::defer_tick(now){super::protection_impl::on_tick(now);}}
        #[cfg(cortexos_case = "rpc-submit")]
        pub fn on_tick(now:u32){if !crate::rpc_submit_fixture::defer_tick(now){super::protection_impl::on_tick(now);}}
        #[cfg(cortexos_case="queue-wrap")]
        pub fn on_tick(now:u32){if !crate::queue_wrap_fixture::defer_tick(now){super::protection_impl::on_tick(now);}}
        #[cfg(cortexos_case="wait-wrap")]
        pub fn on_tick(now:u32){if !crate::wait_wrap_fixture::defer_tick(now){super::protection_impl::on_tick(now);}}
    }
    #[path = "../../../../src/task/service_policy.rs"]
    pub mod service_policy;
    pub mod probe {
        #[cfg(feature = "mpu-probe")]
        include!("../../../src/task/probe.rs");
        #[cfg(not(feature = "mpu-probe"))]
        pub const CASE: &str = env!("CORTEXOS_MPU_CASE");
    }
    pub mod context {
        include!("../../../src/task/context.rs");
    }
}
mod timer {
    pub mod systick {
        include!("../../../src/timer/systick.rs");
        #[cfg(any(cortexos_case = "rpc-wrap",cortexos_case = "rpc-accept",cortexos_case = "rpc-submit",cortexos_case="uart-wrap",cortexos_case="queue-wrap",cortexos_case="wait-wrap"))]
        static SEEDS: AtomicU32 = AtomicU32::new(0);
        #[cfg(any(cortexos_case = "rpc-wrap",cortexos_case = "rpc-accept",cortexos_case = "rpc-submit",cortexos_case="uart-wrap",cortexos_case="queue-wrap",cortexos_case="wait-wrap"))]
        pub fn seed_before_init(syst: &mut cortex_m::peripheral::SYST, tick: u32) {
            assert!(!syst.is_counter_enabled() && !syst.is_interrupt_enabled());
            assert_eq!(SEEDS.compare_exchange(0, 1, Ordering::Relaxed, Ordering::Relaxed), Ok(0));
            assert_eq!(TICKS.compare_exchange(0, tick, Ordering::Relaxed, Ordering::Relaxed), Ok(0));
        }
        #[cfg(any(cortexos_case = "rpc-wrap",cortexos_case = "rpc-accept",cortexos_case = "rpc-submit",cortexos_case="uart-wrap",cortexos_case="queue-wrap",cortexos_case="wait-wrap"))]
        pub fn seed_count() -> u32 { SEEDS.load(Ordering::Relaxed) }
    }
    pub mod soft_timer {
        include!("../../../src/timer/soft_timer.rs");
    }
}

fn finish(success: bool) -> ! {
    debug::exit(if success {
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
    pub fn init() {
        #[cfg(cortexos_case = "protected-startup")]
        crate::protected_startup_fixture::core_configured();
    }
    pub fn emergency_log_line(msg: &str) {
        hprintln!("{}", msg);
    }
    pub fn emergency_write_fmt(args: core::fmt::Arguments<'_>) {
        cortex_m_semihosting::hprint!("{}", args);
    }
    pub fn emergency_write_str(msg: &str) {
        cortex_m_semihosting::hprint!("{}", msg);
    }
    pub fn probe_result(result: u32) -> ! {
        #[cfg(cortexos_probe_frame_fixture)]
        if result==0 {crate::probe_frame_fixture::emit();}
        #[cfg(cortexos_command_worker_fixture)]
        {
            crate::command_worker_fixture::baseline_receipt();
            let (s,pending)=task::protection::probe_wait_snapshot();
            hprintln!("MPU_WAIT_STATS started={} granted={} timed_out={} cancelled={} pending={} table_bytes={} switches={} failed={}",s.started,s.granted,s.timed_out,s.cancelled,pending,core::mem::size_of::<task::wait::WaitTable<8>>(),task::scheduler::trace_counters().context_switches,s.failed);
            let (steps,bytes,tasks)=crate::command_worker_fixture::receipt();
            let (led,pwm,percent,starts,feeds)=crate::health_io::app_stats();
            hprintln!("COMMAND_WORKER_RESULT steps={} bytes={} task_mask={} led_calls={} pwm_calls={} percent={} starts={} feeds={} full_scans={}",steps,bytes,tasks,led,pwm,percent,starts,feeds,task::scheduler::probe_full_stack_scans());
            let ids=crate::command_worker_fixture::task_ids();
            hprintln!("APP_BOOT_IDENTITIES command={} rx={} tx={} health={} sender={} members={}",ids.command(),ids.rx(),ids.tx(),ids.health(),ids.sender(),ids.members());
            let (rejections,seen,first_switch_tick)=crate::command_worker_fixture::boot_receipt();
            hprintln!("BOOT_START_RESULT completed={} rejections={} seen={} first_switch_tick={} prototype_permissions=0",task::context::startup::completed(),rejections,seen,first_switch_tick);
            for pid in ids.as_array() {let t=task::scheduler::task_diagnostics_cached(pid).unwrap();hprintln!("COMMAND_WORKER_TASK pid={} stack_total={} stack_free_low={} heartbeat_age={}",pid,t.stack_size_words,t.stack_free_low_water_words,t.heartbeat_age_ticks);}
        }
        #[cfg(cortexos_rx_worker_fixture)]
        {
            let t=task::scheduler::task_diagnostics_cached(1).unwrap();
            hprintln!("RX_WORKER_RESULT continuous={} verified={} stack_total={} stack_free_low={} heartbeat_age={}",crate::rx_worker_fixture::continuous(),crate::rx_worker_fixture::verified(),t.stack_size_words,t.stack_free_low_water_words,t.heartbeat_age_ticks);
        }
        #[cfg(cortexos_case = "sender-worker")]
        if task::probe::CASE=="sender-worker" {
            let (bytes,lines,resets,polls,idle,exact)=crate::sender_worker_fixture::receipt();
            let t=task::scheduler::task_diagnostics_cached(1).unwrap();
            hprintln!("SENDER_WORKER_RESULT bytes={} raw_lines={} resets={} polls={} idle_seen={} exact={} stack_total={} stack_free_low={} heartbeat_age={}",bytes,lines,resets,polls,idle,exact,t.stack_size_words,t.stack_free_low_water_words,t.heartbeat_age_ticks);
        }
        #[cfg(all(cortexos_case = "tx-worker",not(feature="output-pressure")))]
        if task::probe::CASE=="tx-worker" {
            let (bytes,idle,diagnostic,space,drain)=crate::tx_worker_fixture::receipt();
            hprintln!("TX_WORKER_RESULT bytes={} idle_seen={} diagnostic_idle_seen={} first_space={} drain_start={}",bytes,idle,diagnostic,space,drain);
            let task=task::scheduler::task_diagnostics_cached(4).unwrap();
            hprintln!("TX_WORKER_TASK stack_total={} stack_free_low={} heartbeat_age={} full_scans={}",task.stack_size_words,task.stack_free_low_water_words,task.heartbeat_age_ticks,task::scheduler::probe_full_stack_scans());
        }
        if task::probe::CASE=="health-worker" {
            let (starts,feeds,scans)=crate::health_io::worker_stats();
            hprintln!("HEALTH_WORKER_RESULT tick={} starts={} feeds={} full_scans={}",timer::systick::now(),starts,feeds,scans);
        }
        if task::probe::CASE == "rx-stats" && result != 0 {
            let mut ids = [0; 8];
            let count = task::scheduler::list_tasks(&mut ids);
            hprintln!("RX_STATS_FAILURE tick={}", timer::systick::now());
            for &pid in &ids[..count] {
                hprintln!("RX_STATS_TASK {:?}", task::scheduler::task_diagnostics(pid));
            }
        }
        let valid = cfg!(cortexos_success_fixture)
            && result == 0
            && (task::probe::CASE != "health" || crate::health_io::verified());
        #[cfg(cortexos_uart_deadline_fixture)]
        let valid=valid && crate::uart_fixture::verified();
        #[cfg(cortexos_case = "uart-multi")]
        let valid=valid && crate::uart_multi_fixture::verified();
        #[cfg(cortexos_rpc_deadline_fixture)]
        let valid=valid && crate::rpc_deadline_fixture::verified();
        #[cfg(cortexos_case = "rpc-accept")]
        let valid=valid && crate::rpc_accept_fixture::verified();
        #[cfg(cortexos_case = "rpc-submit")]
        let valid=valid && crate::rpc_submit_fixture::verified();
        #[cfg(cortexos_rpc_identity_fixture)]
        let valid=valid && crate::rpc_identity_fixture::emit();
        #[cfg(cortexos_case="queue-wrap")]
        let valid=valid && crate::queue_wrap_fixture::verified();
        #[cfg(cortexos_case="wait-wrap")]
        let valid=valid && crate::wait_wrap_fixture::verified();
        #[cfg(cortexos_case = "output")]
        let valid=valid && (task::probe::CASE != "output" || crate::output_fixture::verified());
        let valid=valid && (task::probe::CASE!="health-worker" || crate::health_io::worker_verified());
        #[cfg(cortexos_case = "tx-worker")]
        let valid=valid && (task::probe::CASE!="tx-worker" || crate::tx_worker_fixture::verified());
        #[cfg(cortexos_case = "sender-worker")]
        let valid=valid && (task::probe::CASE!="sender-worker" || crate::sender_worker_fixture::verified());
        #[cfg(cortexos_rx_worker_fixture)]
        let valid=valid && crate::rx_worker_fixture::verified();
        #[cfg(cortexos_command_worker_fixture)]
        let valid=valid && crate::command_worker_fixture::verified();
        #[cfg(cortexos_case = "protected-startup")]
        let valid=valid && crate::protected_startup_fixture::success_receipt();
        #[cfg(cortexos_case = "boot-rollback")]
        let valid=valid && crate::boot_rollback::verified();
        #[cfg(any(cortexos_rpc_identity_fixture,cortexos_rpc_deadline_fixture,cortexos_case="rpc-accept",cortexos_case="rpc-submit",cortexos_uart_deadline_fixture,cortexos_case="queue-wrap",cortexos_case="wait-wrap"))]
        let valid={
            let(msp,boundary)=trusted_stack::boundary();
            hprintln!("QEMU_RUNTIME_STACK fixture={} msp={} boundary={}",task::probe::CASE,msp,boundary);
            valid&&boundary
        };
        hprintln!(
            "{} MPU case={} result={}",
            if valid { "PASS" } else { "FAIL" },
            task::probe::CASE,
            result
        );
        finish(valid)
    }
    pub fn fault_write_record(record: &crate::task::fault::Record,
        privilege: Option<crate::task::domain::TaskPrivilege>) {
        #[cfg(cortexos_probe_frame_fixture)]
        crate::probe_frame_fixture::emit();
        #[cfg(cortexos_case = "fault-matrix")]
        {
            crate::production_log::fault_write_record(record, privilege);
            crate::fault_fixture::verify();
        }
        #[cfg(not(cortexos_case = "fault-matrix"))]
        {
        let published=crate::task::fault::RECORD.snapshot().expect("missing fault record");
        assert_eq!(*record,published);
        assert_eq!(record.registers.cfsr,unsafe {(0xE000_ED28 as *const u32).read_volatile()});
        struct Sink;
        impl crate::task::fault_text::Sink for Sink {
            fn write_bytes(&mut self, bytes: &[u8]) -> bool {
                cortex_m_semihosting::hprint!("{}", core::str::from_utf8(bytes).expect("fault text ASCII"));
                true
            }
        }
        assert!(crate::task::fault_text::write_with(&mut Sink, record, privilege));
        let cfsr = unsafe { (0xE000_ED28 as *const u32).read_volatile() };
        let mmfar = unsafe { (0xE000_ED34 as *const u32).read_volatile() };
        #[cfg(cortexos_fp_fixture)]
        {
            let cpacr = unsafe { (0xE000_ED88 as *const u32).read_volatile() };
            let valid = crate::fp_fixture::denial_verified(cfsr, cpacr);
            hprintln!("{} MPU case={} expected-fault cfsr={:#x} mmfar={:#x}",
                if valid { "PASS" } else { "FAIL" }, task::probe::CASE, cfsr, mmfar);
            finish(valid)
        }
        #[cfg(cortexos_case = "domain-matrix")]
        {
            let valid = crate::domain_matrix::fault(cfsr, mmfar);
            hprintln!("{} MPU case=domain-matrix expected-fault cfsr={:#x} mmfar={:#x}",
                if valid {"PASS"} else {"FAIL"}, cfsr, mmfar);
            finish(valid)
        }
        #[cfg(not(any(cortexos_fp_fixture, cortexos_case = "domain-matrix")))]
        {
            let expected = match task::probe::CASE {
                "kernel" => Some(0x2000_0000),
                "cross-domain" => Some(0x2001_8000),
                "peripheral" => Some(0x4000_0000),
                "guard" => Some(0x2001_6000),
                "stale-region" => Some(0x2001_0000),
                _ => None,
            };
            let valid = if task::probe::CASE == "execute" {
                cfsr & 1 != 0
            } else {
                expected.is_some_and(|address| cfsr & 0x82 == 0x82 && mmfar == address)
            };
            hprintln!(
                "{} MPU case={} expected-fault cfsr={:#x} mmfar={:#x}",
                if valid { "PASS" } else { "FAIL" },
                task::probe::CASE,
                cfsr,
                mmfar
            );
            finish(valid)
        }
        }
    }
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo<'_>) -> ! {
    #[cfg(feature="timing-hooks")]
    crate::timing_fixture::panic_if_unprivileged(info);
    #[cfg(cortexos_case = "protected-startup")]
    crate::protected_startup_fixture::on_panic(info);
    #[cfg(not(cortexos_case = "protected-startup"))]
    {
    let exception:u32;
    unsafe {core::arch::asm!("mrs {0}, ipsr",out(reg) exception,options(nostack));}
    if exception==0 && cortex_m::register::control::read().npriv().is_unprivileged() {
        let line=info.location().map_or(0,|l|l.line());
        let _=task::protection::call(task::protection::PROBE_RESULT,0x10000|line,0,0);
        loop {core::hint::spin_loop();}
    }
    hprintln!("FAIL panic: {}", info);
    finish(false)
    }
}

#[entry]
fn main() -> ! {
    hprintln!("MPU native runtime case={}", task::probe::CASE);
    #[cfg(cortexos_case = "protected-startup")]
    crate::protected_startup_fixture::run();
    #[cfg(not(cortexos_case = "protected-startup"))]
    {
    let mut cp = cortex_m::Peripherals::take().unwrap();
    #[cfg(feature="uart-pressure")]
    let cycles=uart_pressure_case::CYCLES;
    #[cfg(feature="queue-pressure")]
    let cycles=queue_pressure_case::CYCLES;
    #[cfg(feature="rpc-reply-pressure")]
    let cycles=rpc_reply_pressure_case::CYCLES;
    #[cfg(feature="rpc-submit-pressure")]
    let cycles=rpc_submit_pressure_case::CYCLES;
    #[cfg(feature="wait-pressure")]
    let cycles=wait_pressure_case::CYCLES;
    #[cfg(feature="output-pressure")]
    let cycles=output_pressure_case::CYCLES;
    #[cfg(not(any(feature="uart-pressure",feature="queue-pressure",feature="rpc-reply-pressure",feature="rpc-submit-pressure",feature="wait-pressure",feature="output-pressure")))]
    let cycles = if task::probe::CASE=="health" {16_000} else if matches!(task::probe::CASE,"command-worker"|"boot-pending"|"boot-rollback") {160_000} else if matches!(task::probe::CASE,"health-worker"|"tx-worker"|"sender-worker") {80_000} else {1_600_000};
    let tick = task::context::startup::TickConfig::from_cycles(cycles).unwrap();
    task::context::startup::configure_systick(&mut cp.SCB, &mut cp.SYST, tick).unwrap();
    #[cfg(cortexos_case = "rpc-wrap")]
    {
        rpc_deadline_fixture::select_wrap();
        timer::systick::seed_before_init(&mut cp.SYST, rpc_deadline_case::WRAP_SEED);
    }
    #[cfg(cortexos_case = "rpc-accept")]
    {
        rpc_accept_fixture::select();
        timer::systick::seed_before_init(&mut cp.SYST, rpc_deadline_case::WRAP_SEED);
    }
    #[cfg(cortexos_case = "rpc-submit")]
    {
        rpc_submit_fixture::select();
        timer::systick::seed_before_init(&mut cp.SYST, rpc_deadline_case::WRAP_SEED);
    }
    #[cfg(cortexos_case="uart-wrap")]
    {
        uart_deadline_fixture::select_wrap();
        timer::systick::seed_before_init(&mut cp.SYST,uart_deadline_case::WRAP_SEED);
    }
    #[cfg(cortexos_case="queue-wrap")]
    {
        queue_wrap_fixture::select();
        timer::systick::seed_before_init(&mut cp.SYST,queue_wrap_case::WRAP_SEED);
    }
    #[cfg(cortexos_case="wait-wrap")]
    {
        wait_wrap_fixture::select();
        timer::systick::seed_before_init(&mut cp.SYST,wait_wrap_case::WRAP_SEED);
    }
    task::scheduler::init();
    timer::soft_timer::init();
    #[cfg(cortexos_base_fixture)]
    task::probe::reject_before_protection_init();
    #[cfg(cortexos_case = "boot-rollback")]
    boot_rollback::before_mpu();
    task::protection::init().unwrap();
    #[cfg(cortexos_rpc_identity_fixture)]
    rpc_identity_fixture::run();
    #[cfg(any(cortexos_rpc_deadline_fixture,cortexos_case = "rpc-accept",cortexos_case = "rpc-submit",cortexos_case="uart-wrap",cortexos_case="queue-wrap",cortexos_case="wait-wrap",cortexos_case = "uart-multi"))]
    {
        let prepared=kernel::prepare_start_with_systick().unwrap();
        #[cfg(cortexos_rpc_deadline_fixture)]
        rpc_deadline_fixture::register();
        #[cfg(cortexos_case = "rpc-accept")]
        rpc_accept_fixture::register();
        #[cfg(cortexos_case = "rpc-submit")]
        rpc_submit_fixture::register();
        #[cfg(cortexos_case = "uart-multi")]
        uart_multi_fixture::register();
        #[cfg(cortexos_case="uart-wrap")]
        uart_fixture::register();
        #[cfg(cortexos_case="queue-wrap")]
        queue_wrap_fixture::register();
        #[cfg(cortexos_case="wait-wrap")]
        wait_wrap_fixture::register();
        #[cfg(any(cortexos_rpc_deadline_fixture,cortexos_case="rpc-accept",cortexos_case="rpc-submit",cortexos_case="uart-wrap",cortexos_case="queue-wrap",cortexos_case="wait-wrap"))]
        trusted_stack::assert_boundary(task::probe::CASE);
        kernel::start_prepared(prepared);
    }
    #[cfg(cortexos_case = "fault-matrix")]
    fault_fixture::run();
    #[cfg(cortexos_case = "irq-context")]
    irq_fixture::run();
    #[cfg(cortexos_case = "msp-watermark")]
    msp_fixture::run();
    #[cfg(not(any(cortexos_rpc_identity_fixture,cortexos_case = "fault-matrix", cortexos_case = "irq-context", cortexos_rpc_deadline_fixture, cortexos_case = "rpc-accept", cortexos_case = "rpc-submit",cortexos_case="uart-wrap",cortexos_case="queue-wrap",cortexos_case="wait-wrap", cortexos_case = "uart-multi", cortexos_case = "msp-watermark")))]
    {
    #[cfg(cortexos_base_fixture)]
    let base_prepared = kernel::prepare_start_with_systick().unwrap();
    #[cfg(feature="output-pressure")]
    let output_prepared = kernel::prepare_start_with_systick().unwrap();
    #[cfg(cortexos_command_worker_fixture)]
    let prepared=command_worker_fixture::prepare(&mut cp.SCB, &mut cp.SYST);
    #[cfg(cortexos_rx_worker_fixture)]
    rx_worker_fixture::register();
    #[cfg(cortexos_command_worker_fixture)]
    command_worker_fixture::register();
    #[cfg(cortexos_fp_fixture)]
    fp_fixture::register();
    #[cfg(cortexos_base_fixture)]
    task::probe::register();
    #[cfg(cortexos_case = "sender-worker")]
    sender_worker_fixture::register();
    #[cfg(cortexos_case = "tx-worker")]
    tx_worker_fixture::register();
    #[cfg(cortexos_case = "health-worker")]
    health_worker_fixture::register();
    #[cfg(cortexos_case = "rx-stats")]
    rx_stats_fixture::register();
    #[cfg(cortexos_case = "health")]
    health_fixture::register();
    #[cfg(cortexos_case = "output")]
    output_fixture::register();
    #[cfg(cortexos_case = "uart")]
    uart_fixture::register();
    #[cfg(cortexos_case = "uart")]
    trusted_stack::assert_boundary(task::probe::CASE);
    #[cfg(cortexos_command_worker_fixture)]
    command_worker_fixture::start(prepared);
    #[cfg(cortexos_fp_fixture)]
    fp_fixture::start();
    #[cfg(cortexos_base_fixture)]
    kernel::start_prepared(base_prepared);
    #[cfg(feature="output-pressure")]
    kernel::start_prepared(output_prepared);
    #[cfg(cortexos_case = "domain-matrix")]
    {
        let prepared = domain_matrix::register();
        kernel::start_prepared(prepared);
    }
    #[cfg(not(any(feature="output-pressure",cortexos_command_worker_fixture, cortexos_fp_fixture, cortexos_base_fixture, cortexos_case = "domain-matrix")))]
    task::scheduler::start_first_task()
    }
    }
}
