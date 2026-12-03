#![forbid(unsafe_code)]

use crate::app_protocol::{LineAssembler, MAX_LINE_LEN};

pub(crate) const OUTPUT_RECORD_BYTES: usize = 512;
pub(crate) const RX_INPUT_BYTES: usize = 64;

// These domain-local layouts contain only zero-valid integers, arrays and bools.
pub(crate) struct RxPrivate {
    pub(crate) assembler: LineAssembler<MAX_LINE_LEN>,
    pub(crate) input: [u8; RX_INPUT_BYTES],
    pub(crate) rx_gap_events: u32,
    pub(crate) line_drops: u32,
    pub(crate) command_drops: u32,
}

impl RxPrivate {
    pub(crate) fn record_line_drop(&mut self) {
        self.line_drops = self.line_drops.saturating_add(1);
    }

    pub(crate) fn record_command_drop(&mut self) {
        self.command_drops = self.command_drops.saturating_add(1);
    }
}

pub(crate) struct CommandPrivate {
    pub(crate) incoming: [u8; MAX_LINE_LEN + 8],
    pub(crate) line: [u8; MAX_LINE_LEN],
    pub(crate) output: [u8; OUTPUT_RECORD_BYTES],
    pub(crate) request_sequence: u32,
    #[cfg(feature = "mpu-lse-prepared")]
    pub(crate) timing_window: crate::timing_window_witness::Session,
}

pub(crate) struct TxPrivate {
    pub(crate) record: [u8; OUTPUT_RECORD_BYTES],
    pub(crate) len: u16,
    pub(crate) sent: u16,
}

pub(crate) struct HealthPrivate {
    pub(crate) output: [u8; OUTPUT_RECORD_BYTES],
    pub(crate) last_report: u32,
    pub(crate) last_diagnostics: u32,
    pub(crate) initialized: bool,
    pub(crate) task_ids: [u32; 8],
    pub(crate) task_count: u32,
    pub(crate) sample_index: u32,
    pub(crate) sample_known: u32,
    pub(crate) sample_ticks: [u32; 8],
    pub(crate) brief_mask: u32,
    pub(crate) diagnostic_mask: u32,
    pub(crate) diagnostic_phase: u32,
    pub(crate) cycles: u32,
    pub(crate) log_records: u32,
    pub(crate) log_drops: u32,
}
