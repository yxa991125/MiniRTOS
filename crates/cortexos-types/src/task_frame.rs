//! Initial eager-stack layouts. Integer registers precede hardware FP registers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub control: u32,
    pub exception_return: u32,
    pub software_words: usize,
    pub hardware_words: usize,
}

impl Layout {
    pub const fn new(unprivileged: bool, floating: bool) -> Self {
        Self {
            control: 2 | unprivileged as u32 | if floating { 4 } else { 0 },
            exception_return: if floating { 0xFFFF_FFED } else { 0xFFFF_FFFD },
            software_words: if floating { 26 } else { 10 },
            hardware_words: if floating { 26 } else { 8 },
        }
    }

    pub const fn words(self) -> usize {
        self.software_words + self.hardware_words
    }

    pub fn initialize(self, frame: &mut [u32], entry: u32, argument: u32, exit: u32) -> bool {
        let Some(frame) = frame.get_mut(..self.words()) else {
            return false;
        };
        frame.fill(0);
        frame[8] = self.control;
        frame[9] = self.exception_return;
        let integer = self.software_words;
        frame[integer] = argument;
        frame[integer + 5] = exit | 1;
        frame[integer + 6] = entry | 1;
        frame[integer + 7] = 0x0100_0000;
        true
    }

    pub fn accepts_protected(self, control: u32, exception_return: u32) -> bool {
        control & !4 == 3 && exception_return == self.exception_return
    }
}

/// Checked geometry; callers must establish this before reading the hardware xPSR.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub saved: usize,
    pub xpsr: usize,
    hardware_end: usize,
    stack_end: usize,
}
impl Bounds {
    pub fn outgoing(psp: usize, exception_return: u32, start: usize, end: usize) -> Option<Self> {
        let (software, hardware) = match exception_return {
            0xFFFF_FFFD => (40, 32),
            0xFFFF_FFED => (104, 104),
            _ => return None,
        };
        let saved = psp.checked_sub(software)?;
        let hardware_end = psp.checked_add(hardware)?;
        if start == 0 || start >= end || psp & 7 != 0 || saved < start || hardware_end > end {
            return None;
        }
        Some(Self { saved, xpsr: psp.checked_add(28)?, hardware_end, stack_end: end })
    }

    pub fn restored(saved: usize, exception_return: u32, start: usize, end: usize) -> Option<Self> {
        let software = match exception_return {
            0xFFFF_FFFD => 40,
            0xFFFF_FFED => 104,
            _ => return None,
        };
        Self::outgoing(saved.checked_add(software)?, exception_return, start, end)
    }

    pub fn complete(self, xpsr: u32) -> bool {
        let padding = if xpsr & (1 << 9) != 0 { 4 } else { 0 };
        self.hardware_end.checked_add(padding).is_some_and(|end| end <= self.stack_end)
    }
}
