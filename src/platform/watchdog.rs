#![forbid(unsafe_code)]

use crate::bsp::current;

#[cfg(feature = "mpu")]
#[allow(unused_imports)]
pub mod services {
    pub use crate::kernel::watchdog_feed as feed_if_healthy;
}

pub fn start(timeout_ms: u32) -> bool {
    current::watchdog::start(timeout_ms)
}

pub fn feed() -> bool {
    current::watchdog::feed()
}

#[cfg(feature = "mpu")]
pub(crate) mod kernel {
    pub fn ready() -> bool {
        #[cfg(feature = "board-f411-nucleo")]
        {
            super::current::watchdog::ready()
        }
        #[cfg(not(feature = "board-f411-nucleo"))]
        {
            false
        }
    }
}
