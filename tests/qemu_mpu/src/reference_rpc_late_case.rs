//! Receipt oracle only; no RPC implementation or business state.
#![forbid(unsafe_code)]

pub const DELAY_MS: u32 = 130;
pub const MIN_TICKS: u32 = 10_000;
pub const DEADLINE_TICKS: u32 = 12_000;

fn forward(now: u32, then: u32) -> bool {
    let delta = now.wrapping_sub(then);
    delta != 0 && delta < 0x8000_0000
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Client {
    pub pending: u32,
    pub last: u32,
    pub delayed: u32,
    pub accept_tick: u32,
    pub unknown_tick: u32,
    pub stale_tick: u32,
    pub ok_tick: u32,
    pub reply_tick: u32,
    pub submitted: u32,
    pub accepted: u32,
    pub unknown: u32,
    pub ok: u32,
    pub stale: u32,
    pub replied: u32,
}

impl Client {
    pub const fn new() -> Self {
        Self { pending: 0, last: 0, delayed: 0, accept_tick: 0, unknown_tick: 0,
            stale_tick: 0, ok_tick: 0, reply_tick: 0, submitted: 0, accepted: 0,
            unknown: 0, ok: 0, stale: 0, replied: 0 }
    }

    pub fn submit(&mut self, id: u32) -> bool {
        if id == 0 || id <= self.last || self.pending != 0 || self.submitted >= 2
            || self.submitted == 1 && self.stale != 1 { return false; }
        self.pending = id;
        self.last = id;
        self.submitted += 1;
        true
    }

    pub fn accept(&mut self, id: u32, tick: u32) -> Option<bool> {
        if id != self.pending || id == 0 || self.accepted >= self.submitted { return None; }
        let delay = self.accepted == 0;
        if delay {
            self.delayed = id;
            self.accept_tick = tick;
        }
        self.accepted += 1;
        Some(delay)
    }

    pub fn wait_done(&mut self, id: u32, unknown: bool, tick: u32) -> bool {
        if self.pending != id || id == 0 || self.accepted == 0 { return false; }
        if unknown {
            if id != self.delayed || self.unknown != 0 || !forward(tick, self.accept_tick) { return false; }
            self.unknown = 1;
            self.unknown_tick = tick;
        } else {
            if id == self.delayed || self.ok != 0 || self.stale != 1 { return false; }
            self.ok = 1;
            self.ok_tick = tick;
        }
        self.pending = 0;
        true
    }

    pub fn reply_done(&mut self, id: u32, stale: bool, tick: u32) -> bool {
        if stale {
            let elapsed = tick.wrapping_sub(self.accept_tick);
            if id != self.delayed || self.stale != 0 || self.unknown != 1
                || !forward(tick, self.unknown_tick) || elapsed < DELAY_MS || elapsed >= 0x8000_0000 { return false; }
            self.stale = 1;
            self.stale_tick = tick;
        } else {
            if id == self.delayed || id != self.last || self.accepted != 2 || self.stale != 1 || self.replied != 0 { return false; }
            self.replied = 1;
            self.reply_tick = tick;
        }
        true
    }

    pub fn complete(&self) -> bool {
        self.pending == 0 && self.submitted == 2 && self.accepted == 2
            && self.unknown == 1 && self.ok == 1 && self.stale == 1 && self.replied == 1
            && self.last > self.delayed && forward(self.ok_tick, self.stale_tick)
            && self.ok_tick.wrapping_sub(self.reply_tick) < 0x8000_0000
    }
}
