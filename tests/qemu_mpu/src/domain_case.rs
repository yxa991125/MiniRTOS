#![forbid(unsafe_code)]

pub const COUNT: u8 = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Case {
    pub index: u8,
    pub source: usize,
    pub target: usize,
    pub write: bool,
}

impl Case {
    pub fn from_index(index: u8) -> Option<Self> {
        if index >= COUNT {
            return None;
        }
        let source = usize::from(index / 8);
        let rank = usize::from(index % 8 / 2);
        let target = rank + usize::from(rank >= source);
        Some(Self {
            index,
            source,
            target,
            write: index & 1 != 0,
        })
    }

    pub fn parse(command: &[u8]) -> Option<Self> {
        let digits = command.strip_prefix(b"domain-matrix ")?;
        if digits.is_empty()
            || digits.len() > 2
            || !digits.iter().all(u8::is_ascii_digit)
            || (digits.len() > 1 && digits[0] == b'0')
        {
            return None;
        }
        Self::from_index(core::str::from_utf8(digits).ok()?.parse().ok()?)
    }
}
