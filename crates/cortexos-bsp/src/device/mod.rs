#![forbid(unsafe_code)]

pub mod gpio;
pub mod pwm;
#[cfg(not(feature = "f303"))]
pub mod timer;
pub mod uart;
