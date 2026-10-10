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
