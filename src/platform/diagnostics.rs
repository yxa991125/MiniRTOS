#![forbid(unsafe_code)]

use crate::platform::uart;

#[cfg(feature = "mpu")]
#[allow(unused_imports)]
pub mod services {
    pub use crate::kernel::{
        health_list_tasks, health_sample_stack, health_snapshot, health_task_info, health_trace,
        heartbeat_own,
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct IoHealthSnapshot {
    pub uart_rx_bytes: u32,
    pub uart_tx_bytes: u32,
    pub uart_rx_overflows: u32,
    pub uart_tx_overflows: u32,
    pub uart_rx_errors: u32,
}

pub fn io_health() -> IoHealthSnapshot {
    let stats = uart::app_stats();
    IoHealthSnapshot {
        uart_rx_bytes: stats.rx_bytes,
        uart_tx_bytes: stats.tx_bytes,
        uart_rx_overflows: stats.rx_overflows,
        uart_tx_overflows: stats.tx_overflows,
        uart_rx_errors: stats.rx_errors,
    }
}
#[cfg(feature = "mpu-timing")]
pub(crate) fn timing_checkpoint() { crate::bsp::current::timing_checkpoint(); }
#[cfg(feature = "mpu-lse-prepared")]
pub(crate) fn timing_capture_start() { crate::bsp::current::timing_capture_start(); }
#[cfg(feature = "mpu-lse-prepared")]
pub(crate) fn timing_witness_clock_valid() -> bool {
    crate::bsp::current::timing_witness_clock_valid()
}

