use core::fmt::Write;

use crate::sync::mutex::IrqMutex;

const LOGGER_BUF_SIZE: usize = 256;
static LOG_LOCK: IrqMutex<()> = IrqMutex::new(());

pub(crate) struct Logger {
    len: usize,
    buf: [u8; LOGGER_BUF_SIZE],
}

impl Logger {
    fn new() -> Self {
        Self {
            len: 0,
            buf: [0; LOGGER_BUF_SIZE],
        }
    }

    fn flush(&mut self) -> core::fmt::Result {
        if self.len == 0 {
            return Ok(());
        }

        if crate::device::uart::log_bytes(&self.buf[..self.len]) == self.len {
            self.len = 0;
            Ok(())
        } else {
            Err(core::fmt::Error)
        }
    }
}

impl Write for Logger {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for &byte in s.as_bytes() {
            if self.len == self.buf.len() {
                self.flush()?;
            }

            self.buf[self.len] = byte;
            self.len += 1;

            if byte == b'\n' {
                self.flush()?;
            }
        }

        Ok(())
    }
}

impl Drop for Logger {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}

pub fn init() {}

pub fn with_logger<R>(f: impl FnOnce(&mut Logger) -> R) -> Option<R> {
    LOG_LOCK.lock(|_| {
        let mut logger = Logger::new();
        let result = f(&mut logger);
        let _ = logger.flush();
        Some(result)
    })
}

pub fn log_line(s: &str) {
    with_logger(|tx| {
        let _ = writeln!(tx, "{s}");
    });
}

pub fn emergency_write_str(s: &str) {
    LOG_LOCK.lock(|_| {
        crate::platform::uart::boot_write_bytes(s.as_bytes());
    });
}

struct EmergencyWriter;
#[cfg(feature = "mpu")]
pub(crate) const FAULT_POLL_BUDGET: u32 = 4_194_304;

/// Fault-only sink: never acquire task-owned locks or call user formatting code.
pub(crate) fn fault_write_fmt(args: core::fmt::Arguments<'_>) {
    #[cfg(feature = "mpu")]
    {
        let mut writer = FaultWriter { remaining: FAULT_POLL_BUDGET };
        let _ = writer.write_fmt(args);
    }
    #[cfg(not(feature = "mpu"))]
    let _ = EmergencyWriter.write_fmt(args);
}

#[cfg(feature = "mpu")]
struct FaultWriter { remaining: u32 }
#[cfg(feature = "mpu")]
impl crate::task::fault_text::Sink for FaultWriter {
    fn write_bytes(&mut self, bytes: &[u8]) -> bool {
        if crate::platform::uart::fault_write_bytes(bytes, &mut self.remaining) {
            true
        } else {
            self.remaining = 0;
            false
        }
    }
}

#[cfg(feature = "mpu")]
impl Write for FaultWriter {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        if crate::task::fault_text::Sink::write_bytes(self, text.as_bytes()) {
            Ok(())
        } else {
            Err(core::fmt::Error)
        }
    }
}

#[cfg(feature = "mpu")]
pub(crate) fn fault_write_record(record: &crate::task::fault::Record,
    privilege: Option<crate::task::domain::TaskPrivilege>) {
    let mut writer = FaultWriter { remaining: FAULT_POLL_BUDGET };
    let _ = crate::task::fault_text::write_with(&mut writer, record, privilege);
}

#[cfg(feature = "mpu-probe")]
pub(crate) fn probe_result(result: u32) -> ! {
    cortex_m::interrupt::disable();
    fault_write_fmt(format_args!("MPU_PROBE_RESULT {}\r\n", result));
    loop {
        cortex_m::asm::nop();
    }
}

impl Write for EmergencyWriter {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        crate::platform::uart::boot_write_bytes(s.as_bytes());
        Ok(())
    }
}

pub fn emergency_write_fmt(args: core::fmt::Arguments<'_>) {
    LOG_LOCK.lock(|_| {
        let mut writer = EmergencyWriter;
        let _ = writer.write_fmt(args);
    });
}

pub fn emergency_log_line(s: &str) {
    LOG_LOCK.lock(|_| {
        crate::platform::uart::boot_write_bytes(s.as_bytes());
        crate::platform::uart::boot_write_bytes(b"\r\n");
    });
}
