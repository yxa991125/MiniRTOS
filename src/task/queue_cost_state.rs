//! Contract for the dedicated QueueSend experiment, not a public service ABI.
#![forbid(unsafe_code)]

pub const CASES: u32 = 32;
pub const SAMPLES: usize = 8;
pub const Q_POINTS: usize = 7;
pub const TARGET: usize = 8;
pub const AUXILIARY: usize = 9;
pub const TARGET_TAG: u32 = 0x5143_0000;

pub fn auxiliary_remaining(deadline: u32, now: u32, sampled_ticks: u32) -> Option<u32> {
    let remaining = deadline.wrapping_sub(now);
    if sampled_ticks > 0 && sampled_ticks <= 50 && remaining > 0 && remaining <= sampled_ticks {
        Some(remaining)
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Case {
    pub id: u32,
    pub payload: u32,
    pub timed: bool,
    pub occupied: u32,
    pub receivers: u32,
    pub senders: u32,
    pub expired: u32,
}

impl Case {
    pub const fn decode(id: u32) -> Option<Self> {
        if id >= CASES { return None; }
        let mut c = Self { id, payload: 130, timed: id & 1 != 0,
            occupied: 0, receivers: 0, senders: 0, expired: 0 };
        match id {
            0..=7 => c.payload = [0, 3, 130, 512][(id / 2) as usize],
            8..=11 => c.occupied = if id < 10 { 4 } else { 8 },
            12..=15 => c.receivers = if id < 14 { 1 } else { 3 },
            16..=19 => { c.occupied = 8; c.senders = if id < 18 { 1 } else { 3 }; }
            20..=23 => { c.occupied = 4; c.expired = if id < 22 { 1 } else { 3 }; }
            24..=27 => { c.payload = 512; c.receivers = if id < 26 { 1 } else { 3 }; }
            28..=29 => { c.payload = 512; c.timed = true; c.occupied = 4;
                c.expired = if id == 28 { 1 } else { 3 }; }
            30..=31 => { c.payload = 512; c.occupied = 8; }
            _ => return None,
        }
        Some(c)
    }
    pub const fn peers(self) -> u32 { self.receivers + self.senders + self.expired }
    pub const fn blocks(self) -> bool { self.occupied == 8 && self.timed }
    pub const fn expected_outcome(self) -> u32 {
        if self.blocks() { 2 } else if self.occupied == 8 { 1 } else { 0 }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Record {
    pub sequence: u32,
    pub case: u32,
    pub pid: u32,
    pub slot: u32,
    pub tag: u32,
    pub payload: u32,
    pub wait_kind: u32,
    pub wait_ticks: u32,
    pub occupied: u32,
    pub receivers: u32,
    pub senders: u32,
    pub due: u32,
    pub expired: u32,
    pub pumps: u32,
    pub status: u32,
    pub outcome: u32,
    pub phase: u32,
    pub start_switches: u32,
    pub end_switches: u32,
    pub envelope_cycles: u32,
    pub envelope_ticks: u32,
    pub handler_cycles: u32,
    pub envelope_flags: u32,
    pub q_valid: u32,
    pub q: [u32; Q_POINTS],
    pub valid: u32,
}
impl Record {
    pub const fn new() -> Self {
        Self { sequence: 0, case: 0, pid: 0, slot: 0, tag: 0, payload: 0,
            wait_kind: 0, wait_ticks: 0, occupied: 0, receivers: 0, senders: 0,
            due: 0, expired: 0, pumps: 0, status: 0, outcome: 0, phase: 0,
            start_switches: 0, end_switches: 0, envelope_cycles: 0,
            envelope_ticks: 0, handler_cycles: 0, envelope_flags: 0, q_valid: 0,
            q: [0; Q_POINTS], valid: 0 }
    }
    pub fn stamp(&mut self, point: usize, cycles: u32) {
        if point >= Q_POINTS || self.q_valid & (1 << point) != 0 {
            self.q_valid |= 1 << 31;
        } else {
            self.q[point] = cycles;
            self.q_valid |= 1 << point;
        }
    }
    pub fn state_matches(&self, c: Case) -> bool {
        self.case == c.id && self.sequence >= 1 && self.sequence <= SAMPLES as u32
            && self.slot == TARGET as u32 && self.tag == TARGET_TAG | self.sequence
            && self.payload == c.payload && self.wait_kind == u32::from(c.timed)
            && self.wait_ticks == if c.timed { 100 } else { 0 }
            && self.occupied == c.occupied && self.receivers == c.receivers
            && self.senders == c.senders && self.due == c.expired
    }
    pub fn q_deltas(&self) -> Option<[u32; 6]> {
        if self.q_valid != 0x7f { return None; }
        let mut out = [0; 6];
        for i in 0..6 {
            out[i] = self.q[i + 1].wrapping_sub(self.q[i]);
            if out[i] >= 0x8000_0000 { return None; }
        }
        Some(out)
    }
}
const _: () = assert!(core::mem::size_of::<Record>() == 128);
