//! Test composition only: all runtime bodies remain the production source files.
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
pub mod protection{
    include!("../../../apps/shared/protection.rs");
    use cortexos_services::protection::fixture as channels;
    use cortexos_arch_cm::critical::free;
    use cortexos_isolation::gate::{WAITS, COPIES};
    use cortexos_types::wait::{WaitKey, WaitKind};
    pub fn reference_queues()->[u32;5]{[5,8,9,10,11].map(|slot|channels::inspect(slot).unwrap())}
    pub fn reference_copies_zero() -> bool {
        free(|cs| {
            let copies = COPIES.borrow(cs).borrow();
            (0..crate::kernel::MAX_TASKS).all(|pid| {
                let row = copies.slice(pid, cortexos_types::config::MESSAGE_MAX_PAYLOAD).unwrap();
                row.iter().all(|&b| b == 0)
            })
        })
    }
    pub fn reference_pending(pid:usize)->bool{free(|cs|WAITS.borrow(cs).borrow().ticket(pid).is_some())}
    pub fn reference_tx_waiting(pid:usize)->bool{
        free(|cs|{
            let waits=WAITS.borrow(cs).borrow();
            waits.ticket(pid).is_some_and(|ticket|waits.eligible(ticket,
                WaitKey{object:1,kind:WaitKind::UartTx},crate::timer::systick::now()))
        })
    }
}
pub use cortexos_types::rpc;
pub mod scheduler {
    pub use cortexos_core::scheduler::*;
    #[cfg(feature="reference-authorization")]
    include!("svc_frame_lookup_fixture.rs");
}
pub use cortexos_types::service_policy;
pub use cortexos_types::syscall_abi;
pub use cortexos_core::task::tcb;
pub use cortexos_types::user_buffer;
pub use cortexos_types::uart;
pub use cortexos_types::wait;
