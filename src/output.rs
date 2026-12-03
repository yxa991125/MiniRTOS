#![forbid(unsafe_code)]
use core::fmt::{self, Write};

#[cfg(feature = "mpu")]
#[path = "output_services.rs"]
pub mod services;

pub const RECORD_BYTES: usize = 512;
pub const RELIABLE_BURST: u8 = 8;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordError {
    Format,
    InvalidText,
}

// Formatting lives on the task's stack/arena. A failed record cannot be
// submitted as an apparently successful prefix, even if write! was ignored.
pub struct Record<'a> {
    buffer: &'a mut [u8],
    len: usize,
    failed: bool,
}
impl<'a> Record<'a> {
    pub fn new(buffer: &'a mut [u8]) -> Self {
        Self {
            buffer,
            len: 0,
            failed: false,
        }
    }
    pub fn bytes(&self) -> Result<&[u8], RecordError> {
        if self.failed {
            Err(RecordError::Format)
        } else {
            Ok(&self.buffer[..self.len])
        }
    }
    pub fn clear(&mut self) {
        self.len = 0;
        self.failed = false;
    }
}
impl Write for Record<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        if self.failed
            || text.len() > self.buffer.len() - self.len
            || self.len + text.len() > RECORD_BYTES
        {
            self.failed = true;
            return Err(fmt::Error);
        }
        self.buffer[self.len..self.len + text.len()].copy_from_slice(text.as_bytes());
        self.len += text.len();
        Ok(())
    }
    fn write_fmt(&mut self, args: fmt::Arguments<'_>) -> fmt::Result {
        let result = fmt::write(self, args);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
}
pub fn line<'a>(buffer: &'a mut [u8], args: fmt::Arguments<'_>) -> Result<&'a [u8], RecordError> {
    let mut record = Record::new(buffer);
    record.write_fmt(args).map_err(|_| RecordError::Format)?;
    record.write_str("\r\n").map_err(|_| RecordError::Format)?;
    let len = record.bytes()?.len();
    Ok(&record.buffer[..len])
}
pub fn bridge_line<'a>(
    buffer: &'a mut [u8],
    sequence: u32,
    line: &[u8],
) -> Result<&'a [u8], RecordError> {
    let text = core::str::from_utf8(line).map_err(|_| RecordError::InvalidText)?;
    if text.contains(['\r', '\n']) {
        return Err(RecordError::InvalidText);
    }
    let mut record = Record::new(buffer);
    writeln!(record, "CNCOUT LINE {} {}", sequence, text).map_err(|_| RecordError::Format)?;
    let len = record.bytes()?.len();
    Ok(&record.buffer[..len])
}
pub fn bridge_realtime(buffer: &mut [u8], sequence: u32, byte: u8) -> Result<&[u8], RecordError> {
    let mut record = Record::new(buffer);
    writeln!(record, "CNCOUT RT {} {:02X}", sequence, byte).map_err(|_| RecordError::Format)?;
    let len = record.bytes()?.len();
    Ok(&record.buffer[..len])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    Reliable,
    Diagnostic,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortError {
    WouldBlock,
    Unavailable,
    Protocol,
}
pub trait TxTransport {
    fn receive(&mut self, stream: Stream, out: &mut [u8; RECORD_BYTES])
    -> Result<usize, PortError>;
    fn submit(&mut self, bytes: &[u8]) -> Result<(), PortError>;
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Idle,
    Pending,
    Committed(Stream),
}
pub struct TxState {
    active: bool,
    diagnostic: bool,
    len: u16,
    reliable_run: u8,
}
impl TxState {
    pub const fn new() -> Self {
        Self {
            active: false,
            diagnostic: false,
            len: 0,
            reliable_run: 0,
        }
    }
    pub fn pending(&self) -> bool {
        self.active
    }
    pub fn pending_len(&self) -> Option<usize> {
        self.active.then_some(self.len as usize)
    }
    pub fn preferred_stream(&self) -> Stream {
        if self.reliable_run >= RELIABLE_BURST {
            Stream::Diagnostic
        } else {
            Stream::Reliable
        }
    }
    // A bounded idle receive may have already copied one whole record.
    pub fn stage(&mut self, stream: Stream, len: usize) -> Result<(), PortError> {
        if self.active || len > RECORD_BYTES {
            return Err(PortError::Protocol);
        }
        self.active = true;
        self.diagnostic = stream == Stream::Diagnostic;
        self.len = len as u16;
        Ok(())
    }
    pub fn step(
        &mut self,
        record: &mut [u8; RECORD_BYTES],
        io: &mut impl TxTransport,
    ) -> Result<Progress, PortError> {
        if !self.active {
            let preferred = self.preferred_stream();
            let other = if preferred == Stream::Reliable {
                Stream::Diagnostic
            } else {
                Stream::Reliable
            };
            let mut found = false;
            for stream in [preferred, other] {
                match io.receive(stream, record) {
                    Ok(len) if len <= RECORD_BYTES => {
                        self.stage(stream, len)?;
                        found = true;
                        break;
                    }
                    Ok(_) => return Err(PortError::Protocol),
                    Err(PortError::WouldBlock) => {}
                    Err(error) => return Err(error),
                }
            }
            if !found {
                return Ok(Progress::Idle);
            }
        }
        match io.submit(&record[..self.len as usize]) {
            Ok(()) => {
                let stream = if self.diagnostic {
                    Stream::Diagnostic
                } else {
                    Stream::Reliable
                };
                self.active = false;
                self.len = 0;
                self.reliable_run = if self.diagnostic {
                    0
                } else {
                    self.reliable_run.saturating_add(1).min(RELIABLE_BURST)
                };
                Ok(Progress::Committed(stream))
            }
            Err(PortError::WouldBlock) => Ok(Progress::Pending),
            Err(error) => Err(error),
        }
    }
}
