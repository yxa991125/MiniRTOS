#![forbid(unsafe_code)]

pub const ROLES: usize = 4;
pub const CASES: usize = 2 * ROLES * (ROLES - 1);
pub const DEADLINE: u32 = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Case {
    pub index: usize,
    pub source: usize,
    pub target: usize,
    pub write: bool,
}

impl Case {
    pub fn from_index(index: usize) -> Option<Self> {
        if index >= CASES { return None; }
        let source = index / (2 * (ROLES - 1));
        let other = index / 2 % (ROLES - 1);
        let target = other + usize::from(other >= source);
        Some(Self { index, source, target, write: index % 2 != 0 })
    }

    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let digits = bytes.strip_prefix(b"reference-isolation ")?;
        if digits.is_empty() || digits.len() > 2 || digits.len() > 1 && digits[0] == b'0' {
            return None;
        }
        let mut index = 0;
        for &digit in digits {
            if !digit.is_ascii_digit() { return None; }
            index = index * 10 + usize::from(digit - b'0');
        }
        Self::from_index(index)
    }
}
