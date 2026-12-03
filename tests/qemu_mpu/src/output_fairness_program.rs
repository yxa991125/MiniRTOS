#![forbid(unsafe_code)]

pub const JOB_LINES: usize = 8;
pub const BAD_LINES: usize = 12;
pub const DIAGNOSTICS: usize = 8;
pub const BAD_BYTES: usize = 194;
pub fn bad_line(out: &mut [u8; 200]) -> usize {
    out[..193].fill(b'z');
    out[193] = b'\n';
    BAD_BYTES
}

// Independent observable contract, not a copy of TX's queue-selection algorithm.
#[derive(Default)]
pub struct Fairness {
    pub accepted: usize,
    pub diagnostics: usize,
    pub reliable: usize,
    pub run: usize,
    pub max_run: usize,
}
impl Fairness {
    pub const fn new() -> Self {
        Self { accepted: 0, diagnostics: 0, reliable: 0, run: 0, max_run: 0 }
    }
    pub fn commit(&mut self, diagnostic: bool) -> Result<(), ()> {
        if diagnostic {
            if self.diagnostics >= self.accepted { return Err(()); }
            self.diagnostics += 1;
            self.run = 0;
        } else if self.diagnostics < self.accepted {
            self.reliable += 1;
            self.run += 1;
            self.max_run = self.max_run.max(self.run);
            if self.run > 8 { return Err(()); }
        }
        Ok(())
    }
}
