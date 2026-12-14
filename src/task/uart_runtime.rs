use crate::platform::Platform;
use cortexos_services::protection;
pub use protection::{
    UartPort, UartSnapshot, UartSpec, uart_drain, uart_read, uart_stats, uart_wait_rx,
    uart_wait_tx, uart_write,
};

pub(crate) fn uart_irq(role: cortexos_types::uart::UartRole) {
    protection::uart_irq::<Platform>(role)
}
#[cfg(cortexos_uart_fixture)]
pub(crate) fn uart_probe_idle_irq_preserves() -> bool {
    protection::uart_probe_idle_irq_preserves::<Platform>()
}
#[cfg(cortexos_uart_fixture)]
pub use protection::{uart_probe_irq_work, uart_probe_pending, uart_probe_tx_ready_waiting};
