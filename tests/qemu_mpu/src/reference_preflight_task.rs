//! Test-only observations around unchanged production module bodies.
#[path="../../../src/task/context.rs"] pub mod context;
#[path="../../../src/task/critical.rs"] pub(crate) mod critical;
#[path="../../../src/task/diagnostics.rs"] pub mod diagnostics;
#[path="../../../src/task/domain.rs"] pub mod domain;
#[path="../../../src/task/fault.rs"] pub mod fault;
#[path="../../../src/task/fault_text.rs"] pub mod fault_text;
#[path="../../../src/task/health.rs"] pub mod health;
#[path="../../../src/task/stack_sample.rs"] pub mod stack_sample;
#[path="../../../src/task/image.rs"] pub mod image;
#[path="../../../src/task/message.rs"] pub mod message;
pub mod protection {
    include!("../../../src/task/protection.rs");
    pub fn reference_uninstalled() {
        free(|cs| {
            assert!(SERVICES.borrow(cs).borrow().is_none());
            assert_eq!(WAITS.borrow(cs).borrow().pending_count(), 0);
            assert!(COPIES.borrow(cs).borrow().iter().all(|row| row.iter().all(|&b| b == 0)));
            for slot in 0..MAX_SERVICE_OBJECTS {
                assert!(channels::inspect(slot).is_err());
            }
        });
    }
    pub fn reference_installed() -> bool { free(|cs| SERVICES.borrow(cs).borrow().is_some()) }
}
#[path="../../../src/task/rpc.rs"] pub mod rpc;
pub mod scheduler {
    include!("../../../src/task/scheduler.rs");
    pub fn reference_unpublished() {
        free(|cs| {
            assert_eq!(CURRENT_PID.load(Ordering::Relaxed), INVALID_PID);
            assert!(!SCHED_STARTED.load(Ordering::Relaxed));
            assert!(!BOOT_PENDING.load(Ordering::Relaxed));
            assert_eq!(READY_MASK.load(Ordering::Relaxed), 0);
            let queues = READY_QUEUES.borrow(cs).borrow();
            assert!(queues.heads.iter().chain(queues.tails.iter()).all(Option::is_none));
            assert!(queues.counts.iter().all(|&n| n == 0));
            let tasks = TASKS.borrow(cs).borrow();
            assert!(tasks[1..].iter().all(Option::is_none));
            let idle = tasks[0].as_ref().unwrap();
            assert_eq!(idle.state, super::tcb::TaskState::Ready);
            assert_eq!(idle.privilege, TaskPrivilege::Trusted);
            assert!(!idle.in_ready_queue);
        });
    }
}
#[path="../../../src/task/service_policy.rs"] pub mod service_policy;
#[path="../../../src/task/syscall_abi.rs"] pub mod syscall_abi;
#[path="../../../src/task/tcb.rs"] pub mod tcb;
#[path="../../../src/task/user_buffer.rs"] pub mod user_buffer;
#[path="../../../src/task/uart.rs"] pub mod uart;
#[path="../../../src/task/wait.rs"] pub mod wait;
