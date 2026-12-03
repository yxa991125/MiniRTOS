//! Independent serial stimuli for the two frozen Sender capacity limits.
#![forbid(unsafe_code)]

pub const OVERFLOW_COMMAND: &[u8] = b"CNC LOAD LINE X\n";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AckEffect { Applied, NotApplied }

// Only valid after a later same-client snapshot crossed the same FIFO server.
pub fn resolve_ack(previous: usize, issued: usize, observed: usize) -> Option<AckEffect> {
    if previous.checked_add(1)? != issued { return None; }
    if observed == issued { Some(AckEffect::Applied) }
    else if observed == previous { Some(AckEffect::NotApplied) }
    else { None }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    Lines,
    Bytes,
}
impl Limit {
    pub const fn name(self) -> &'static str {
        match self { Self::Lines => "lines", Self::Bytes => "bytes" }
    }
    pub const fn lines(self) -> usize {
        match self { Self::Lines => 128, Self::Bytes => 69 }
    }
    pub const fn bytes(self) -> usize {
        match self { Self::Lines => 1024, Self::Bytes => 8192 }
    }
    pub fn line(self, index: usize, out: &mut [u8; 120]) -> usize {
        assert!(index < self.lines());
        let len = match self {
            Self::Lines => 8,
            Self::Bytes if index < 68 => 120,
            Self::Bytes => 32,
        };
        out[..len].fill(b'0');
        out[..4].copy_from_slice(b"G1 X");
        out[len - 3] = b'0' + (index / 100) as u8;
        out[len - 2] = b'0' + (index / 10 % 10) as u8;
        out[len - 1] = b'0' + (index % 10) as u8;
        len
    }
    pub fn load_command(self, index: usize, out: &mut [u8; 192]) -> usize {
        let mut line = [0; 120];
        let len = self.line(index, &mut line);
        let prefix = b"CNC LOAD LINE ";
        out[..prefix.len()].copy_from_slice(prefix);
        out[prefix.len()..prefix.len() + len].copy_from_slice(&line[..len]);
        out[prefix.len() + len] = b'\n';
        prefix.len() + len + 1
    }
}
