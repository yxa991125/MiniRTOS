//! Stateless binding shared by the board and test-device platforms.
#![forbid(unsafe_code)]
use crate::platform::{controls, uart, watchdog};
use cortexos_types::{
    backend::{ControlsBackend, UartBackend, WatchdogBackend},
    uart::{UartRole, UartStats},
};

pub struct BoardPlatform;

impl UartBackend for BoardPlatform {
    fn supported() -> bool {
        uart::kernel::supported()
    }
    fn ready(role: UartRole) -> bool {
        uart::kernel::ready(role)
    }
    fn stats(role: UartRole) -> UartStats {
        uart::kernel::stats(role)
    }
    fn claim(role: UartRole) {
        uart::kernel::claim(role)
    }
    fn read(role: UartRole, out: &mut [u8]) -> Result<usize, ()> {
        uart::kernel::read(role, out)
    }
    fn write(role: UartRole, bytes: &[u8]) -> bool {
        uart::kernel::write(role, bytes)
    }
    fn drain(role: UartRole, budget: usize) -> usize {
        uart::kernel::drain(role, budget)
    }
}

impl ControlsBackend for BoardPlatform {
    fn led_available() -> bool {
        controls::led_available()
    }
    fn set_led(on: bool) -> bool {
        controls::set_led(on)
    }
    fn toggle_led() -> bool {
        controls::toggle_led()
    }
    fn pwm_available() -> bool {
        controls::pwm_available()
    }
    fn set_pwm_percent(percent: u8) -> bool {
        controls::set_pwm_percent(percent)
    }
}

impl WatchdogBackend for BoardPlatform {
    fn ready() -> bool {
        watchdog::kernel::ready()
    }
    fn start(timeout_ms: u32) -> bool {
        watchdog::start(timeout_ms)
    }
    fn feed() -> bool {
        watchdog::feed()
    }
}
