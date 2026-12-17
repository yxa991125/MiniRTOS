//! Test-only observations around unchanged production module bodies.
#[path="../../../apps/shared/context.rs"] pub mod context;
pub(crate) use cortexos_arch_cm::critical;
pub use cortexos_types::diagnostics;
pub use cortexos_types::domain;
pub use cortexos_isolation::fault;
pub use cortexos_types::fault_text;
pub use cortexos_types::health;
pub use cortexos_types::stack_sample;
pub use cortexos_core::task::image;
pub use cortexos_types::message;
pub mod protection {
    include!("../../../apps/shared/protection.rs");
    use cortexos_services::protection::fixture as channels;
    use cortexos_arch_cm::critical::free;
    use cortexos_isolation::gate::{WAITS, COPIES};
    use cortexos_types::service_policy::MAX_SERVICE_OBJECTS;
    pub fn reference_uninstalled() {
        free(|cs| {
            assert!(!probe_services_installed());
            assert_eq!(WAITS.borrow(cs).borrow().pending_count(), 0);
            let copies = COPIES.borrow(cs).borrow();
            for pid in 0..crate::kernel::MAX_TASKS {
                let row = copies.slice(pid, cortexos_types::config::MESSAGE_MAX_PAYLOAD).unwrap();
                assert!(row.iter().all(|&b| b == 0));
            }
            for slot in 0..MAX_SERVICE_OBJECTS {
                assert!(channels::inspect(slot).is_err());
            }
        });
    }
    pub fn reference_installed() -> bool { probe_services_installed() }
}
pub use cortexos_types::rpc;
pub mod scheduler {
    pub use cortexos_core::scheduler::*;
    use cortexos_arch_cm::critical::free;
    use super::domain::TaskPrivilege;
    pub fn reference_unpublished() {
        free(|cs| {
            assert_eq!(fixture::raw_pid(), fixture::INVALID_PID);
            assert!(!fixture::started());
            assert!(!fixture::boot_pending());
            assert_eq!(fixture::ready_mask(), 0);
            let queues = fixture::ready(cs);
            assert!(queues.heads.iter().chain(queues.tails.iter()).all(|&pid| pid == 0));
            assert!(queues.counts.iter().all(|&n| n == 0));
            let tasks = fixture::tasks(cs);
            assert!(tasks[1..].iter().all(|task| task.is_none()));
            let idle = tasks[0].as_ref().unwrap();
            assert_eq!(idle.state, super::tcb::TaskState::Ready);
            assert_eq!(idle.privilege, TaskPrivilege::Trusted);
            assert!(!idle.in_ready_queue);
        });
    }
}
pub use cortexos_types::service_policy;
pub use cortexos_types::syscall_abi;
pub use cortexos_core::task::tcb;
pub use cortexos_types::user_buffer;
pub use cortexos_types::uart;
pub use cortexos_types::wait;
