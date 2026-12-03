#![forbid(unsafe_code)]

pub const COUNT: usize = 8;
pub const WAIT: u32 = 100;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Read, Write, RxReady, TxReady }
#[derive(Clone, Copy)]
pub struct Case(pub usize);
impl Case {
    pub fn new(index: usize) -> Option<Self> { (index < COUNT).then_some(Self(index)) }
    pub fn kind(self) -> Kind {
        match self.0 % 4 { 0 => Kind::Read, 1 => Kind::Write, 2 => Kind::RxReady, _ => Kind::TxReady }
    }
    pub fn name(self) -> &'static str {
        match self.kind() { Kind::Read => "read", Kind::Write => "write", Kind::RxReady => "rx-ready", Kind::TxReady => "tx-ready" }
    }
    pub fn policy(self) -> &'static str { if self.0 < 4 { "priority" } else { "fifo" } }
    pub fn enrolled(self) -> [usize; 2] { if self.0 < 4 { [2,3] } else { [5,4] } }
    pub fn granted(self) -> [usize; 2] { if self.0 < 4 { [3,2] } else { [5,4] } }
    pub fn consuming(self) -> bool { matches!(self.kind(), Kind::Read | Kind::Write) }
    pub fn tx(self) -> bool { matches!(self.kind(), Kind::Write | Kind::TxReady) }
    pub fn value(self) -> u32 { u32::from(self.consuming()) }
    pub fn byte(self, rank: usize) -> u8 { 0x80 + self.0 as u8 * 4 + rank as u8 }
    pub fn wire_bytes(self) -> usize { if self.kind() == Kind::Write { 1026 } else if self.tx() { 1024 } else { 0 } }
    pub fn wire_byte(self, index: usize) -> u8 {
        if index < 1024 { 0x5A } else { 0x30 + (self.granted()[index-1024]-2) as u8 }
    }
}

pub const MIXED_COUNT: usize = 8;
#[derive(Clone, Copy)]
pub struct MixedCase(pub usize);
impl MixedCase {
    pub fn new(index: usize) -> Option<Self> { (index < MIXED_COUNT).then_some(Self(index)) }
    pub fn name(self) -> &'static str {
        ["read-rx", "rx-read", "write-write", "write-tx", "tx-write", "tx-tx", "expire-write", "arrival-ready"][self.0]
    }
    pub fn kinds(self) -> [Kind; 2] {
        match self.0 {
            0 => [Kind::Read, Kind::RxReady], 1 => [Kind::RxReady, Kind::Read],
            2 => [Kind::Write, Kind::Write], 3 => [Kind::Write, Kind::TxReady],
            4 => [Kind::TxReady, Kind::Write], 5 => [Kind::TxReady, Kind::TxReady],
            6 => [Kind::Write, Kind::Write], _ => [Kind::Write, Kind::TxReady],
        }
    }
    pub fn tx(self) -> bool { self.0 >= 2 }
    pub fn lengths(self) -> [usize; 2] { if self.tx() { [512, 1] } else { [1, 1] } }
    pub fn values(self) -> [u32; 2] {
        core::array::from_fn(|i| match self.kinds()[i] {
            Kind::Read => 1, Kind::Write if !(self.expires() && i == 0) => self.lengths()[i] as u32, _ => 0,
        })
    }
    pub fn expires(self) -> bool { self.0 >= 6 }
    pub fn arrival(self) -> bool { self.0 == 7 }
    pub fn pulses(self) -> usize { match self.0 { 1 | 6 => 1, 2 | 3 => 3, _ => 2 } }
    pub fn released(self, pulse: usize) -> usize { if self.tx() && !self.expires() && pulse == 1 {511} else {1} }
    pub fn completed(self, pulse: usize) -> usize {
        match self.0 { 0 => pulse + 1, 1 => 2, 2 | 3 => pulse, 4 | 5 => pulse * 2, _ => 0 }
    }
    pub fn delivered_offset(self, rank: usize) -> u32 {
        match self.0 { 0 => rank as u32 * 5, 1 => 0, 2 | 3 => 5 + rank as u32 * 5, 7 => 8, _ => 5 }
    }
    pub fn ring_after(self, pulse: usize) -> usize {
        match self.0 {
            0 => pulse, 1 => 0, 2 => if pulse == 0 {1023} else {1024},
            3 => if pulse == 1 {1024} else {1023},
            4 => if pulse == 0 {1023} else {513},
            5 => if pulse == 0 {1023} else {512},
            _ => 1023,
        }
    }
    pub fn rx_byte(self, pulse: usize) -> u8 { 0xB0 + self.0 as u8 * 4 + pulse as u8 }
    pub fn writer_byte(self, rank: usize) -> u8 { 0x60 + self.0 as u8 * 2 + rank as u8 }
    pub fn wire_bytes(self) -> usize {
        if !self.tx() { return 0; }
        if self.expires() { return 1025; }
        1024 + (0..2).filter(|i| self.kinds()[*i] == Kind::Write)
            .map(|i| self.lengths()[i]).sum::<usize>()
    }
    pub fn wire_byte(self, index: usize) -> u8 {
        assert!(index < self.wire_bytes());
        if index < 1024 { 0x5A }
        else if self.arrival() { 0xA5 }
        else if !self.expires() && self.kinds()[0] == Kind::Write && index < 1536 { self.writer_byte(0) }
        else { self.writer_byte(1) }
    }
}
