//! Test composition only: all runtime bodies remain the production source files.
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
pub mod protection{
    include!("../../../src/task/protection.rs");
    use cortexos_services::protection::fixture as channels;
    use cortexos_arch_cm::critical::free;
    use cortexos_isolation::gate::{WAITS, COPIES};
    use cortexos_types::wait::{WaitKey, WaitKind};
    pub fn reference_queues()->[u32;5]{[5,8,9,10,11].map(|slot|channels::inspect(slot).unwrap())}
    pub fn reference_copies_zero()->bool{free(|cs|COPIES.borrow(cs).borrow().iter().all(|row|row.iter().all(|b|*b==0)))}
    pub fn reference_pending(pid:usize)->bool{free(|cs|WAITS.borrow(cs).borrow().ticket(pid).is_some())}
    pub fn reference_tx_waiting(pid:usize)->bool{
        free(|cs|{
            let waits=WAITS.borrow(cs).borrow();
            waits.ticket(pid).is_some_and(|ticket|waits.eligible(ticket,
                WaitKey{object:1,kind:WaitKind::UartTx},crate::timer::systick::now()))
        })
    }
}
#[path="../../../src/task/rpc.rs"] pub mod rpc;
pub mod scheduler {
    pub use cortexos_core::scheduler::*;
    #[cfg(feature="reference-authorization")]
    include!("svc_frame_lookup_fixture.rs");
}
#[path="../../../src/task/service_policy.rs"] pub mod service_policy;
#[path="../../../src/task/syscall_abi.rs"] pub mod syscall_abi;
#[path="../../../src/task/tcb.rs"] pub mod tcb;
#[path="../../../src/task/user_buffer.rs"] pub mod user_buffer;
#[path="../../../src/task/uart.rs"] pub mod uart;
#[path="../../../src/task/wait.rs"] pub mod wait;
