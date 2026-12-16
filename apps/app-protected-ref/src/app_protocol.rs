#![forbid(unsafe_code)]

pub use cortexos_command_parser::{
    LedCommand, MAX_LINE_LEN, ParseError, ParsedCommand, parse_command,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompleteLine<const N: usize> {
    len: usize,
    bytes: [u8; N],
}

impl<const N: usize> CompleteLine<N> {
    pub const fn new(bytes: [u8; N], len: usize) -> Self {
        Self { len, bytes }
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineAssemblerEvent<const N: usize> {
    None,
    Line(CompleteLine<N>),
    Dropped,
}

#[derive(Debug, PartialEq, Eq)]
pub enum BorrowedLineEvent<'a> {
    None,
    Line(&'a [u8]),
    Dropped,
}

pub struct LineAssembler<const N: usize> {
    bytes: [u8; N],
    len: usize,
    dropping: bool,
}

impl<const N: usize> LineAssembler<N> {
    pub const fn new() -> Self {
        Self {
            bytes: [0; N],
            len: 0,
            dropping: false,
        }
    }

    pub fn drop_current_line(&mut self) {
        self.len = 0;
        self.dropping = true;
    }

    pub fn has_partial_line(&self) -> bool {
        self.len != 0 || self.dropping
    }

    pub fn is_dropping(&self) -> bool {
        self.dropping
    }

    pub fn push_byte(&mut self, byte: u8) -> LineAssemblerEvent<N> {
        let len = match self.push_byte_borrowed(byte) {
            BorrowedLineEvent::None => return LineAssemblerEvent::None,
            BorrowedLineEvent::Dropped => return LineAssemblerEvent::Dropped,
            BorrowedLineEvent::Line(bytes) => bytes.len(),
        };
        LineAssemblerEvent::Line(CompleteLine::new(self.bytes, len))
    }

    // The caller must finish copying a completed line before advancing again.
    pub fn push_byte_borrowed(&mut self, byte: u8) -> BorrowedLineEvent<'_> {
        match byte {
            b'\r' => BorrowedLineEvent::None,
            b'\n' => {
                if self.dropping {
                    self.dropping = false;
                    self.len = 0;
                    return BorrowedLineEvent::None;
                }

                if self.len == 0 {
                    return BorrowedLineEvent::None;
                }

                let len = self.len;
                self.len = 0;
                BorrowedLineEvent::Line(&self.bytes[..len])
            }
            _ => {
                // Ignore non-printable bytes to make the line parser resilient
                // to occasional UART noise on low-cost USB-UART links.
                if !(byte.is_ascii_graphic() || byte == b' ') {
                    return BorrowedLineEvent::None;
                }

                if self.dropping {
                    return BorrowedLineEvent::None;
                }

                if self.len < N {
                    self.bytes[self.len] = byte;
                    self.len += 1;
                    BorrowedLineEvent::None
                } else {
                    self.len = 0;
                    self.dropping = true;
                    BorrowedLineEvent::Dropped
                }
            }
        }
    }
}
