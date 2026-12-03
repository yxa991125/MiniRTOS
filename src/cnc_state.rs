#![forbid(unsafe_code)]

// Sender business data shared by legacy execution and protected arena layouts.
use crate::cnc_gcode::{JOB_ARENA_BYTES, MAX_GCODE_LINE_LEN, MAX_JOB_LINES};

pub(crate) const RESPONSE_LINE_LEN: usize = 96;
pub(crate) const INFLIGHT_DEPTH: usize = 32;

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SenderTransport {
    CncUart,
    Bridge,
}

impl SenderTransport {
    pub const fn code(self) -> u8 {
        self as u8
    }

    pub const fn from_code(code: u8) -> Self {
        match code {
            1 => Self::Bridge,
            _ => Self::CncUart,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CncUart => "uart",
            Self::Bridge => "bridge",
        }
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SenderState {
    Disconnected,
    Idle,
    AwaitBanner,
    Streaming,
    Hold,
    Aborting,
    Completed,
    Faulted,
}

impl SenderState {
    pub const fn code(self) -> u8 {
        self as u8
    }

    pub const fn from_code(code: u8) -> Self {
        match code {
            0 => Self::Disconnected,
            1 => Self::Idle,
            2 => Self::AwaitBanner,
            3 => Self::Streaming,
            4 => Self::Hold,
            5 => Self::Aborting,
            6 => Self::Completed,
            7 => Self::Faulted,
            _ => Self::Faulted,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Disconnected => "disconnected",
            Self::Idle => "idle",
            Self::AwaitBanner => "await_banner",
            Self::Streaming => "streaming",
            Self::Hold => "hold",
            Self::Aborting => "aborting",
            Self::Completed => "completed",
            Self::Faulted => "faulted",
        }
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MachineState {
    Unknown,
    Idle,
    Run,
    Hold,
    Queue,
    Alarm,
    Check,
    Door,
    Home,
    Sleep,
}

impl MachineState {
    pub const fn code(self) -> u8 {
        self as u8
    }

    pub const fn from_code(code: u8) -> Self {
        match code {
            0 => Self::Unknown,
            1 => Self::Idle,
            2 => Self::Run,
            3 => Self::Hold,
            4 => Self::Queue,
            5 => Self::Alarm,
            6 => Self::Check,
            7 => Self::Door,
            8 => Self::Home,
            9 => Self::Sleep,
            _ => Self::Unknown,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Idle => "idle",
            Self::Run => "run",
            Self::Hold => "hold",
            Self::Queue => "queue",
            Self::Alarm => "alarm",
            Self::Check => "check",
            Self::Door => "door",
            Self::Home => "home",
            Self::Sleep => "sleep",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SenderCommandError {
    Busy,
    NotLoading,
    NoJob,
    SenderOffline,
    UartUnavailable,
    ControlQueueFull,
    JobFull,
    JobArenaFull,
    LineTooLong,
    OutputBackpressure,
}

impl SenderCommandError {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Busy => "busy",
            Self::NotLoading => "not_loading",
            Self::NoJob => "no_job",
            Self::SenderOffline => "sender_offline",
            Self::UartUnavailable => "cnc_uart_unavailable",
            Self::ControlQueueFull => "sender_control_full",
            Self::JobFull => "job_full",
            Self::JobArenaFull => "job_full",
            Self::LineTooLong => "line_too_long",
            Self::OutputBackpressure => "output_backpressure",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadLineOutcome {
    Stored,
    Ignored,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SenderSnapshot {
    pub state: SenderState,
    pub machine_state: MachineState,
    pub loading: bool,
    pub job_lines: usize,
    pub sent_lines: usize,
    pub acked_lines: usize,
    pub inflight_bytes: usize,
    pub inflight_lines: usize,
    pub error_count: u32,
    pub last_error_code: u16,
    pub last_response_len: usize,
    pub last_response: [u8; RESPONSE_LINE_LEN],
}

impl SenderSnapshot {
    pub fn last_response_bytes(&self) -> &[u8] {
        &self.last_response[..self.last_response_len]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SenderStatus {
    pub state: SenderState,
    pub machine_state: MachineState,
    pub loading: bool,
    pub job_lines: usize,
    pub sent_lines: usize,
    pub acked_lines: usize,
    pub inflight_bytes: usize,
    pub inflight_lines: usize,
    pub error_count: u32,
    pub last_error_code: u16,
    pub last_response_len: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ControlOp {
    Start = 1,
    Pause = 2,
    Resume = 3,
    Abort = 4,
    StartNoReset = 5,
}

impl ControlOp {
    pub(crate) fn from_raw(raw: usize) -> Option<Self> {
        match raw {
            1 => Some(Self::Start),
            2 => Some(Self::Pause),
            3 => Some(Self::Resume),
            4 => Some(Self::Abort),
            5 => Some(Self::StartNoReset),
            _ => None,
        }
    }
}

pub(crate) struct SenderCore {
    pub(crate) state_code: u8,
    pub(crate) machine_state_code: u8,
    pub(crate) loading: bool,
    pub(crate) next_send_line: usize,
    pub(crate) acked_lines: usize,
    pub(crate) inflight_line_idx: [u16; INFLIGHT_DEPTH],
    pub(crate) inflight_line_bytes: [u8; INFLIGHT_DEPTH],
    pub(crate) inflight_head: usize,
    pub(crate) inflight_tail: usize,
    pub(crate) inflight_len: usize,
    pub(crate) inflight_total_bytes: usize,
    pub(crate) poll_due_ms: u32,
    pub(crate) state_since_ms: u32,
    pub(crate) abort_since_ms: u32,
    pub(crate) abort_reset_sent: bool,
    pub(crate) hold_stable_samples: u8,
    pub(crate) error_count: u32,
    pub(crate) last_error_code: u16,
    pub(crate) last_response_len: usize,
    pub(crate) last_response: [u8; RESPONSE_LINE_LEN],
    pub(crate) response_buf: [u8; RESPONSE_LINE_LEN],
    pub(crate) response_len: usize,
    pub(crate) response_dropping: bool,
}

pub(crate) struct JobStore {
    pub(crate) loading: bool,
    pub(crate) job_lines: usize,
    pub(crate) arena_used: usize,
    pub(crate) line_offsets: [u16; MAX_JOB_LINES],
    pub(crate) line_lengths: [u8; MAX_JOB_LINES],
    pub(crate) arena: [u8; JOB_ARENA_BYTES],
}

impl SenderCore {
    pub(crate) const fn new() -> Self {
        Self {
            state_code: SenderState::Disconnected.code(),
            machine_state_code: MachineState::Unknown.code(),
            loading: false,
            next_send_line: 0,
            acked_lines: 0,
            inflight_line_idx: [0; INFLIGHT_DEPTH],
            inflight_line_bytes: [0; INFLIGHT_DEPTH],
            inflight_head: 0,
            inflight_tail: 0,
            inflight_len: 0,
            inflight_total_bytes: 0,
            poll_due_ms: 0,
            state_since_ms: 0,
            abort_since_ms: 0,
            abort_reset_sent: false,
            hold_stable_samples: 0,
            error_count: 0,
            last_error_code: 0,
            last_response_len: 0,
            last_response: [0; RESPONSE_LINE_LEN],
            response_buf: [0; RESPONSE_LINE_LEN],
            response_len: 0,
            response_dropping: false,
        }
    }

    pub(crate) fn clear_job(&mut self) {
        self.loading = false;
        self.next_send_line = 0;
        self.acked_lines = 0;
        self.inflight_head = 0;
        self.inflight_tail = 0;
        self.inflight_len = 0;
        self.inflight_total_bytes = 0;
    }

    pub(crate) fn reset_runtime(&mut self, now_ms: u32) {
        self.next_send_line = 0;
        self.acked_lines = 0;
        self.inflight_head = 0;
        self.inflight_tail = 0;
        self.inflight_len = 0;
        self.inflight_total_bytes = 0;
        self.poll_due_ms = now_ms;
        self.state_since_ms = now_ms;
        self.abort_since_ms = now_ms;
        self.abort_reset_sent = false;
        self.hold_stable_samples = 0;
        self.response_len = 0;
        self.response_dropping = false;
        self.last_error_code = 0;
        self.machine_state_code = MachineState::Unknown.code();
    }

    pub(crate) fn state(&self) -> SenderState {
        SenderState::from_code(self.state_code)
    }

    pub(crate) fn set_state(&mut self, state: SenderState) {
        self.state_code = state.code();
    }

    pub(crate) fn machine_state(&self) -> MachineState {
        MachineState::from_code(self.machine_state_code)
    }

    pub(crate) fn set_machine_state(&mut self, state: MachineState) {
        self.machine_state_code = state.code();
    }

    pub(crate) fn is_busy(&self) -> bool {
        matches!(
            self.state(),
            SenderState::AwaitBanner
                | SenderState::Streaming
                | SenderState::Hold
                | SenderState::Aborting
        )
    }

    pub(crate) fn push_inflight(&mut self, line_index: usize, bytes: usize) {
        self.inflight_line_idx[self.inflight_head] = line_index as u16;
        self.inflight_line_bytes[self.inflight_head] = bytes as u8;
        self.inflight_head = (self.inflight_head + 1) % INFLIGHT_DEPTH;
        self.inflight_len += 1;
        self.inflight_total_bytes += bytes;
    }

    pub(crate) fn pop_inflight(&mut self) -> Option<usize> {
        if self.inflight_len == 0 {
            return None;
        }

        let line_index = self.inflight_line_idx[self.inflight_tail] as usize;
        let bytes = self.inflight_line_bytes[self.inflight_tail] as usize;
        self.inflight_tail = (self.inflight_tail + 1) % INFLIGHT_DEPTH;
        self.inflight_len -= 1;
        self.inflight_total_bytes = self.inflight_total_bytes.saturating_sub(bytes);
        self.acked_lines = self.acked_lines.saturating_add(1);
        Some(line_index)
    }

    pub(crate) fn complete_all_sent_lines(&mut self, total_lines: usize, now_ms: u32) {
        self.acked_lines = total_lines;
        self.inflight_head = 0;
        self.inflight_tail = 0;
        self.inflight_len = 0;
        self.inflight_total_bytes = 0;
        self.set_state(SenderState::Completed);
        self.state_since_ms = now_ms;
    }

    pub(crate) fn can_queue_more(&self, next_line_len: usize) -> bool {
        self.inflight_len < INFLIGHT_DEPTH && self.inflight_total_bytes + next_line_len + 1 < 127
    }

    pub(crate) fn remember_response(&mut self, response: &[u8]) {
        let len = response.len().min(RESPONSE_LINE_LEN);
        self.last_response[..len].copy_from_slice(&response[..len]);
        self.last_response_len = len;
    }

    pub(crate) fn finish_line_if_ready(&mut self) -> Option<[u8; RESPONSE_LINE_LEN]> {
        if self.response_len == 0 {
            return None;
        }

        let mut line = [0u8; RESPONSE_LINE_LEN];
        line[..self.response_len].copy_from_slice(&self.response_buf[..self.response_len]);
        self.response_len = 0;
        Some(line)
    }
}

impl JobStore {
    pub(crate) const fn new() -> Self {
        Self {
            loading: false,
            job_lines: 0,
            arena_used: 0,
            line_offsets: [0; MAX_JOB_LINES],
            line_lengths: [0; MAX_JOB_LINES],
            arena: [0; JOB_ARENA_BYTES],
        }
    }

    pub(crate) fn clear(&mut self) {
        self.loading = false;
        self.job_lines = 0;
        self.arena_used = 0;
    }

    pub(crate) fn push_line(&mut self, bytes: &[u8]) -> Result<(), SenderCommandError> {
        if self.job_lines >= MAX_JOB_LINES {
            return Err(SenderCommandError::JobFull);
        }
        if self.arena_used + bytes.len() > JOB_ARENA_BYTES {
            return Err(SenderCommandError::JobArenaFull);
        }

        let offset = self.arena_used;
        self.arena[offset..offset + bytes.len()].copy_from_slice(bytes);
        self.line_offsets[self.job_lines] = offset as u16;
        self.line_lengths[self.job_lines] = bytes.len() as u8;
        self.job_lines += 1;
        self.arena_used += bytes.len();
        Ok(())
    }

    pub(crate) fn copy_line(
        &self,
        line_index: usize,
        out: &mut [u8; MAX_GCODE_LINE_LEN],
    ) -> Option<usize> {
        if line_index >= self.job_lines {
            return None;
        }

        let offset = self.line_offsets[line_index] as usize;
        let len = self.line_lengths[line_index] as usize;
        out[..len].copy_from_slice(&self.arena[offset..offset + len]);
        Some(len)
    }
}

/// All-zero bits are a valid initial value: fields contain no references or enums.
pub(crate) struct SenderPrivate {
    pub(crate) core: SenderCore,
    pub(crate) job: JobStore,
    pub(crate) runtime_online: bool,
    pub(crate) transport_code: u8,
    pub(crate) bridge_sequence: u32,
}

impl SenderPrivate {
    pub(crate) const fn new() -> Self {
        Self {
            core: SenderCore::new(),
            job: JobStore::new(),
            runtime_online: false,
            transport_code: SenderTransport::CncUart.code(),
            bridge_sequence: 0,
        }
    }
}
