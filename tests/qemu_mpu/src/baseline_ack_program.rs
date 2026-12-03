#![forbid(unsafe_code)]

pub const EFFECTS: usize = 9;
pub const QUERY_RETRIES: usize = 8;
pub const DELAY_TICKS: u32 = 110;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Invalid;
pub const fn opcode(step: usize) -> Option<u32> {
    Some(match step {
        10 => 10,
        11 => 1,
        12 | 13 => 3,
        14 => 4,
        15 => 6,
        16..=18 => 11,
        _ => return None,
    })
}
#[derive(Clone, Copy)]
pub struct Confirmation {
    step: usize,
    part: u8,
}
impl Confirmation {
    pub fn new(step: usize) -> Option<Self> {
        if opcode(step).is_some() {
            Some(Self { step, part: 0 })
        } else {
            None
        }
    }
    pub fn part(&self) -> u8 {
        self.part
    }
    pub fn query(&self) -> &'static [u8] {
        if self.step == 10 {
            b"CNC LINK STAT\n"
        } else {
            b"CNC STAT\n"
        }
    }
    pub fn accept(&mut self, text: &str) -> Result<bool, Invalid> {
        if self.step == 10 {
            return if text == "CNC link=bridge" {
                Ok(true)
            } else {
                Err(Invalid)
            };
        }
        match self.part {
            0 => {
                let valid = match self.step {
                    11..=13 => matches!(
                        text,
                        "CNC state=idle machine=unknown loading=1 runtime=online link=bridge"
                            | "CNC state=idle machine=idle loading=1 runtime=online link=bridge"
                    ),
                    14 => matches!(
                        text,
                        "CNC state=idle machine=unknown loading=0 runtime=online link=bridge"
                            | "CNC state=idle machine=idle loading=0 runtime=online link=bridge"
                    ),
                    15..=17 => {
                        text == "CNC state=streaming machine=unknown loading=0 runtime=online link=bridge"
                    }
                    18 => {
                        text == "CNC state=completed machine=idle loading=0 runtime=online link=bridge"
                    }
                    _ => false,
                };
                if !valid {
                    return Err(Invalid);
                }
            }
            1 => {
                // This fixed two-line job has a finite set of legal snapshots.
                let valid = match self.step {
                    11 => text == "CNC lines=0 sent=0 acked=0 inflight=0 inflight_lines=0",
                    12 => text == "CNC lines=1 sent=0 acked=0 inflight=0 inflight_lines=0",
                    13 | 14 => text == "CNC lines=2 sent=0 acked=0 inflight=0 inflight_lines=0",
                    15 => matches!(
                        text,
                        "CNC lines=2 sent=0 acked=0 inflight=0 inflight_lines=0"
                            | "CNC lines=2 sent=1 acked=0 inflight=6 inflight_lines=1"
                            | "CNC lines=2 sent=2 acked=0 inflight=12 inflight_lines=2"
                    ),
                    16 => matches!(
                        text,
                        "CNC lines=2 sent=1 acked=1 inflight=0 inflight_lines=0"
                            | "CNC lines=2 sent=2 acked=1 inflight=6 inflight_lines=1"
                    ),
                    17 | 18 => text == "CNC lines=2 sent=2 acked=2 inflight=0 inflight_lines=0",
                    _ => false,
                };
                if !valid {
                    return Err(Invalid);
                }
            }
            2 => {
                let value = text
                    .strip_prefix("CNC errors=0 last_error=0 last_resp_len=")
                    .ok_or(Invalid)?;
                if value.is_empty() || !value.as_bytes()[0].is_ascii_digit() {
                    return Err(Invalid);
                }
                match value.parse::<usize>() {
                    Ok(0..=96) => return Ok(true),
                    _ => return Err(Invalid),
                }
            }
            _ => return Err(Invalid),
        }
        self.part += 1;
        Ok(false)
    }
}
