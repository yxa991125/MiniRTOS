#![forbid(unsafe_code)]

use crate::platform::uart::{self, UartRole, UartStats};
use crate::sync::event::EventError;

pub fn is_ready() -> bool {
    uart::is_ready(UartRole::CncUart)
}

pub fn wait_for_rx(timeout_ms: Option<u32>) -> Result<(), EventError> {
    uart::wait_for_rx(UartRole::CncUart, timeout_ms)
}

pub fn clear_rx_event() {
    uart::clear_rx_event(UartRole::CncUart);
}

pub fn read_byte() -> Option<u8> {
    uart::read_byte(UartRole::CncUart)
}

pub fn wait_for_tx(timeout_ms: Option<u32>) -> Result<(), EventError> {
    uart::wait_for_tx(UartRole::CncUart, timeout_ms)
}

pub fn clear_tx_event() {
    uart::clear_tx_event(UartRole::CncUart);
}

pub fn enqueue_tx_bytes(bytes: &[u8]) -> usize {
    uart::enqueue_tx_bytes(UartRole::CncUart, bytes)
}

pub fn drain_tx() -> usize {
    uart::drain_tx(UartRole::CncUart)
}

pub fn stats() -> UartStats {
    uart::stats(UartRole::CncUart)
}
