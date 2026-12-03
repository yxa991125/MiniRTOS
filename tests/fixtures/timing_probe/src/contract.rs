#![forbid(unsafe_code)]

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Case { Wfi = 1, Stopped = 2, Prescaler = 3, SleepGate = 4 }

#[derive(Clone, Copy, Default)]
pub struct Sample {
    pub tick_before: u32, pub tick_after: u32,
    pub timer_before: u32, pub timer_after: u32,
    pub cycles_before: u32, pub cycles_after: u32,
    pub sleep_before: u32, pub sleep_after: u32,
}
impl Sample {
    pub fn words(self) -> [u32; 8] {
        [self.tick_before, self.tick_after, self.timer_before, self.timer_after,
         self.cycles_before, self.cycles_after, self.sleep_before, self.sleep_after]
    }
    pub fn slept(self) -> bool {
        self.sleep_before <= 255 && self.sleep_after <= 255
            && (self.sleep_after as u8).wrapping_sub(self.sleep_before as u8) != 0
    }
}

pub fn valid(case: Case, samples: &[Sample], initial: u32, final_capture: u32,
             psc: u32, cr1: u32, lpen: u32) -> bool {
    if initial != 0 { return false; }
    match case {
        Case::Wfi | Case::SleepGate => {
            samples.len() == 16 && psc == 83 && cr1 == 1
                && (lpen & 1 != 0) == (case == Case::Wfi)
                && final_capture == if case == Case::Wfi { 0 } else { 1 }
                && samples.iter().any(|s| s.slept())
                && samples.iter().all(|s| {
                    let elapsed = s.timer_after.wrapping_sub(s.timer_before);
                    s.tick_after.wrapping_sub(s.tick_before) == 1
                        && s.sleep_before <= 255 && s.sleep_after <= 255
                        && s.cycles_after.wrapping_sub(s.cycles_before) != 0
                        && if case == Case::Wfi { (500..=1500).contains(&elapsed) } else { elapsed < 250 }
                })
        }
        Case::Stopped | Case::Prescaler => {
            samples.len() == 1 && final_capture == 1 && lpen & 1 != 0
                && (2..=4).contains(&samples[0].tick_after.wrapping_sub(samples[0].tick_before))
                && if case == Case::Stopped {
                    psc == 83 && cr1 == 0 && samples[0].timer_after == samples[0].timer_before
                } else {
                    psc == 84 && cr1 == 1 && samples[0].timer_after.wrapping_sub(samples[0].timer_before) > 0
                }
        }
    }
}
