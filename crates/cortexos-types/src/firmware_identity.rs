//! Build-time firmware identity. This is not a signature or runtime authority.
#![forbid(unsafe_code)]

pub const MAGIC: u32 = 0x4358_4944;
pub const BYTES: usize = 32;
pub const TRUSTED_APP: u32 = 1;
pub const BENCH: u32 = 2;
// Role IDs are part of the ELF schema. Do not reuse retired IDs.
pub const PROTECTED_REFERENCE: u32 = 11;
pub const REFERENCE_FAULT_PROBE: u32 = 14;
pub const CONTEXT_PROBE: u32 = 15;
pub const STARTUP_PROBE: u32 = 16;
pub const UART_DEADLINE_PROBE: u32 = 17;
pub const PROTECTED_BENCH: u32 = 19;

#[derive(Clone, Copy, Default)]
pub struct Features {
    pub mpu: bool,
    pub bench: bool,
    pub reference: bool,
    pub protected_bench: bool,
}

pub fn role(f: Features) -> Option<u32> {
    match (f.mpu, f.bench, f.reference, f.protected_bench) {
        (false, false, false, false) => Some(TRUSTED_APP),
        (false, true, false, false) => Some(BENCH),
        (true, false, true, false) => Some(PROTECTED_REFERENCE),
        (true, false, true, true) => Some(PROTECTED_BENCH),
        _ => None,
    }
}

pub fn flags(role: u32) -> Option<u32> {
    // runnable, hardware protection requested, dedicated fixture, link-only.
    Some(match role {
        TRUSTED_APP | BENCH => 1,
        REFERENCE_FAULT_PROBE | CONTEXT_PROBE | STARTUP_PROBE | UART_DEADLINE_PROBE | PROTECTED_BENCH => 1 | 2 | 4,
        PROTECTED_REFERENCE => 1 | 2,
        _ => return None,
    })
}

pub fn encode(board: u32, role: u32, variant: u32) -> Option<[u8; BYTES]> {
    if !(1..=3).contains(&board)
        || board == 2 && !matches!(role, TRUSTED_APP | BENCH | PROTECTED_REFERENCE | PROTECTED_BENCH)
        || board == 3 && !matches!(role, TRUSTED_APP | PROTECTED_REFERENCE | PROTECTED_BENCH)
        || match role {
            REFERENCE_FAULT_PROBE => !(1..=69).contains(&variant),
            CONTEXT_PROBE => !(1..=10).contains(&variant),
            STARTUP_PROBE => !(1..=10).contains(&variant),
            UART_DEADLINE_PROBE => !(1..=12).contains(&variant),
            _ => variant != 0,
        }
    {
        return None;
    }
    let words = [MAGIC, 1, BYTES as u32, board, role, variant, flags(role)?, 0];
    let mut bytes = [0; BYTES];
    for (i, word) in words.into_iter().enumerate() {
        bytes[i * 4..i * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
    Some(bytes)
}
