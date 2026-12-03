#![forbid(unsafe_code)]

use crate::cnc_gcode::{self, MAX_GCODE_LINE_LEN, PreprocessError};
use crate::cnc_state::{
    ControlOp, JobStore, LoadLineOutcome, MachineState, RESPONSE_LINE_LEN, SenderCommandError,
    SenderCore, SenderSnapshot, SenderState, SenderTransport,
};

pub(crate) const SENDER_TICK_MS: u32 = 10;
const STATUS_POLL_MS: u32 = 100;
const BRIDGE_STATUS_POLL_MS: u32 = 1_000;
const ABORT_FORCE_RESET_MS: u32 = 1_000;
const BANNER_TIMEOUT_MS: u32 = 2_000;
const ABORT_BANNER_TIMEOUT_MS: u32 = 2_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SendError {
    WouldBlock,
    Unavailable,
}

// Protected implementations commit an entire record or return an error, and
// never retain borrowed bytes. The legacy adapter has a separate I/O boundary.
pub(crate) trait SenderIo {
    fn ready(&self, transport: SenderTransport) -> bool;
    fn line(
        &mut self,
        transport: SenderTransport,
        sequence: u32,
        line: &[u8],
    ) -> Result<(), SendError>;
    fn realtime(
        &mut self,
        transport: SenderTransport,
        sequence: u32,
        byte: u8,
    ) -> Result<(), SendError>;
}

// A borrowed view lets the legacy adapter and the arena owner share exactly
// one business implementation without moving JOB or business callbacks to SVC.
pub(crate) struct Engine<'a> {
    pub core: &'a mut SenderCore,
    pub job: &'a mut JobStore,
    pub online: bool,
    pub transport: SenderTransport,
    pub sequence: &'a mut u32,
}

impl crate::cnc_state::SenderPrivate {
    pub(crate) fn engine(&mut self) -> Engine<'_> {
        Engine {
            core: &mut self.core,
            job: &mut self.job,
            online: self.runtime_online,
            transport: SenderTransport::from_code(self.transport_code),
            sequence: &mut self.bridge_sequence,
        }
    }
}

impl Engine<'_> {
    pub fn begin_load(&mut self) -> Result<(), SenderCommandError> {
        if self.core.is_busy() {
            return Err(SenderCommandError::Busy);
        }
        self.core.clear_job();
        self.job.clear();
        self.job.loading = true;
        self.core.loading = true;
        if matches!(
            self.core.state(),
            SenderState::Disconnected | SenderState::Completed | SenderState::Faulted
        ) {
            self.core.set_state(SenderState::Idle);
        }
        Ok(())
    }

    pub fn clear_job(&mut self) -> Result<(), SenderCommandError> {
        if self.core.is_busy() {
            return Err(SenderCommandError::Busy);
        }
        self.core.clear_job();
        self.job.clear();
        if self.core.state() != SenderState::Disconnected {
            self.core.set_state(SenderState::Idle);
        }
        Ok(())
    }

    pub fn load_line(&mut self, raw: &str) -> Result<LoadLineOutcome, SenderCommandError> {
        let mut normalized = [0; MAX_GCODE_LINE_LEN];
        let len = match cnc_gcode::preprocess_line(raw, &mut normalized) {
            Ok(len) => len,
            Err(PreprocessError::Empty) => return Ok(LoadLineOutcome::Ignored),
            Err(PreprocessError::TooLong) => return Err(SenderCommandError::LineTooLong),
        };
        if !self.job.loading {
            return Err(SenderCommandError::NotLoading);
        }
        self.job.push_line(&normalized[..len])?;
        Ok(LoadLineOutcome::Stored)
    }

    pub fn end_load(&mut self) -> Result<(), SenderCommandError> {
        if !self.job.loading {
            return Err(SenderCommandError::NotLoading);
        }
        self.job.loading = false;
        self.core.loading = false;
        if self.core.state() != SenderState::Disconnected {
            self.core.set_state(SenderState::Idle);
        }
        Ok(())
    }

    pub fn validate_control(&self, op: ControlOp, ready: bool) -> Result<(), SenderCommandError> {
        if !self.online {
            return Err(SenderCommandError::SenderOffline);
        }
        let valid = match op {
            ControlOp::Start | ControlOp::StartNoReset => {
                if !ready {
                    return Err(SenderCommandError::UartUnavailable);
                }
                if self.job.loading {
                    return Err(SenderCommandError::Busy);
                }
                if self.job.job_lines == 0 {
                    return Err(SenderCommandError::NoJob);
                }
                !self.core.is_busy()
            }
            ControlOp::Pause => self.core.state() == SenderState::Streaming,
            ControlOp::Resume => self.core.state() == SenderState::Hold,
            ControlOp::Abort => matches!(
                self.core.state(),
                SenderState::Streaming
                    | SenderState::Hold
                    | SenderState::AwaitBanner
                    | SenderState::Faulted
            ),
        };
        if valid {
            Ok(())
        } else {
            Err(SenderCommandError::Busy)
        }
    }

    fn sequence_for_output(&self) -> Result<u32, SendError> {
        match self.transport {
            SenderTransport::CncUart => Ok(0),
            SenderTransport::Bridge => self.sequence.checked_add(1).ok_or(SendError::Unavailable),
        }
    }
    fn committed(&mut self, sequence: u32) {
        if self.transport == SenderTransport::Bridge {
            *self.sequence = sequence;
        }
    }
    fn realtime(&mut self, io: &mut impl SenderIo, byte: u8) -> Result<(), SendError> {
        let sequence = self.sequence_for_output()?;
        io.realtime(self.transport, sequence, byte)?;
        self.committed(sequence);
        Ok(())
    }

    pub fn control(
        &mut self,
        op: ControlOp,
        now: u32,
        io: &mut impl SenderIo,
    ) -> Result<(), SenderCommandError> {
        self.validate_control(op, io.ready(self.transport))?;
        let realtime = match op {
            ControlOp::Start => Some(0x18),
            ControlOp::Pause => Some(b'!'),
            ControlOp::Resume => Some(b'~'),
            ControlOp::Abort if self.core.state() != SenderState::AwaitBanner => Some(b'!'),
            _ => None,
        };
        if let Some(byte) = realtime {
            self.realtime(io, byte).map_err(|e| match e {
                SendError::WouldBlock => SenderCommandError::OutputBackpressure,
                SendError::Unavailable => SenderCommandError::UartUnavailable,
            })?;
        }
        let core = &mut self.core;
        match op {
            ControlOp::Start | ControlOp::StartNoReset => {
                core.reset_runtime(now);
                core.set_state(if op == ControlOp::Start {
                    SenderState::AwaitBanner
                } else {
                    SenderState::Streaming
                });
            }
            ControlOp::Pause => core.set_state(SenderState::Hold),
            ControlOp::Resume => core.set_state(SenderState::Streaming),
            ControlOp::Abort if core.state() == SenderState::AwaitBanner => {
                core.reset_runtime(now);
                core.set_state(SenderState::Idle);
            }
            ControlOp::Abort => {
                core.set_state(SenderState::Aborting);
                core.abort_since_ms = now;
                core.abort_reset_sent = false;
                core.hold_stable_samples = 0;
            }
        }
        core.state_since_ms = now;
        Ok(())
    }

    pub fn snapshot(&self) -> SenderSnapshot {
        let core = &self.core;
        SenderSnapshot {
            state: core.state(),
            machine_state: core.machine_state(),
            loading: self.job.loading,
            job_lines: self.job.job_lines,
            sent_lines: core.next_send_line,
            acked_lines: core.acked_lines,
            inflight_bytes: core.inflight_total_bytes,
            inflight_lines: core.inflight_len,
            error_count: core.error_count,
            last_error_code: core.last_error_code,
            last_response_len: core.last_response_len,
            last_response: core.last_response,
        }
    }

    pub fn inject_response(&mut self, raw: &str, now: u32) -> Result<(), SenderCommandError> {
        let line = raw.trim();
        if line.len() > RESPONSE_LINE_LEN {
            return Err(SenderCommandError::LineTooLong);
        }
        self.response(line.as_bytes(), now);
        Ok(())
    }

    pub fn receive_byte(&mut self, byte: u8, now: u32) {
        let core = &mut self.core;
        match byte {
            b'\r' => {}
            b'\n' => {
                if core.response_dropping {
                    core.response_dropping = false;
                    core.response_len = 0;
                } else {
                    let len = core.response_len;
                    if let Some(line) = core.finish_line_if_ready() {
                        self.response(&line[..len], now);
                    }
                }
            }
            _ if core.response_dropping => {}
            _ if core.response_len < RESPONSE_LINE_LEN => {
                core.response_buf[core.response_len] = byte;
                core.response_len += 1;
            }
            _ => {
                core.response_len = 0;
                core.response_dropping = true;
            }
        }
    }

    fn response(&mut self, line: &[u8], now: u32) {
        if line.is_empty() {
            return;
        }
        let core = &mut self.core;
        core.remember_response(line);
        let Ok(text) = core::str::from_utf8(line) else {
            return;
        };
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let total = self.job.job_lines;
        if text
            .as_bytes()
            .get(..4)
            .is_some_and(|s| s.eq_ignore_ascii_case(b"grbl"))
        {
            let requested = core.state() == SenderState::AwaitBanner;
            core.reset_runtime(now);
            core.set_machine_state(MachineState::Idle);
            core.set_state(if requested && total != 0 {
                SenderState::Streaming
            } else {
                SenderState::Idle
            });
            core.state_since_ms = now;
            core.poll_due_ms = now;
            core.abort_reset_sent = false;
            core.hold_stable_samples = 0;
        } else if let Some(state) = parse_machine_state(text) {
            core.set_machine_state(state);
            if core.state() == SenderState::Aborting {
                core.hold_stable_samples =
                    if matches!(state, MachineState::Hold | MachineState::Queue) {
                        core.hold_stable_samples.saturating_add(1)
                    } else {
                        0
                    };
            }
            if core.state() == SenderState::Streaming
                && core.next_send_line >= total
                && matches!(state, MachineState::Idle | MachineState::Check)
            {
                if core.inflight_len == 0 {
                    core.set_state(SenderState::Completed);
                    core.state_since_ms = now;
                } else if self.transport == SenderTransport::Bridge {
                    core.complete_all_sent_lines(total, now);
                }
            }
        } else if text.eq_ignore_ascii_case("[MSG:Pgm End]") {
            if core.next_send_line >= total {
                core.complete_all_sent_lines(total, now);
            } else {
                let _ = core.pop_inflight();
            }
        } else if text.eq_ignore_ascii_case("ok") {
            let _ = core.pop_inflight();
            if matches!(core.state(), SenderState::Completed | SenderState::Faulted) {
                return;
            }
            if core.next_send_line >= total && core.inflight_len == 0 {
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
                core.state_since_ms = now;
            }
        } else if let Some(code) = text
            .strip_prefix("error:")
            .and_then(|digits| digits.parse::<u16>().ok())
        {
            let _ = core.pop_inflight();
            core.error_count = core.error_count.saturating_add(1);
            core.last_error_code = code;
            core.set_state(SenderState::Faulted);
            core.state_since_ms = now;
        }
    }

    pub fn poll_status(&mut self, now: u32, io: &mut impl SenderIo) -> bool {
        if !self.core.is_busy() {
            return false;
        }
        let period = if self.transport == SenderTransport::Bridge {
            BRIDGE_STATUS_POLL_MS
        } else {
            STATUS_POLL_MS
        };
        if now.wrapping_sub(self.core.poll_due_ms) < period || self.realtime(io, b'?').is_err() {
            return false;
        }
        self.core.poll_due_ms = now;
        true
    }

    pub fn stream_lines(&mut self, now: u32, io: &mut impl SenderIo) -> bool {
        if self.core.state() != SenderState::Streaming {
            return false;
        }
        let mut did_work = false;
        let total = self.job.job_lines;
        let mut line = [0; MAX_GCODE_LINE_LEN];
        while self.core.next_send_line < total {
            let Some(len) = self.job.copy_line(self.core.next_send_line, &mut line) else {
                self.fault(None, now);
                break;
            };
            if !self.core.can_queue_more(len) {
                break;
            }
            let result = self.sequence_for_output().and_then(|sequence| {
                io.line(self.transport, sequence, &line[..len])?;
                self.committed(sequence);
                Ok(())
            });
            match result {
                Ok(()) => {
                    self.core.push_inflight(self.core.next_send_line, len + 1);
                    self.core.next_send_line += 1;
                    self.core.poll_due_ms = now;
                    did_work = true;
                }
                Err(SendError::WouldBlock) => break,
                Err(SendError::Unavailable) => {
                    self.fault(None, now);
                    break;
                }
            }
        }
        if self.core.next_send_line >= total
            && self.core.inflight_len == 0
            && matches!(
                self.core.machine_state(),
                MachineState::Idle | MachineState::Check
            )
        {
            self.core.set_state(SenderState::Completed);
            self.core.state_since_ms = now;
        }
        did_work
    }

    pub fn finalize_abort(&mut self, now: u32, io: &mut impl SenderIo) -> bool {
        if self.core.state() != SenderState::Aborting || self.core.abort_reset_sent {
            return false;
        }
        if self.core.hold_stable_samples < 2
            && now.wrapping_sub(self.core.abort_since_ms) < ABORT_FORCE_RESET_MS
        {
            return false;
        }
        if self.realtime(io, 0x18).is_err() {
            return false;
        }
        self.core.abort_reset_sent = true;
        self.core.hold_stable_samples = 0;
        self.core.state_since_ms = now;
        true
    }

    fn fault(&mut self, code: Option<u16>, now: u32) {
        self.core.error_count = self.core.error_count.saturating_add(1);
        if let Some(code) = code {
            self.core.last_error_code = code;
        }
        self.core.set_state(SenderState::Faulted);
        self.core.state_since_ms = now;
    }
    pub fn handle_timeouts(&mut self, now: u32) -> bool {
        let code = match self.core.state() {
            SenderState::AwaitBanner
                if now.wrapping_sub(self.core.state_since_ms) >= BANNER_TIMEOUT_MS =>
            {
                9001
            }
            SenderState::Aborting
                if self.core.abort_reset_sent
                    && now.wrapping_sub(self.core.state_since_ms) >= ABORT_BANNER_TIMEOUT_MS =>
            {
                9002
            }
            _ => return false,
        };
        self.fault(Some(code), now);
        true
    }
}

fn parse_machine_state(line: &str) -> Option<MachineState> {
    if !(line.starts_with('<') && line.ends_with('>')) {
        return None;
    }
    Some(
        match line[1..line.len() - 1]
            .split(['|', ':'])
            .next()
            .unwrap_or("")
        {
            "Idle" => MachineState::Idle,
            "Run" => MachineState::Run,
            "Hold" => MachineState::Hold,
            "Queue" => MachineState::Queue,
            "Alarm" => MachineState::Alarm,
            "Check" => MachineState::Check,
            "Door" => MachineState::Door,
            "Home" => MachineState::Home,
            "Sleep" => MachineState::Sleep,
            _ => MachineState::Unknown,
        },
    )
}
