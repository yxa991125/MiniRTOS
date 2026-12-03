#![forbid(unsafe_code)]

use crate::bsp::current;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UartRole {
    BootConsole,
    AppUart,
    CncUart,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UartStats {
    pub rx_bytes: u32,
    pub tx_bytes: u32,
    pub rx_overflows: u32,
    pub tx_overflows: u32,
    pub rx_errors: u32,
    pub tx_errors: u32,
    pub tx_recovers: u32,
    pub rx_pending: usize,
    pub tx_pending: usize,
}

pub fn boot_write_bytes(bytes: &[u8]) {
    current::uart::boot_write_bytes(bytes);
}

#[cfg(feature = "mpu")]
pub(crate) fn fault_write_bytes(bytes: &[u8], remaining: &mut u32) -> bool {
    #[cfg(feature = "board-f411-nucleo")]
    { current::uart::fault_write_bytes(bytes, remaining) }
    #[cfg(not(feature = "board-f411-nucleo"))]
    { let _ = (bytes, remaining); false }
}

pub fn is_ready(role: UartRole) -> bool {
    current::uart::is_ready(role)
}

pub fn app_is_ready() -> bool {
    is_ready(UartRole::AppUart)
}

pub fn wait_for_rx(
    role: UartRole,
    timeout_ms: Option<u32>,
) -> Result<(), crate::sync::event::EventError> {
    current::uart::wait_for_rx(role, timeout_ms)
}

pub fn app_wait_for_rx(timeout_ms: Option<u32>) -> Result<(), crate::sync::event::EventError> {
    wait_for_rx(UartRole::AppUart, timeout_ms)
}

pub fn clear_rx_event(role: UartRole) {
    current::uart::clear_rx_event(role);
}

pub fn app_clear_rx_event() {
    clear_rx_event(UartRole::AppUart);
}

pub fn read_byte(role: UartRole) -> Option<u8> {
    current::uart::read_byte(role)
}

pub fn app_read_byte() -> Option<u8> {
    read_byte(UartRole::AppUart)
}

pub fn wait_for_tx(
    role: UartRole,
    timeout_ms: Option<u32>,
) -> Result<(), crate::sync::event::EventError> {
    current::uart::wait_for_tx(role, timeout_ms)
}

pub fn app_wait_for_tx(timeout_ms: Option<u32>) -> Result<(), crate::sync::event::EventError> {
    wait_for_tx(UartRole::AppUart, timeout_ms)
}

pub fn clear_tx_event(role: UartRole) {
    current::uart::clear_tx_event(role);
}

pub fn app_clear_tx_event() {
    clear_tx_event(UartRole::AppUart);
}

pub fn enqueue_tx_bytes(role: UartRole, bytes: &[u8]) -> usize {
    current::uart::enqueue_tx_bytes(role, bytes)
}

pub fn app_enqueue_tx_bytes(bytes: &[u8]) -> usize {
    enqueue_tx_bytes(UartRole::AppUart, bytes)
}

pub fn drain_tx(role: UartRole) -> usize {
    current::uart::drain_tx(role)
}

pub fn app_drain_tx() -> usize {
    drain_tx(UartRole::AppUart)
}

pub fn stats(role: UartRole) -> UartStats {
    current::uart::stats(role)
}

pub fn app_stats() -> UartStats {
    stats(UartRole::AppUart)
}

pub fn log_bytes(bytes: &[u8]) -> usize {
    if app_is_ready() {
        app_enqueue_tx_bytes(bytes)
    } else {
        boot_write_bytes(bytes);
        bytes.len()
    }
}

// Privileged fixed operations, not task entry points or caller callbacks.
#[cfg(feature = "mpu")]
pub(crate) mod kernel {
    use super::{UartRole, UartStats};
    pub fn supported() -> bool {
        cfg!(feature = "board-f411-nucleo")
    }
    pub fn ready(role: UartRole) -> bool {
        super::is_ready(role)
    }
    pub fn stats(role: UartRole) -> UartStats {
        super::stats(role)
    }
    pub fn claim(role: UartRole) {
        #[cfg(feature = "board-f411-nucleo")]
        super::current::uart::protected_claim(role);
        #[cfg(not(feature = "board-f411-nucleo"))]
        {
            let _ = role;
            unreachable!("unsupported protected UART");
        }
    }
    pub fn read(role: UartRole, out: &mut [u8]) -> Result<usize, ()> {
        #[cfg(feature = "board-f411-nucleo")]
        {
            return super::current::uart::protected_read(role, out);
        }
        #[cfg(not(feature = "board-f411-nucleo"))]
        {
            let _ = (role, out);
            Ok(0)
        }
    }
    pub fn write(role: UartRole, bytes: &[u8]) -> bool {
        #[cfg(feature = "board-f411-nucleo")]
        {
            return super::current::uart::protected_write(role, bytes);
        }
        #[cfg(not(feature = "board-f411-nucleo"))]
        {
            let _ = (role, bytes);
            false
        }
    }
    pub fn drain(role: UartRole, budget: usize) -> usize {
        #[cfg(feature = "board-f411-nucleo")]
        {
            return super::current::uart::protected_drain(role, budget);
        }
        #[cfg(not(feature = "board-f411-nucleo"))]
        {
            let _ = (role, budget);
            0
        }
    }
}

#[cfg(feature = "mpu")]
pub mod services {
    pub use crate::kernel::{
        uart_drain, uart_read, uart_stats, uart_wait_rx, uart_wait_tx, uart_write,
    };
}
