#![forbid(unsafe_code)]

use core::fmt::Write;
use core::str;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};

use crate::cnc_gcode::{self, JOB_ARENA_BYTES, MAX_GCODE_LINE_LEN, MAX_JOB_LINES, PreprocessError};
use crate::device::{cnc_uart, uart};
use crate::ipc::mqueue::SyncMsgQueue;
use crate::kernel;
use crate::log;
use crate::sync::mutex::IrqMutex;

const CONTROL_QUEUE_DEPTH: usize = 8;
const RESPONSE_LINE_LEN: usize = 96;
const INFLIGHT_DEPTH: usize = 32;
const STATUS_POLL_MS: u32 = 100;
const BRIDGE_STATUS_POLL_MS: u32 = 1_000;
const SENDER_TICK_MS: u32 = 10;
const ABORT_FORCE_RESET_MS: u32 = 1_000;
const BANNER_TIMEOUT_MS: u32 = 2_000;
const ABORT_BANNER_TIMEOUT_MS: u32 = 2_000;
const ERROR_NO_BANNER: u16 = 9_001;
const ERROR_ABORT_NO_BANNER: u16 = 9_002;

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
enum ControlOp {
    Start = 1,
    Pause = 2,
    Resume = 3,
    Abort = 4,
    StartNoReset = 5,
}

impl ControlOp {
    fn from_raw(raw: usize) -> Option<Self> {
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

struct SenderCore {
    state_code: u8,
    machine_state_code: u8,
    loading: bool,
    next_send_line: usize,
    acked_lines: usize,
    inflight_line_idx: [u16; INFLIGHT_DEPTH],
    inflight_line_bytes: [u8; INFLIGHT_DEPTH],
    inflight_head: usize,
    inflight_tail: usize,
    inflight_len: usize,
    inflight_total_bytes: usize,
    poll_due_ms: u32,
    state_since_ms: u32,
    abort_since_ms: u32,
    abort_reset_sent: bool,
    hold_stable_samples: u8,
    error_count: u32,
    last_error_code: u16,
    last_response_len: usize,
    last_response: [u8; RESPONSE_LINE_LEN],
    response_buf: [u8; RESPONSE_LINE_LEN],
    response_len: usize,
    response_dropping: bool,
}

struct JobStore {
    loading: bool,
    job_lines: usize,
    arena_used: usize,
    line_offsets: [u16; MAX_JOB_LINES],
    line_lengths: [u8; MAX_JOB_LINES],
    arena: [u8; JOB_ARENA_BYTES],
}

impl SenderCore {
    const fn new() -> Self {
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

    fn clear_job(&mut self) {
        self.loading = false;
        self.next_send_line = 0;
        self.acked_lines = 0;
        self.inflight_head = 0;
        self.inflight_tail = 0;
        self.inflight_len = 0;
        self.inflight_total_bytes = 0;
    }

    fn reset_runtime(&mut self, now_ms: u32) {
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

    fn state(&self) -> SenderState {
        SenderState::from_code(self.state_code)
    }

    fn set_state(&mut self, state: SenderState) {
        self.state_code = state.code();
    }

    fn machine_state(&self) -> MachineState {
        MachineState::from_code(self.machine_state_code)
    }

    fn set_machine_state(&mut self, state: MachineState) {
        self.machine_state_code = state.code();
    }

    fn is_busy(&self) -> bool {
        matches!(
            self.state(),
            SenderState::AwaitBanner
                | SenderState::Streaming
                | SenderState::Hold
                | SenderState::Aborting
        )
    }

    fn push_inflight(&mut self, line_index: usize, bytes: usize) {
        self.inflight_line_idx[self.inflight_head] = line_index as u16;
        self.inflight_line_bytes[self.inflight_head] = bytes as u8;
        self.inflight_head = (self.inflight_head + 1) % INFLIGHT_DEPTH;
        self.inflight_len += 1;
        self.inflight_total_bytes += bytes;
    }

    fn pop_inflight(&mut self) -> Option<usize> {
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

    fn complete_all_sent_lines(&mut self, total_lines: usize, now_ms: u32) {
        self.acked_lines = total_lines;
        self.inflight_head = 0;
        self.inflight_tail = 0;
        self.inflight_len = 0;
        self.inflight_total_bytes = 0;
        self.set_state(SenderState::Completed);
        self.state_since_ms = now_ms;
    }

    fn can_queue_more(&self, next_line_len: usize) -> bool {
        self.inflight_len < INFLIGHT_DEPTH && self.inflight_total_bytes + next_line_len + 1 < 127
    }

    fn remember_response(&mut self, response: &[u8]) {
        let len = response.len().min(RESPONSE_LINE_LEN);
        self.last_response[..len].copy_from_slice(&response[..len]);
        self.last_response_len = len;
    }

    fn finish_line_if_ready(&mut self) -> Option<[u8; RESPONSE_LINE_LEN]> {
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
    const fn new() -> Self {
        Self {
            loading: false,
            job_lines: 0,
            arena_used: 0,
            line_offsets: [0; MAX_JOB_LINES],
            line_lengths: [0; MAX_JOB_LINES],
            arena: [0; JOB_ARENA_BYTES],
        }
    }

    fn clear(&mut self) {
        self.loading = false;
        self.job_lines = 0;
        self.arena_used = 0;
    }

    fn push_line(&mut self, bytes: &[u8]) -> Result<(), SenderCommandError> {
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

    fn copy_line(&self, line_index: usize, out: &mut [u8; MAX_GCODE_LINE_LEN]) -> Option<usize> {
        if line_index >= self.job_lines {
            return None;
        }

        let offset = self.line_offsets[line_index] as usize;
        let len = self.line_lengths[line_index] as usize;
        out[..len].copy_from_slice(&self.arena[offset..offset + len]);
        Some(len)
    }
}

static CONTROL_QUEUE: SyncMsgQueue<CONTROL_QUEUE_DEPTH> = SyncMsgQueue::new();
static CORE: IrqMutex<SenderCore> = IrqMutex::new(SenderCore::new());
static JOB: IrqMutex<JobStore> = IrqMutex::new(JobStore::new());
static RUNTIME_ONLINE: AtomicBool = AtomicBool::new(false);
static TRANSPORT: AtomicU8 = AtomicU8::new(SenderTransport::CncUart.code());
static BRIDGE_SEQ: AtomicU32 = AtomicU32::new(1);

pub fn begin_load() -> Result<(), SenderCommandError> {
    CORE.lock(|core| {
        if core.is_busy() {
            return Err(SenderCommandError::Busy);
        }
        core.clear_job();
        JOB.lock(|job| {
            job.clear();
            job.loading = true;
        });
        core.loading = true;
        if matches!(
            core.state(),
            SenderState::Disconnected | SenderState::Completed | SenderState::Faulted
        ) {
            core.set_state(SenderState::Idle);
        }
        Ok(())
    })
}

pub fn clear_job() -> Result<(), SenderCommandError> {
    CORE.lock(|core| {
        if core.is_busy() {
            return Err(SenderCommandError::Busy);
        }
        core.clear_job();
        JOB.lock(|job| job.clear());
        if core.state() != SenderState::Disconnected {
            core.set_state(SenderState::Idle);
        }
        Ok(())
    })
}

pub fn load_line(raw: &str) -> Result<LoadLineOutcome, SenderCommandError> {
    let mut normalized = [0u8; MAX_GCODE_LINE_LEN];
    let len = match cnc_gcode::preprocess_line(raw, &mut normalized) {
        Ok(len) => len,
        Err(PreprocessError::Empty) => return Ok(LoadLineOutcome::Ignored),
        Err(PreprocessError::TooLong) => return Err(SenderCommandError::LineTooLong),
    };

    CORE.lock(|core| {
        if !JOB.lock(|job| job.loading) {
            return Err(SenderCommandError::NotLoading);
        }
        JOB.lock(|job| {
            job.push_line(&normalized[..len])
                .map(|_| LoadLineOutcome::Stored)
        })
    })
}

pub fn end_load() -> Result<(), SenderCommandError> {
    CORE.lock(|core| {
        if !JOB.lock(|job| job.loading) {
            return Err(SenderCommandError::NotLoading);
        }
        JOB.lock(|job| job.loading = false);
        core.loading = false;
        if core.state() != SenderState::Disconnected {
            core.set_state(SenderState::Idle);
        }
        Ok(())
    })
}

pub fn set_transport(transport: SenderTransport) {
    TRANSPORT.store(transport.code(), Ordering::Release);
}

pub fn transport() -> SenderTransport {
    SenderTransport::from_code(TRANSPORT.load(Ordering::Acquire))
}

fn transport_ready() -> bool {
    match transport() {
        SenderTransport::CncUart => cnc_uart::is_ready(),
        SenderTransport::Bridge => uart::is_ready(),
    }
}

pub fn inject_response_line(raw: &str) -> Result<(), SenderCommandError> {
    let line = raw.trim();
    if line.is_empty() {
        return Ok(());
    }
    if line.len() > RESPONSE_LINE_LEN {
        return Err(SenderCommandError::LineTooLong);
    }

    let now_ms = kernel::now_ms();
    CORE.lock(|core| handle_response_line(core, line.as_bytes(), now_ms));
    Ok(())
}

fn start_with_op(op: ControlOp) -> Result<(), SenderCommandError> {
    if !RUNTIME_ONLINE.load(Ordering::Acquire) {
        return Err(SenderCommandError::SenderOffline);
    }
    if !transport_ready() {
        return Err(SenderCommandError::UartUnavailable);
    }

    CORE.lock(|core| {
        if JOB.lock(|job| job.loading) {
            return Err(SenderCommandError::Busy);
        }
        if JOB.lock(|job| job.job_lines) == 0 {
            return Err(SenderCommandError::NoJob);
        }
        if core.is_busy() {
            return Err(SenderCommandError::Busy);
        }
        Ok(())
    })?;

    CONTROL_QUEUE
        .send(op as usize)
        .map_err(|_| SenderCommandError::ControlQueueFull)
}

pub fn start() -> Result<(), SenderCommandError> {
    start_with_op(ControlOp::Start)
}

pub fn start_without_reset() -> Result<(), SenderCommandError> {
    start_with_op(ControlOp::StartNoReset)
}

pub fn pause() -> Result<(), SenderCommandError> {
    if !RUNTIME_ONLINE.load(Ordering::Acquire) {
        return Err(SenderCommandError::SenderOffline);
    }
    CORE.lock(|core| {
        if !matches!(core.state(), SenderState::Streaming) {
            return Err(SenderCommandError::Busy);
        }
        Ok(())
    })?;

    CONTROL_QUEUE
        .send(ControlOp::Pause as usize)
        .map_err(|_| SenderCommandError::ControlQueueFull)
}

pub fn resume() -> Result<(), SenderCommandError> {
    if !RUNTIME_ONLINE.load(Ordering::Acquire) {
        return Err(SenderCommandError::SenderOffline);
    }
    CORE.lock(|core| {
        if !matches!(core.state(), SenderState::Hold) {
            return Err(SenderCommandError::Busy);
        }
        Ok(())
    })?;

    CONTROL_QUEUE
        .send(ControlOp::Resume as usize)
        .map_err(|_| SenderCommandError::ControlQueueFull)
}

pub fn abort() -> Result<(), SenderCommandError> {
    if !RUNTIME_ONLINE.load(Ordering::Acquire) {
        return Err(SenderCommandError::SenderOffline);
    }
    CORE.lock(|core| {
        if !matches!(
            core.state(),
            SenderState::Streaming
                | SenderState::Hold
                | SenderState::AwaitBanner
                | SenderState::Faulted
        ) {
            return Err(SenderCommandError::Busy);
        }
        Ok(())
    })?;

    CONTROL_QUEUE
        .send(ControlOp::Abort as usize)
        .map_err(|_| SenderCommandError::ControlQueueFull)
}

pub fn snapshot() -> SenderSnapshot {
    CORE.lock(|core| {
        let (loading, job_lines) = JOB.lock(|job| (job.loading, job.job_lines));
        SenderSnapshot {
            state: core.state(),
            machine_state: core.machine_state(),
            loading,
            job_lines,
            sent_lines: core.next_send_line,
            acked_lines: core.acked_lines,
            inflight_bytes: core.inflight_total_bytes,
            inflight_lines: core.inflight_len,
            error_count: core.error_count,
            last_error_code: core.last_error_code,
            last_response_len: core.last_response_len,
            last_response: core.last_response,
        }
    })
}

pub fn status() -> SenderStatus {
    CORE.lock(|core| {
        let (loading, job_lines) = JOB.lock(|job| (job.loading, job.job_lines));
        SenderStatus {
            state: core.state(),
            machine_state: core.machine_state(),
            loading,
            job_lines,
            sent_lines: core.next_send_line,
            acked_lines: core.acked_lines,
            inflight_bytes: core.inflight_total_bytes,
            inflight_lines: core.inflight_len,
            error_count: core.error_count,
            last_error_code: core.last_error_code,
            last_response_len: core.last_response_len,
        }
    })
}

pub fn current_state() -> SenderState {
    CORE.lock(|core| core.state())
}

pub fn current_machine_state() -> MachineState {
    CORE.lock(|core| core.machine_state())
}

pub fn is_loading() -> bool {
    JOB.lock(|job| job.loading)
}

pub fn job_line_count() -> usize {
    JOB.lock(|job| job.job_lines)
}

pub fn sent_line_count() -> usize {
    CORE.lock(|core| core.next_send_line)
}

pub fn acked_line_count() -> usize {
    CORE.lock(|core| core.acked_lines)
}

pub fn inflight_byte_count() -> usize {
    CORE.lock(|core| core.inflight_total_bytes)
}

pub fn inflight_line_count() -> usize {
    CORE.lock(|core| core.inflight_len)
}

pub fn error_count() -> u32 {
    CORE.lock(|core| core.error_count)
}

pub fn last_error_code() -> u16 {
    CORE.lock(|core| core.last_error_code)
}

pub fn last_response_len() -> usize {
    CORE.lock(|core| core.last_response_len)
}

pub fn runtime_online() -> bool {
    RUNTIME_ONLINE.load(Ordering::Acquire)
}

pub fn sender_task(_arg: usize) -> ! {
    RUNTIME_ONLINE.store(true, Ordering::Release);
    let _ = kernel::register_current_heartbeat(1_000);

    loop {
        let now_ms = kernel::now_ms();
        let mut did_work = false;

        while let Some(op_raw) = CONTROL_QUEUE.recv() {
            let Some(op) = ControlOp::from_raw(op_raw) else {
                continue;
            };
            did_work |= handle_control_op(op, now_ms);
        }

        if transport() == SenderTransport::CncUart {
            did_work |= drain_rx(now_ms);
        }
        did_work |= maybe_poll_status(now_ms);
        did_work |= maybe_stream_lines(now_ms);
        did_work |= maybe_finalize_abort(now_ms);
        did_work |= maybe_handle_timeouts(now_ms);

        if !did_work {
            if transport() == SenderTransport::CncUart {
                let _ = cnc_uart::wait_for_rx(Some(SENDER_TICK_MS));
                cnc_uart::clear_rx_event();
                kernel::sleep_ms(1);
            } else {
                kernel::sleep_ms(SENDER_TICK_MS);
            }
        }

        let _ = kernel::task_heartbeat();
    }
}

fn handle_control_op(op: ControlOp, now_ms: u32) -> bool {
    CORE.lock(|core| match op {
        ControlOp::Start => {
            let (loading, job_lines) = JOB.lock(|job| (job.loading, job.job_lines));
            if !transport_ready() || job_lines == 0 || loading {
                return false;
            }
            core.reset_runtime(now_ms);
            core.set_state(SenderState::AwaitBanner);
            core.state_since_ms = now_ms;
            send_realtime(0x18);
            true
        }
        ControlOp::StartNoReset => {
            let (loading, job_lines) = JOB.lock(|job| (job.loading, job.job_lines));
            if !transport_ready() || job_lines == 0 || loading {
                return false;
            }
            core.reset_runtime(now_ms);
            core.set_state(SenderState::Streaming);
            core.state_since_ms = now_ms;
            core.poll_due_ms = now_ms;
            true
        }
        ControlOp::Pause => {
            if !matches!(core.state(), SenderState::Streaming) {
                return false;
            }
            send_realtime(b'!');
            core.set_state(SenderState::Hold);
            core.state_since_ms = now_ms;
            true
        }
        ControlOp::Resume => {
            if !matches!(core.state(), SenderState::Hold) {
                return false;
            }
            send_realtime(b'~');
            core.set_state(SenderState::Streaming);
            core.state_since_ms = now_ms;
            true
        }
        ControlOp::Abort => {
            if core.state() == SenderState::AwaitBanner {
                core.reset_runtime(now_ms);
                core.set_state(SenderState::Idle);
                core.state_since_ms = now_ms;
                return true;
            }
            if !matches!(
                core.state(),
                SenderState::Streaming | SenderState::Hold | SenderState::Faulted
            ) {
                return false;
            }
            send_realtime(b'!');
            core.set_state(SenderState::Aborting);
            core.state_since_ms = now_ms;
            core.abort_since_ms = now_ms;
            core.abort_reset_sent = false;
            core.hold_stable_samples = 0;
            true
        }
    })
}

fn drain_rx(now_ms: u32) -> bool {
    let mut any = false;
    while let Some(byte) = cnc_uart::read_byte() {
        any = true;
        CORE.lock(|core| match byte {
            b'\r' => {}
            b'\n' => {
                if core.response_dropping {
                    core.response_dropping = false;
                    core.response_len = 0;
                    return;
                }

                let Some(line) = core.finish_line_if_ready() else {
                    return;
                };
                let len = line
                    .iter()
                    .position(|&b| b == 0)
                    .unwrap_or(RESPONSE_LINE_LEN);
                handle_response_line(core, &line[..len], now_ms);
            }
            _ => {
                if core.response_dropping {
                    return;
                }

                if core.response_len < RESPONSE_LINE_LEN {
                    core.response_buf[core.response_len] = byte;
                    core.response_len += 1;
                } else {
                    core.response_len = 0;
                    core.response_dropping = true;
                }
            }
        });
    }
    any
}

fn handle_response_line(core: &mut SenderCore, line: &[u8], now_ms: u32) {
    if line.is_empty() {
        return;
    }

    core.remember_response(line);

    let Ok(text) = str::from_utf8(line) else {
        return;
    };

    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }

    if trimmed.len() >= 4 && trimmed[..4].eq_ignore_ascii_case("grbl") {
        core.set_machine_state(MachineState::Idle);
        core.set_state(if JOB.lock(|job| job.job_lines) == 0 {
            SenderState::Idle
        } else {
            SenderState::Streaming
        });
        core.state_since_ms = now_ms;
        core.poll_due_ms = now_ms;
        core.abort_reset_sent = false;
        core.hold_stable_samples = 0;
        return;
    }

    if let Some(state) = parse_machine_state(trimmed) {
        core.set_machine_state(state);
        if matches!(core.state(), SenderState::Aborting) {
            if matches!(state, MachineState::Hold | MachineState::Queue) {
                core.hold_stable_samples = core.hold_stable_samples.saturating_add(1);
            } else {
                core.hold_stable_samples = 0;
            }
        }
        let total_lines = JOB.lock(|job| job.job_lines);
        if matches!(core.state(), SenderState::Streaming)
            && core.next_send_line >= total_lines
            && matches!(state, MachineState::Idle | MachineState::Check)
        {
            if core.inflight_len == 0 {
                core.set_state(SenderState::Completed);
                core.state_since_ms = now_ms;
            } else if transport() == SenderTransport::Bridge {
                // In bridge mode the PC bridge may intentionally suppress the
                // tail "ok"/program-end lines after motion completes. A terminal
                // GRBL Idle/Check state is therefore authoritative once every
                // job line has already been emitted.
                core.complete_all_sent_lines(total_lines, now_ms);
            }
        }
        return;
    }

    if trimmed.eq_ignore_ascii_case("[MSG:Pgm End]") {
        let total_lines = JOB.lock(|job| job.job_lines);
        if core.next_send_line >= total_lines {
            core.complete_all_sent_lines(total_lines, now_ms);
        } else {
            let _ = core.pop_inflight();
        }
        return;
    }

    if trimmed.eq_ignore_ascii_case("ok") {
        let _ = core.pop_inflight();
        if matches!(core.state(), SenderState::Completed | SenderState::Faulted) {
            return;
        }
        if core.next_send_line >= JOB.lock(|job| job.job_lines) && core.inflight_len == 0 {
            core.set_state(
                if matches!(
                    core.machine_state(),
                    MachineState::Idle | MachineState::Check
                ) {
                    SenderState::Completed
                } else {
                    SenderState::Streaming
                },
            );
            core.state_since_ms = now_ms;
        }
        return;
    }

    if let Some(code) = parse_error_code(trimmed) {
        let _ = core.pop_inflight();
        core.error_count = core.error_count.saturating_add(1);
        core.last_error_code = code;
        core.set_state(SenderState::Faulted);
        core.state_since_ms = now_ms;
    }
}

fn maybe_poll_status(now_ms: u32) -> bool {
    CORE.lock(|core| {
        if !matches!(
            core.state(),
            SenderState::AwaitBanner
                | SenderState::Streaming
                | SenderState::Hold
                | SenderState::Aborting
        ) {
            return false;
        }
        let poll_ms = match transport() {
            SenderTransport::CncUart => STATUS_POLL_MS,
            SenderTransport::Bridge => BRIDGE_STATUS_POLL_MS,
        };
        if now_ms.wrapping_sub(core.poll_due_ms) < poll_ms {
            return false;
        }

        core.poll_due_ms = now_ms;
        send_realtime(b'?');
        true
    })
}

fn maybe_stream_lines(now_ms: u32) -> bool {
    CORE.lock(|core| {
        if !matches!(core.state(), SenderState::Streaming) {
            return false;
        }

        let mut did_work = false;
        let total_lines = JOB.lock(|job| job.job_lines);
        let mut line_buf = [0u8; MAX_GCODE_LINE_LEN];
        while core.next_send_line < total_lines {
            let Some(line_len) = JOB.lock(|job| job.copy_line(core.next_send_line, &mut line_buf))
            else {
                core.error_count = core.error_count.saturating_add(1);
                core.set_state(SenderState::Faulted);
                break;
            };
            if !core.can_queue_more(line_len) {
                break;
            }

            if send_line(&line_buf[..line_len]) {
                core.push_inflight(core.next_send_line, line_len + 1);
                core.next_send_line += 1;
                core.poll_due_ms = now_ms;
                did_work = true;
            } else {
                core.error_count = core.error_count.saturating_add(1);
                core.set_state(SenderState::Faulted);
                break;
            }
        }

        if core.next_send_line >= total_lines
            && core.inflight_len == 0
            && matches!(
                core.machine_state(),
                MachineState::Idle | MachineState::Check
            )
        {
            core.set_state(SenderState::Completed);
            core.state_since_ms = now_ms;
        }

        did_work
    })
}

fn maybe_finalize_abort(now_ms: u32) -> bool {
    CORE.lock(|core| {
        if core.state() != SenderState::Aborting {
            return false;
        }

        if !core.abort_reset_sent {
            let stable = core.hold_stable_samples >= 2;
            let timeout = now_ms.wrapping_sub(core.abort_since_ms) >= ABORT_FORCE_RESET_MS;
            if stable || timeout {
                send_realtime(0x18);
                core.abort_reset_sent = true;
                core.hold_stable_samples = 0;
                core.state_since_ms = now_ms;
                return true;
            }
        }

        false
    })
}

fn maybe_handle_timeouts(now_ms: u32) -> bool {
    CORE.lock(|core| match core.state() {
        SenderState::AwaitBanner
            if now_ms.wrapping_sub(core.state_since_ms) >= BANNER_TIMEOUT_MS =>
        {
            core.error_count = core.error_count.saturating_add(1);
            core.last_error_code = ERROR_NO_BANNER;
            core.set_state(SenderState::Faulted);
            core.state_since_ms = now_ms;
            true
        }
        SenderState::Aborting
            if core.abort_reset_sent
                && now_ms.wrapping_sub(core.state_since_ms) >= ABORT_BANNER_TIMEOUT_MS =>
        {
            core.error_count = core.error_count.saturating_add(1);
            core.last_error_code = ERROR_ABORT_NO_BANNER;
            core.set_state(SenderState::Faulted);
            core.state_since_ms = now_ms;
            true
        }
        _ => false,
    })
}

fn parse_machine_state(line: &str) -> Option<MachineState> {
    if !(line.starts_with('<') && line.ends_with('>')) {
        return None;
    }

    let body = &line[1..line.len() - 1];
    let name = body.split(['|', ':']).next().unwrap_or("");
    match name {
        "Idle" => Some(MachineState::Idle),
        "Run" => Some(MachineState::Run),
        "Hold" => Some(MachineState::Hold),
        "Queue" => Some(MachineState::Queue),
        "Alarm" => Some(MachineState::Alarm),
        "Check" => Some(MachineState::Check),
        "Door" => Some(MachineState::Door),
        "Home" => Some(MachineState::Home),
        "Sleep" => Some(MachineState::Sleep),
        _ => Some(MachineState::Unknown),
    }
}

fn parse_error_code(line: &str) -> Option<u16> {
    let digits = line.strip_prefix("error:")?;
    digits.parse::<u16>().ok()
}

fn send_line(line: &[u8]) -> bool {
    match transport() {
        SenderTransport::CncUart => {
            let written = cnc_uart::enqueue_tx_bytes(line);
            if written != line.len() {
                return false;
            }
            if cnc_uart::enqueue_tx_bytes(b"\r") != 1 {
                return false;
            }
            let _ = cnc_uart::drain_tx();
            true
        }
        SenderTransport::Bridge => emit_bridge_line(line),
    }
}

fn send_realtime(byte: u8) {
    match transport() {
        SenderTransport::CncUart => {
            let _ = cnc_uart::enqueue_tx_bytes(&[byte]);
            let _ = cnc_uart::drain_tx();
        }
        SenderTransport::Bridge => emit_bridge_realtime(byte),
    }
}

fn emit_bridge_line(line: &[u8]) -> bool {
    let Ok(text) = str::from_utf8(line) else {
        return false;
    };
    let seq = BRIDGE_SEQ.fetch_add(1, Ordering::Relaxed);
    log::with_logger(|tx| {
        let _ = writeln!(tx, "CNCOUT LINE {} {}", seq, text);
    })
    .is_some()
}

fn emit_bridge_realtime(byte: u8) {
    let seq = BRIDGE_SEQ.fetch_add(1, Ordering::Relaxed);
    let hex = b"0123456789ABCDEF";
    let hi = hex[(byte >> 4) as usize] as char;
    let lo = hex[(byte & 0x0F) as usize] as char;
    let _ = log::with_logger(|tx| {
        let _ = writeln!(tx, "CNCOUT RT {} {}{}", seq, hi, lo);
    });
}
