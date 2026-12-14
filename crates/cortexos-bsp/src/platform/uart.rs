#![forbid(unsafe_code)]

pub use crate::uart::{
    app_clear_rx_event, app_clear_tx_event, app_drain_tx, app_enqueue_tx_bytes, app_is_ready,
    app_read_byte, app_stats, app_wait_for_rx, app_wait_for_tx, boot_write_bytes, is_ready, stats,
};
pub use cortexos_types::uart::{UartRole, UartStats};

pub fn fault_write_bytes(bytes: &[u8], remaining: &mut u32) -> bool {
    #[cfg(feature = "mpu")]
    {
        use crate::current::{UART_BASE, UART_ENABLE};
        use crate::fault_uart::{Port, write_with};
        write_with(&mut Port::<UART_BASE, UART_ENABLE>, bytes, remaining)
    }
    #[cfg(not(feature = "mpu"))]
    {
        let _ = (bytes, remaining);
        false
    }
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
pub(crate) mod kernel {
    use super::{UartRole, UartStats};
    pub fn supported() -> bool {
        cfg!(feature = "mpu")
    }
    pub fn ready(role: UartRole) -> bool {
        super::is_ready(role)
    }
    pub fn stats(role: UartRole) -> UartStats {
        super::stats(role)
    }
    pub fn claim(role: UartRole) {
        #[cfg(feature = "mpu")]
        crate::uart::protected_claim(role);
        #[cfg(not(feature = "mpu"))]
        {
            let _ = role;
            unreachable!("unsupported protected UART");
        }
    }
    pub fn read(role: UartRole, out: &mut [u8]) -> Result<usize, ()> {
        #[cfg(feature = "mpu")]
        {
            return crate::uart::protected_read(role, out);
        }
        #[cfg(not(feature = "mpu"))]
        {
            let _ = (role, out);
            Ok(0)
        }
    }
    pub fn write(role: UartRole, bytes: &[u8]) -> bool {
        #[cfg(feature = "mpu")]
        {
            return crate::uart::protected_write(role, bytes);
        }
        #[cfg(not(feature = "mpu"))]
        {
            let _ = (role, bytes);
            false
        }
    }
    pub fn drain(role: UartRole, budget: usize) -> usize {
        #[cfg(feature = "mpu")]
        {
            return crate::uart::protected_drain(role, budget);
        }
        #[cfg(not(feature = "mpu"))]
        {
            let _ = (role, budget);
            0
        }
    }
}
