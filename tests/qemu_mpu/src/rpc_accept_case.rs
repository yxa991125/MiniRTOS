#![forbid(unsafe_code)]
pub const COUNT: usize = 6;
pub const WAIT_TICKS: u32 = 20;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode { Finite, Forever, Poll, Zero }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Case(pub usize);
impl Case {
    pub fn new(index: usize) -> Option<Self> { (index < COUNT).then_some(Self(index)) }
    pub fn parse(command: &[u8]) -> Option<Self> {
        match command.strip_prefix(b"rpc-accept ")? {
            [digit @ b'0'..=b'5'] => Self::new((digit - b'0') as usize), _ => None,
        }
    }
    pub fn mode(self) -> Mode {
        match self.0 { 0..=2 => Mode::Finite, 3 => Mode::Forever, 4 => Mode::Poll, _ => Mode::Zero }
    }
    pub fn immediate(self) -> bool { matches!(self.mode(), Mode::Poll | Mode::Zero) }
    pub fn phases(self) -> usize { if self.immediate() { 1 } else { 2 } }
    pub fn recovery(self, round: usize) -> bool { self.immediate() || round == 1 }
    pub fn finite(self, round: usize) -> bool { self.recovery(round) || self.mode() != Mode::Forever }
    pub fn edge(self, round: usize) -> i32 { if self.recovery(round) { -1 } else { self.0 as i32 - 1 } }
    pub fn status(self, round: usize) -> u32 { if !self.recovery(round) && matches!(self.0, 1 | 2) { 8 } else { 0 } }
    pub fn offset(self, round: usize) -> u32 {
        if !self.finite(round) { 35 } else { WAIT_TICKS.wrapping_add(self.edge(round) as u32) }
    }
    pub fn timed_out(self) -> u32 { u32::from(matches!(self.0, 1 | 2)) }
    pub fn started(self) -> u32 { self.phases() as u32 * 2 }
    pub fn stale(self) -> u32 { self.phases() as u32 * 2 - 1 }
    pub fn deferred(self) -> usize { usize::from(self.0 == 1) }
    pub fn empty(self) -> usize { 2 + usize::from(self.mode() == Mode::Zero) }
}
