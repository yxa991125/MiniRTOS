//! Pure geometry for the fixed protected-runtime exception stack.
#![forbid(unsafe_code)]

pub const STACK_BYTES: usize = 8 * 1024;
pub const SENTINEL: u32 = 0xA55A_B007;
pub const COOKIE: u32 = 0x4D53_5031;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    WrongContext,
    NotPainted,
    InvalidLayout,
    InvalidStack,
    Busy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub start: usize,
    pub end: usize,
}
impl Layout {
    pub fn new(start: usize, end: usize) -> Result<Self, Error> {
        if start & 7 != 0 || end & 7 != 0 || end.checked_sub(start) != Some(STACK_BYTES) {
            return Err(Error::InvalidLayout);
        }
        Ok(Self { start, end })
    }
    pub fn contains_sp(self, sp: usize) -> bool {
        sp & 3 == 0 && self.start <= sp && sp <= self.end
    }
    pub fn word_address(self, index: usize) -> Option<usize> {
        if index >= STACK_BYTES / 4 {
            return None;
        }
        self.start.checked_add(index.checked_mul(4)?)
    }
}
