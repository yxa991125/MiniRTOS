#![no_std]

#[cfg(all(target_arch = "arm", feature = "mpu"))]
pub use cortexos_arch_cm::mpu;
#[cfg(feature = "mpu")]
pub use cortexos_core::task::image;
pub use cortexos_types::firmware_identity;
pub mod fault;
#[cfg(all(target_arch = "arm", feature = "mpu"))]
pub mod gate;

/// Checked after Cargo feature unification by product firmware.
pub const FIXTURES_ENABLED: bool =
    cfg!(any(feature = "mpu-probe-fixture", feature = "uart-fixture",));
