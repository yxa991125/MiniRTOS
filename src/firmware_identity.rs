//! Build-time firmware identity. This is not a signature or runtime authority.
#![forbid(unsafe_code)]

pub const MAGIC: u32 = 0x4358_4944;
pub const BYTES: usize = 32;
pub const TRUSTED_APP: u32 = 1;
pub const BENCH: u32 = 2;
pub const UART_PROBE: u32 = 3;
pub const MPU_PROBE: u32 = 4;
pub const MPU_LAYOUT: u32 = 5;
pub const MPU_ENTRY_LAYOUT: u32 = 6;
pub const PROTECTED_APP: u32 = 7;
pub const PROTECTED_APP_TIMING: u32 = 8;
pub const TIMING_PROBE: u32 = 9;
pub const APP_ISOLATION_PROBE: u32 = 10;
pub const PROTECTED_REFERENCE: u32 = 11;
pub const REFERENCE_RX_LATENCY: u32 = 12;
pub const REFERENCE_TIMING: u32 = 13;
pub const REFERENCE_FAULT_PROBE: u32 = 14;
pub const CONTEXT_PROBE: u32 = 15;
pub const STARTUP_PROBE: u32 = 16;
pub const UART_DEADLINE_PROBE: u32 = 17;
pub const QUEUE_COST_PROBE: u32 = 18;
pub const PROTECTED_BENCH: u32 = 19;

#[derive(Clone, Copy, Default)]
pub struct Features {
    pub mpu: bool,
    pub probe: bool,
    pub layout: bool,
    pub entry_layout: bool,
    pub bench: bool,
    pub uart: bool,
    pub timing: bool,
    pub reference: bool,
    pub rx_latency: bool,
}

pub fn role(f: Features) -> Option<u32> {
    if (f.probe || f.layout || f.entry_layout || f.timing || f.reference) && !f.mpu
        || f.entry_layout && !f.layout
        || f.bench && f.uart
        || f.mpu && (f.bench || f.uart)
        || f.probe && f.layout
        || f.timing && (f.probe || f.layout || f.entry_layout || f.bench || f.uart)
        || f.reference && (f.probe || f.layout || f.entry_layout || f.bench || f.uart)
        || f.rx_latency && (!f.reference || f.timing)
    {
        return None;
    }
    Some(if f.rx_latency { REFERENCE_RX_LATENCY }
        else if f.reference && f.timing { REFERENCE_TIMING }
        else if f.reference { PROTECTED_REFERENCE }
        else if f.timing { PROTECTED_APP_TIMING }
        else if f.entry_layout { MPU_ENTRY_LAYOUT }
        else if f.layout { MPU_LAYOUT }
        else if f.probe { MPU_PROBE }
        else if f.mpu { PROTECTED_APP }
        else if f.bench { BENCH }
        else if f.uart { UART_PROBE }
        else { TRUSTED_APP })
}

pub fn flags(role: u32) -> Option<u32> {
    // runnable, hardware protection requested, dedicated fixture, link-only.
    Some(match role {
        TRUSTED_APP | BENCH | UART_PROBE => 1,
        MPU_PROBE | PROTECTED_APP_TIMING | APP_ISOLATION_PROBE | REFERENCE_RX_LATENCY | REFERENCE_TIMING | REFERENCE_FAULT_PROBE | CONTEXT_PROBE | STARTUP_PROBE | UART_DEADLINE_PROBE | QUEUE_COST_PROBE | PROTECTED_BENCH => 1 | 2 | 4,
        TIMING_PROBE => 1 | 4,
        MPU_LAYOUT | MPU_ENTRY_LAYOUT => 2 | 4 | 8,
        PROTECTED_APP | PROTECTED_REFERENCE => 1 | 2,
        _ => return None,
    })
}

pub fn encode(board: u32, role: u32, variant: u32) -> Option<[u8; BYTES]> {
    if !(1..=5).contains(&board)
        || (role == BENCH || role >= MPU_PROBE) && board != 1
        || role == UART_PROBE && board == 1
        || match role {
            MPU_PROBE => !(1..=9).contains(&variant),
            TIMING_PROBE => !(1..=6).contains(&variant),
            APP_ISOLATION_PROBE => !(1..=30).contains(&variant),
            REFERENCE_FAULT_PROBE => !(1..=69).contains(&variant),
            CONTEXT_PROBE => !(1..=10).contains(&variant),
            STARTUP_PROBE => !(1..=10).contains(&variant),
            UART_DEADLINE_PROBE => !(1..=12).contains(&variant),
            QUEUE_COST_PROBE => !(1..=3).contains(&variant),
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
