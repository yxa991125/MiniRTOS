//! CortexOS scheduling, synchronization and static kernel storage.
#![no_std]

#[cfg(target_arch = "arm")]
pub mod ipc;
pub mod mem;
#[cfg(target_arch = "arm")]
pub mod sync;
pub mod task;
pub mod timer;

#[cfg(target_arch = "arm")]
pub use task::scheduler;

/// Product firmware checks the resolved feature set, including Cargo unification.
pub const FIXTURES_ENABLED: bool = cfg!(any(
    feature = "boundary-fault-fixture",
    feature = "uart-fixture",
    feature = "qemu-fixture",
));
