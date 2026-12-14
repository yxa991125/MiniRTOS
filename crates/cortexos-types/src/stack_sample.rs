// Monotonic observed canary watermark, not an instantaneous/WCET proof.
#![forbid(unsafe_code)]
pub const WORDS_PER_STEP: usize = 32;
pub const WIRE_BYTES: usize = 32;
pub const VALID: u32 = 1;
pub const COMPLETE: u32 = 2;
pub const SATURATED: u32 = 4;
pub trait ReadWords {
    fn len(&self) -> usize;
    fn word(&mut self, index: usize) -> u32;
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sample {
    total: u32,
    free: u32,
    cursor: u32,
    passes: u32,
    tick: u32,
    valid: bool,
    saturated: bool,
}
impl Sample {
    pub const fn new() -> Self {
        Self {
            total: 0,
            free: 0,
            cursor: 0,
            passes: 0,
            tick: 0,
            valid: false,
            saturated: false,
        }
    }
    pub fn free(&self) -> Option<usize> {
        self.valid.then_some(self.free as usize)
    }
    pub fn step(&mut self, reader: &mut impl ReadWords, sentinel: u32, now: u32) -> Option<Status> {
        let total = u32::try_from(reader.len()).ok().filter(|&n| n != 0)?;
        if self.total != total {
            *self = Self {
                total,
                ..Self::new()
            };
        }
        let limit = if self.valid { self.free } else { self.total };
        let mut read = 0;
        let mut complete = self.cursor == limit;
        while !complete && read < WORDS_PER_STEP {
            let word = reader.word(self.cursor as usize);
            read += 1;
            if word != sentinel {
                complete = true;
            } else {
                self.cursor += 1;
                complete = self.cursor == limit;
            }
        }
        if complete {
            self.free = if self.valid {
                self.free.min(self.cursor)
            } else {
                self.cursor
            };
            self.valid = true;
            self.tick = now;
            self.saturated |= self.passes == u32::MAX;
            self.passes = self.passes.saturating_add(1);
            self.cursor = 0;
        }
        Some(Status {
            pid: 0,
            total: self.total,
            free: self.free,
            cursor: self.cursor,
            tick: self.tick,
            passes: self.passes,
            words_read: read as u32,
            flags: (self.valid as u32) * VALID
                + (complete as u32) * COMPLETE
                + (self.saturated as u32) * SATURATED,
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    pub pid: u32,
    pub total: u32,
    pub free: u32,
    pub cursor: u32,
    pub tick: u32,
    pub passes: u32,
    pub words_read: u32,
    pub flags: u32,
}
impl Status {
    pub fn valid(self) -> bool {
        self.flags & VALID != 0
    }
    pub fn complete(self) -> bool {
        self.flags & COMPLETE != 0
    }
    pub fn encode(self) -> [u8; WIRE_BYTES] {
        let mut bytes = [0; WIRE_BYTES];
        for (out, n) in bytes.chunks_exact_mut(4).zip([
            self.pid,
            self.total,
            self.free,
            self.cursor,
            self.tick,
            self.passes,
            self.words_read,
            self.flags,
        ]) {
            out.copy_from_slice(&n.to_le_bytes());
        }
        bytes
    }
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != WIRE_BYTES {
            return None;
        }
        let w: [u32; 8] = core::array::from_fn(|i| {
            u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
        });
        if w[0] >= 8
            || w[1] == 0
            || w[2] > w[1]
            || w[3] > w[1]
            || w[6] > WORDS_PER_STEP as u32
            || w[7] & !7 != 0
            || (w[7] & VALID == 0 && (w[2] != 0 || w[4] != 0 || w[5] != 0 || w[7] != 0))
            || (w[7] & VALID != 0 && (w[3] > w[2] || w[5] == 0))
            || (w[7] & COMPLETE != 0 && w[3] != 0)
            || (w[7] & SATURATED != 0 && w[5] != u32::MAX)
        {
            return None;
        }
        Some(Self {
            pid: w[0],
            total: w[1],
            free: w[2],
            cursor: w[3],
            tick: w[4],
            passes: w[5],
            words_read: w[6],
            flags: w[7],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pass_counter_saturates_without_wrapping_or_losing_validity() {
        struct EmptyPrefix;
        impl ReadWords for EmptyPrefix {
            fn len(&self) -> usize {
                1
            }
            fn word(&mut self, _: usize) -> u32 {
                panic!("zero prefix must not read");
            }
        }
        let mut sample = Sample {
            total: 1,
            free: 0,
            passes: u32::MAX - 1,
            valid: true,
            ..Sample::new()
        };
        let first = sample.step(&mut EmptyPrefix, 0, 1).unwrap();
        assert_eq!((first.passes, first.flags), (u32::MAX, VALID | COMPLETE));
        let second = sample.step(&mut EmptyPrefix, 0, 2).unwrap();
        assert_eq!(
            (second.passes, second.flags),
            (u32::MAX, VALID | COMPLETE | SATURATED)
        );
        assert_eq!(Status::decode(&second.encode()), Some(second));
    }
}
