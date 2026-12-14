//! Ordered UART bytes and loss boundaries. Callers provide mutual exclusion.
#![forbid(unsafe_code)]

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    Bytes(usize),
    Gap,
}

pub struct RxStream<const N: usize> {
    bytes: [u16; N],
    head: usize,
    tail: usize,
    len: usize,
    pending_gap: bool,
}

impl<const N: usize> RxStream<N> {
    const GAP: u16 = 0x100;
    const DAMAGED: u16 = 0x200;

    pub const fn new() -> Self {
        assert!(N != 0);
        Self { bytes: [0; N], head: 0, tail: 0, len: 0, pending_gap: false }
    }

    pub fn clear(&mut self) {
        self.head = 0;
        self.tail = 0;
        self.len = 0;
        self.pending_gap = false;
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn has_event(&self) -> bool {
        self.len != 0 || self.pending_gap
    }

    /// The gap follows all queued bytes, even when no marker slot is available.
    pub fn mark_gap(&mut self) {
        self.pending_gap = true;
    }

    pub fn push(&mut self, byte: u8) -> bool {
        self.push_sample(byte, false)
    }

    /// Retain the raw sample for legacy clients, never deliver it to tracked readers.
    pub fn push_sample(&mut self, byte: u8, damaged: bool) -> bool {
        if self.len == N {
            self.mark_gap();
            return false;
        }
        self.bytes[self.head] = byte as u16 | if self.pending_gap { Self::GAP } else { 0 }
            | if damaged { Self::DAMAGED } else { 0 };
        self.pending_gap = false;
        self.head = (self.head + 1) % N;
        self.len += 1;
        true
    }

    /// Return only bytes preceding the next gap; a gap never changes `out`.
    pub fn read(&mut self, out: &mut [u8]) -> Read {
        let mut copied = 0;
        while copied < out.len() {
            if self.len == 0 {
                if copied == 0 && self.pending_gap {
                    self.pending_gap = false;
                    return Read::Gap;
                }
                break;
            }
            if self.bytes[self.tail] & (Self::GAP | Self::DAMAGED) != 0 {
                if copied != 0 { break; }
                if self.bytes[self.tail] & Self::DAMAGED != 0 {
                    self.tail = (self.tail + 1) % N;
                    self.len -= 1;
                } else {
                    self.bytes[self.tail] &= !Self::GAP;
                }
                return Read::Gap;
            }
            out[copied] = self.bytes[self.tail] as u8;
            self.tail = (self.tail + 1) % N;
            self.len -= 1;
            copied += 1;
        }
        Read::Bytes(copied)
    }

    /// Explicit legacy adapter: raw-byte clients do not receive loss markers.
    pub fn pop_raw(&mut self) -> Option<u8> {
        if self.len == 0 {
            self.pending_gap = false;
            return None;
        }
        let byte = self.bytes[self.tail] as u8;
        self.tail = (self.tail + 1) % N;
        self.len -= 1;
        Some(byte)
    }
}
