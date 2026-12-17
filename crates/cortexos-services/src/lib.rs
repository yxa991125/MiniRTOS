#![no_std]

#[cfg(target_arch = "arm")]
pub mod log;
#[cfg(target_arch = "arm")]
pub mod monitor;
#[cfg(all(target_arch = "arm", feature = "mpu"))]
pub mod protection;

/// Checked after Cargo feature unification by product firmware.
pub const FIXTURES_ENABLED: bool = NON_MESSAGE_FIXTURES_ENABLED || cfg!(feature = "message-fixture");
pub const NON_MESSAGE_FIXTURES_ENABLED: bool = cfg!(any(
    feature = "mpu-probe-fixture",
    feature = "uart-fixture",
    feature = "boundary-fault-fixture",
    feature = "aux-uart-fixture",
    feature = "rpc-identity-fixture",
));
