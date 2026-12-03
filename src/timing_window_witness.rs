//! Timing-only serial session. All mutable state belongs to the command arena.
#![forbid(unsafe_code)]

pub const WIRE_BYTES: usize = 32;
pub const SPAN: u64 = 120_000_000;
pub const LOAD_ROOM: u64 = 90_000_000;
pub const CAPTURE: u32 = 2;
pub const FROZEN: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub phase: u32,
    pub invalid: bool,
    pub clock_ok: bool,
    pub now: u64,
    pub deadline: u64,
}
impl Snapshot {
    pub fn from_words(w: [u32; 8]) -> Option<Self> {
        if w[0] != 1 || w[1] > FROZEN || w[2] > 1 || w[3] > 1 { return None; }
        Some(Self {
            phase: w[1], invalid: w[2] != 0, clock_ok: w[3] != 0,
            now: u64::from(w[4]) | (u64::from(w[5]) << 32),
            deadline: u64::from(w[6]) | (u64::from(w[7]) << 32),
        })
    }
    fn validate(self) -> Result<(), Refusal> {
        if self.invalid || !self.clock_ok { return Err(Refusal::Invalid); }
        let origin = self.deadline.checked_sub(SPAN).ok_or(Refusal::Range)?;
        match self.phase {
            CAPTURE if origin <= self.now && self.now < self.deadline => Ok(()),
            FROZEN if self.now >= self.deadline => Ok(()),
            _ => Err(Refusal::Range),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action { Start, End, Frozen }
impl Action {
    pub fn text(self) -> &'static str {
        match self { Self::Start => "START", Self::End => "END", Self::Frozen => "FROZEN" }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal { Syntax, Invalid, Range, Order, Session, Room, Window, Backwards }
impl Refusal {
    pub fn text(self) -> &'static str {
        match self {
            Self::Syntax => "syntax", Self::Invalid => "invalid", Self::Range => "range",
            Self::Order => "order", Self::Session => "session", Self::Room => "room",
            Self::Window => "window", Self::Backwards => "backwards",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request { pub action: Action, pub nonce: [u32; 4] }
impl Request {
    pub fn parse(text: &str) -> Result<Self, Refusal> {
        let mut fields = text.split(' ');
        if fields.next() != Some("TIMING") { return Err(Refusal::Syntax); }
        let action = match fields.next() {
            Some("START") => Action::Start, Some("END") => Action::End,
            Some("FROZEN") => Action::Frozen, _ => return Err(Refusal::Syntax),
        };
        let token = fields.next().ok_or(Refusal::Syntax)?.as_bytes();
        if fields.next().is_some() || token.len() != 32 { return Err(Refusal::Syntax); }
        let mut nonce = [0u32; 4];
        for (word, bytes) in nonce.iter_mut().zip(token.chunks_exact(8)) {
            for &b in bytes {
                let digit = match b {
                    b'0'..=b'9' => b - b'0', b'a'..=b'f' => b - b'a' + 10,
                    _ => return Err(Refusal::Syntax),
                };
                *word = (*word << 4) | u32::from(digit);
            }
        }
        if nonce == [0; 4] { return Err(Refusal::Syntax); }
        Ok(Self { action, nonce })
    }
}

// Integer-only, zero-valid: reset discards the session instead of echoing a nonce.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Session {
    nonce: [u32; 4],
    deadline: u64,
    last: u64,
    stage: u32,
}
impl Session {
    pub fn accept(&mut self, r: Request, s: Snapshot) -> Result<u32, Refusal> {
        if r.nonce == [0; 4] { return Err(Refusal::Syntax); }
        s.validate()?;
        let stage = match r.action {
            Action::Start => {
                if self.stage != 0 || s.phase != CAPTURE { return Err(Refusal::Order); }
                if s.deadline - s.now < LOAD_ROOM { return Err(Refusal::Room); }
                1
            }
            Action::End | Action::Frozen => {
                if r.nonce != self.nonce { return Err(Refusal::Session); }
                if s.now < self.last { return Err(Refusal::Backwards); }
                match r.action {
                    Action::End => {
                        if self.stage != 1 || s.phase != CAPTURE { return Err(Refusal::Order); }
                        if s.deadline != self.deadline { return Err(Refusal::Window); }
                        2
                    }
                    _ => {
                        if self.stage != 2 || s.phase != FROZEN { return Err(Refusal::Order); }
                        if s.deadline < self.deadline { return Err(Refusal::Window); }
                        3
                    }
                }
            }
        };
        self.stage = stage;
        self.nonce = r.nonce;
        self.last = s.now;
        if stage == 1 { self.deadline = s.deadline; }
        Ok(stage)
    }
}
const _: () = assert!(core::mem::size_of::<Session>() == 40);
