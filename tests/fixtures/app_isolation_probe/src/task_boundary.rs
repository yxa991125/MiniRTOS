#[path = "../../../../src/task/context.rs"] pub mod context;
#[path = "../../../../src/task/critical.rs"] pub(crate) mod critical;
#[path = "../../../../src/task/diagnostics.rs"] pub mod diagnostics;
#[path = "../../../../src/task/domain.rs"] pub mod domain;
#[path = "../../../../src/task/fault.rs"] pub mod fault;
#[path = "../../../../src/task/fault_text.rs"] pub mod fault_text;
#[path = "../../../../src/task/health.rs"] pub mod health;
#[path = "../../../../src/task/stack_sample.rs"] pub mod stack_sample;
#[path = "../../../../src/task/image.rs"] pub mod image;
#[path = "../../../../src/task/message.rs"] pub mod message;
#[path = "../../../../src/task/protection.rs"] pub mod protection;
#[path = "../../../../src/task/rpc.rs"] pub mod rpc;
pub mod scheduler {
    include!("../../../../src/task/scheduler.rs");
    pub(crate) fn boundary_table_held() -> bool {
        free(|cs| TASKS.borrow(cs).try_borrow().is_err())
    }
    pub(crate) fn boundary_table_fault() -> ! {
        free(|cs| {
            let tasks=TASKS.borrow(cs).borrow_mut();
            core::hint::black_box(&*tasks);
            crate::trusted_boundary::held_then_fault(boundary_table_held())
        })
    }
}
#[path = "../../../../src/task/service_policy.rs"] pub mod service_policy;
#[path = "../../../../src/task/syscall_abi.rs"] pub mod syscall_abi;
#[path = "../../../../src/task/tcb.rs"] pub mod tcb;
#[path = "../../../../src/task/user_buffer.rs"] pub mod user_buffer;
#[path = "../../../../src/task/uart.rs"] pub mod uart;
#[path = "../../../../src/task/wait.rs"] pub mod wait;
