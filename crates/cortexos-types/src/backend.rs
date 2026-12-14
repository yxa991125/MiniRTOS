//! Fixed privileged operations used by the service layer, not task entry points.

pub use crate::fault_text::Sink as FaultSink;
use crate::uart::{UartRole, UartStats};

/// Mirrors the protected platform UART interface, including bounded drains.
pub trait UartBackend {
    fn supported() -> bool;
    fn ready(role: UartRole) -> bool;
    fn stats(role: UartRole) -> UartStats;
    fn claim(role: UartRole);
    fn read(role: UartRole, out: &mut [u8]) -> Result<usize, ()>;
    fn write(role: UartRole, bytes: &[u8]) -> bool;
    fn drain(role: UartRole, budget: usize) -> usize;
}

pub trait ControlsBackend {
    fn led_available() -> bool;
    fn set_led(on: bool) -> bool;
    fn toggle_led() -> bool;
    fn pwm_available() -> bool;
    fn set_pwm_percent(percent: u8) -> bool;
}

pub trait WatchdogBackend {
    fn ready() -> bool;
    fn start(timeout_ms: u32) -> bool;
    fn feed() -> bool;
}

/// Privileged console operations. Fault output shares a bounded polling
/// budget across writes and must never acquire the normal logger lock.
pub trait ConsoleBackend {
    fn boot_write_bytes(bytes: &[u8]);
    fn log_bytes(bytes: &[u8]) -> usize;
    fn fault_write_bytes(bytes: &[u8], remaining: &mut u32) -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{fault::Record, fault_text};

    struct Unavailable;

    impl FaultSink for Unavailable {
        fn write_bytes(&mut self, bytes: &[u8]) -> bool {
            assert_eq!(bytes, b"MPU_FAULT pid=");
            false
        }
    }

    #[test]
    fn fault_encoder_accepts_backend_directly_and_stops_on_failure() {
        assert_eq!(size_of::<Unavailable>(), 0);
        let record = Record::new(Default::default(), 0, 0, None, None, None);
        assert!(!fault_text::write_with(&mut Unavailable, &record, None));
    }
}
