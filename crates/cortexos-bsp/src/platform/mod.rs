#![forbid(unsafe_code)]

pub use crate::current::controls;
mod backend;
pub mod uart;
pub mod watchdog;
pub use BoardPlatform as Platform;
pub use backend::BoardPlatform;

impl cortexos_types::backend::ConsoleBackend for BoardPlatform {
    fn boot_write_bytes(bytes: &[u8]) {
        uart::boot_write_bytes(bytes)
    }
    fn log_bytes(bytes: &[u8]) -> usize {
        uart::log_bytes(bytes)
    }
    fn fault_write_bytes(bytes: &[u8], remaining: &mut u32) -> bool {
        uart::fault_write_bytes(bytes, remaining)
    }
}

#[cfg(feature = "mpu")]
impl cortexos_services::protection::PlatformBackend for BoardPlatform {
    // The native deadline fixture uses real RX interrupts, not QEMU's SVC injection.
    #[cfg(feature = "uart-fixture")]
    fn probe_fast_irq_in_svc() {}
}
