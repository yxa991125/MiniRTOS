#![forbid(unsafe_code)]

use crate::app_protocol::{LineAssembler, MAX_LINE_LEN};

pub const OUTPUT_RECORD_BYTES: usize = 512;
pub const RX_INPUT_BYTES: usize = 64;

// These domain-local layouts contain only zero-valid integers, arrays and bools.
pub struct RxPrivate {
    pub assembler: LineAssembler<MAX_LINE_LEN>,
    pub input: [u8; RX_INPUT_BYTES],
    pub rx_gap_events: u32,
    pub line_drops: u32,
    pub command_drops: u32,
}

impl RxPrivate {
    pub fn record_line_drop(&mut self) {
        self.line_drops = self.line_drops.saturating_add(1);
    }

    pub fn record_command_drop(&mut self) {
        self.command_drops = self.command_drops.saturating_add(1);
    }
}

pub struct CommandPrivate {
    pub incoming: [u8; MAX_LINE_LEN + 8],
    pub line: [u8; MAX_LINE_LEN],
    pub output: [u8; OUTPUT_RECORD_BYTES],
    pub request_sequence: u32,
    #[cfg(any(feature = "p4-parse-local", feature = "p4-parse-remote"))]
    pub parse_ok: u32,
    #[cfg(any(feature = "p4-parse-local", feature = "p4-parse-remote"))]
    pub parse_timeout: u32,
    #[cfg(any(feature = "p4-parse-local", feature = "p4-parse-remote"))]
    pub parse_err: u32,
    #[cfg(any(feature = "p4-parse-local", feature = "p4-parse-remote"))]
    pub rx_rpc_ok: u32,
    #[cfg(any(feature = "p4-parse-local", feature = "p4-parse-remote"))]
    pub rx_rpc_unknown: u32,
}

#[cfg(feature = "p4-parse-remote")]
pub struct ParserPrivate {
    pub packet: [u8; 204],
}

pub struct TxPrivate {
    pub record: [u8; OUTPUT_RECORD_BYTES],
    pub len: u16,
    pub sent: u16,
}

pub struct HealthPrivate {
    pub output: [u8; OUTPUT_RECORD_BYTES],
    pub last_report: u32,
    pub last_diagnostics: u32,
    pub initialized: bool,
    pub task_ids: [u32; 8],
    pub task_count: u32,
    pub sample_index: u32,
    pub sample_known: u32,
    pub sample_ticks: [u32; 8],
    pub brief_mask: u32,
    pub diagnostic_mask: u32,
    pub diagnostic_phase: u32,
    pub cycles: u32,
    pub log_records: u32,
    pub log_drops: u32,
}
