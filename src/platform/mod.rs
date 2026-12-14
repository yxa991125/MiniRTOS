#![forbid(unsafe_code)]

pub mod controls;
pub mod diagnostics;
pub mod uart;
pub mod watchdog;

mod backend;
pub(crate) use backend::Platform;

impl cortexos_types::backend::ConsoleBackend for Platform {
    fn boot_write_bytes(bytes: &[u8]) { uart::boot_write_bytes(bytes) }
    fn log_bytes(bytes: &[u8]) -> usize { uart::log_bytes(bytes) }
    fn fault_write_bytes(bytes: &[u8], remaining: &mut u32) -> bool {
        uart::fault_write_bytes(bytes, remaining)
    }
}

#[cfg(feature = "mpu")]
impl cortexos_services::protection::PlatformBackend for Platform {
    #[cfg(all(cortexos_uart_fixture, feature = "mpu-reference"))]
    fn probe_fast_irq_in_svc() { crate::reference_fixture::probe_fast_irq_in_svc() }
}
