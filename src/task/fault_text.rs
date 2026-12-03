//! Fixed trusted MPU fault text, with static dispatch and no formatter callbacks.
#![forbid(unsafe_code)]

use super::{domain::{Region, TaskPrivilege}, fault::{self, Record}};

pub(crate) trait Sink {
    fn write_bytes(&mut self, bytes: &[u8]) -> bool;
}

struct Encoder<'a, S> { sink: &'a mut S }

impl<S: Sink> Encoder<'_, S> {
    fn text(&mut self, bytes: &[u8]) -> Option<()> {
        if self.sink.write_bytes(bytes) { Some(()) } else { None }
    }

    fn decimal(&mut self, mut value: usize) -> Option<()> {
        let mut digits = [0; 20];
        let mut start = digits.len();
        loop {
            start -= 1;
            digits[start] = b'0' + (value % 10) as u8;
            value /= 10;
            if value == 0 { break; }
        }
        self.text(&digits[start..])
    }

    fn hex(&mut self, mut value: u32) -> Option<()> {
        let mut digits = [0; 8];
        let mut start = digits.len();
        loop {
            start -= 1;
            let digit = (value & 15) as u8;
            digits[start] = if digit < 10 { b'0' + digit } else { b'a' + digit - 10 };
            value >>= 4;
            if value == 0 { break; }
        }
        self.text(b"0x")?;
        self.text(&digits[start..])
    }

    fn optional(&mut self, valid: bool, value: u32) -> Option<()> {
        if !valid { return self.text(b"None"); }
        self.text(b"Some(")?;
        self.decimal(value as usize)?;
        self.text(b")")
    }

    fn region(&mut self, region: Region) -> Option<()> {
        self.text(b"Region { start: ")?;
        self.decimal(region.start)?;
        self.text(b", size: ")?;
        self.decimal(region.size)?;
        self.text(b" }")
    }

    fn privilege(&mut self, privilege: Option<TaskPrivilege>) -> Option<()> {
        match privilege {
            None => self.text(b"None"),
            Some(TaskPrivilege::Trusted) => self.text(b"Some(Trusted)"),
            Some(TaskPrivilege::Protected(domain)) => {
                self.text(b"Some(Protected(Domain { arena: ")?;
                self.region(domain.arena)?;
                self.text(b", stack: ")?;
                self.region(domain.stack)?;
                self.text(b", permissions: ")?;
                self.decimal(domain.permissions as usize)?;
                self.text(b" }))")
            }
        }
    }

    fn record(&mut self, record: &Record, privilege: Option<TaskPrivilege>) -> Option<()> {
        let r = &record.registers;
        self.text(b"MPU_FAULT pid=")?;
        self.optional(record.valid & fault::PID != 0, record.pid)?;
        self.text(b" domain=")?;
        self.privilege(privilege)?;
        self.text(b" exception=")?;
        self.decimal(r.exception as usize)?;
        self.text(b" cfsr=")?;
        self.hex(r.cfsr)?;
        self.text(b" hfsr=")?;
        self.hex(r.hfsr)?;
        self.text(b" exc_return=")?;
        self.hex(record.exc_return)?;
        self.text(b" address=")?;
        self.optional(record.valid & fault::ADDRESS != 0, r.mmfar)?;
        self.text(b" bus_address=")?;
        self.optional(record.valid & fault::BUS_ADDRESS != 0, r.bfar)?;
        self.text(b" pc=")?;
        self.optional(record.valid & fault::PC != 0, record.pc)?;
        self.text(b"\r\n")
    }
}

pub(crate) fn write_with(sink: &mut impl Sink, record: &Record, privilege: Option<TaskPrivilege>) -> bool {
    Encoder { sink }.record(record, privilege).is_some()
}
