//! Bind the scheduler, architecture and service ABI to the selected platform.
pub use cortexos_arch_cm::critical;
pub use cortexos_core::task::{scheduler, tcb};
pub use cortexos_types::{diagnostics, domain};
#[path = "context.rs"]
pub mod context;

#[cfg(feature = "mpu")]
pub use cortexos_core::task::image;
#[cfg(feature = "mpu")]
pub use cortexos_isolation::fault;
#[cfg(feature = "mpu")]
pub use cortexos_types::{fault_text, health, message, rpc, service_policy, stack_sample, syscall_abi, uart, user_buffer, wait};
#[cfg(feature = "mpu")]
#[path = "protection.rs"]
pub mod protection;
