#![forbid(unsafe_code)]

pub const ROLES: usize = 4;
pub const CASES: usize = 5;
pub const DEADLINE: u32 = 2000;
pub const RECOVERY_TICKS: u32 = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Case {
    pub operation: u32,
    pub handle: u32,
    pub status: u32,
}

pub fn case(role: usize, index: usize) -> Option<Case> {
    if role >= ROLES { return None; }
    Some(match index {
        // RX is read-only; every other reference role lacks UartRead.
        0 => Case { operation: if role == 1 { 14 } else { 13 }, handle: 0xC001_0301, status: 3 },
        1 => Case { operation: 2, handle: 0, status: 4 },
        2 => Case { operation: 2, handle: 0xC001_0702, status: 4 },
        3 => Case { operation: 2, handle: 0xC001_0301, status: 5 },
        4 => Case { operation: 240, handle: 0, status: 2 },
        _ => return None,
    })
}
