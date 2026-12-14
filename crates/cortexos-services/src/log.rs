use core::fmt::Write;

use core::marker::PhantomData;
use cortexos_core::sync::mutex::IrqMutex;
use cortexos_types::backend::ConsoleBackend;
#[cfg(feature = "mpu")]
use cortexos_types::backend::FaultSink;

const LOGGER_BUF_SIZE: usize = 256;
static LOG_LOCK: IrqMutex<()> = IrqMutex::new(());

pub struct Logger<C: ConsoleBackend> {
    backend: PhantomData<C>,
    len: usize,
    buf: [u8; LOGGER_BUF_SIZE],
}

impl<C: ConsoleBackend> Logger<C> {
    fn new() -> Self {
        Self {
            backend: PhantomData,
            len: 0,
            buf: [0; LOGGER_BUF_SIZE],
        }
    }

    fn flush(&mut self) -> core::fmt::Result {
        if self.len == 0 {
            return Ok(());
        }

        if C::log_bytes(&self.buf[..self.len]) == self.len {
            self.len = 0;
            Ok(())
        } else {
            Err(core::fmt::Error)
        }
    }
}

impl<C: ConsoleBackend> Write for Logger<C> {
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

impl<C: ConsoleBackend> Drop for Logger<C> {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}

pub fn init() {}

pub fn with_logger<C: ConsoleBackend, R>(f: impl FnOnce(&mut Logger<C>) -> R) -> Option<R> {
    LOG_LOCK.lock(|_| {
        let mut logger = Logger::new();
        let result = f(&mut logger);
        let _ = logger.flush();
        Some(result)
    })
}

pub fn log_line<C: ConsoleBackend>(s: &str) {
    with_logger::<C, _>(|tx| {
        let _ = writeln!(tx, "{s}");
    });
}

pub fn emergency_write_str<C: ConsoleBackend>(s: &str) {
    LOG_LOCK.lock(|_| {
        C::boot_write_bytes(s.as_bytes());
    });
}

struct EmergencyWriter<C>(PhantomData<C>);
#[cfg(feature = "mpu")]
pub const FAULT_POLL_BUDGET: u32 = 4_194_304;

/// Fault-only sink: never acquire task-owned locks or call user formatting code.
pub fn fault_write_fmt<C: ConsoleBackend>(args: core::fmt::Arguments<'_>) {
    #[cfg(feature = "mpu")]
    {
        let mut writer = FaultWriter::<C> {
            backend: PhantomData,
            remaining: FAULT_POLL_BUDGET,
        };
        let _ = writer.write_fmt(args);
    }
    #[cfg(not(feature = "mpu"))]
    let _ = EmergencyWriter::<C>(PhantomData).write_fmt(args);
}

#[cfg(feature = "mpu")]
struct FaultWriter<C> {
    remaining: u32,
    backend: PhantomData<C>,
}
#[cfg(feature = "mpu")]
impl<C: ConsoleBackend> FaultSink for FaultWriter<C> {
    fn write_bytes(&mut self, bytes: &[u8]) -> bool {
        if C::fault_write_bytes(bytes, &mut self.remaining) {
            true
        } else {
            self.remaining = 0;
            false
        }
    }
}

#[cfg(feature = "mpu")]
impl<C: ConsoleBackend> Write for FaultWriter<C> {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        if FaultSink::write_bytes(self, text.as_bytes()) {
            Ok(())
        } else {
            Err(core::fmt::Error)
        }
    }
}

#[cfg(feature = "mpu")]
pub fn fault_write_record<C: ConsoleBackend>(
    record: &cortexos_types::fault::Record,
    privilege: Option<cortexos_types::domain::TaskPrivilege>,
) {
    let mut writer = FaultWriter::<C> {
        backend: PhantomData,
        remaining: FAULT_POLL_BUDGET,
    };
    let _ = cortexos_types::fault_text::write_with(&mut writer, record, privilege);
}

impl<C: ConsoleBackend> Write for EmergencyWriter<C> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        C::boot_write_bytes(s.as_bytes());
        Ok(())
    }
}

pub fn emergency_write_fmt<C: ConsoleBackend>(args: core::fmt::Arguments<'_>) {
    LOG_LOCK.lock(|_| {
        let mut writer = EmergencyWriter::<C>(PhantomData);
        let _ = writer.write_fmt(args);
    });
}

pub fn emergency_log_line<C: ConsoleBackend>(s: &str) {
    LOG_LOCK.lock(|_| {
        C::boot_write_bytes(s.as_bytes());
        C::boot_write_bytes(b"\r\n");
    });
}

#[cfg(feature = "boundary-fault-fixture")]
pub fn boundary_logger_held() -> bool {
    cortexos_core::sync::mutex::boundary_held(&LOG_LOCK)
}
