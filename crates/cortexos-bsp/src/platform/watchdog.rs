pub use crate::current::watchdog::{feed, start};

pub(crate) mod kernel {
    pub fn ready() -> bool {
        #[cfg(feature = "mpu")]
        {
            crate::current::watchdog::ready()
        }
        #[cfg(not(feature = "mpu"))]
        {
            false
        }
    }
}
