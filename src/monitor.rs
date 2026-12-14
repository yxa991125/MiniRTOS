use crate::platform::Platform;
use cortexos_services::monitor;
pub use monitor::{reset, reset_reason, set_reset_reason, watchdog_enabled};

pub fn enable_watchdog(timeout_ms: u32) -> bool {
    monitor::enable_watchdog::<Platform>(timeout_ms)
}
pub fn system_health() -> cortexos_types::diagnostics::SystemHealth {
    monitor::system_health::<Platform>()
}
pub fn feed_watchdog_if_healthy() -> bool {
    monitor::feed_watchdog_if_healthy::<Platform, Platform>()
}
