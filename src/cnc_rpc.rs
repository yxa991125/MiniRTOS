#![forbid(unsafe_code)]

use crate::app_protocol::{CncCommand, CncLinkCommand};
use crate::cnc_engine::SenderIo;
use crate::cnc_state::{
    ControlOp, LoadLineOutcome, MachineState, SenderCommandError, SenderPrivate, SenderSnapshot,
    SenderState, SenderTransport,
};

pub(crate) const PAYLOAD_BYTES: usize = 192;
pub(crate) const SNAPSHOT_BYTES: usize = 140;
const VERSION: u16 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Request<'a> {
    BeginLoad,
    Clear,
    LoadLine(&'a str),
    EndLoad,
    Start,
    StartNoReset,
    Pause,
    Resume,
    Abort,
    SetTransport(SenderTransport),
    InjectResponse(&'a str),
    Snapshot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct InvalidEncoding;

impl<'a> Request<'a> {
    pub fn from_command(command: CncCommand<'a>) -> Self {
        match command {
            CncCommand::Clear => Self::Clear,
            CncCommand::Link(CncLinkCommand::Uart) => Self::SetTransport(SenderTransport::CncUart),
            CncCommand::Link(CncLinkCommand::Bridge) => Self::SetTransport(SenderTransport::Bridge),
            CncCommand::Link(CncLinkCommand::Stat) | CncCommand::Stat => Self::Snapshot,
            CncCommand::Rx(line) => Self::InjectResponse(line),
            CncCommand::LoadBegin => Self::BeginLoad,
            CncCommand::LoadLine(line) => Self::LoadLine(line),
            CncCommand::LoadEnd => Self::EndLoad,
            CncCommand::Start => Self::Start,
            CncCommand::StartNoReset => Self::StartNoReset,
            CncCommand::Pause => Self::Pause,
            CncCommand::Resume => Self::Resume,
            CncCommand::Abort => Self::Abort,
        }
    }
    pub fn encode(self, out: &mut [u8; PAYLOAD_BYTES]) -> Result<(u32, usize), InvalidEncoding> {
        let (opcode, bytes) = match self {
            Self::BeginLoad => (1, &b""[..]),
            Self::Clear => (2, &b""[..]),
            Self::LoadLine(raw) => (3, raw.as_bytes()),
            Self::EndLoad => (4, &b""[..]),
            Self::Start => (5, &b""[..]),
            Self::StartNoReset => (6, &b""[..]),
            Self::Pause => (7, &b""[..]),
            Self::Resume => (8, &b""[..]),
            Self::Abort => (9, &b""[..]),
            Self::SetTransport(t) => {
                out[0] = t.code();
                return Ok((10, 1));
            }
            Self::InjectResponse(raw) => (11, raw.as_bytes()),
            Self::Snapshot => (12, &b""[..]),
        };
        if bytes.len() > out.len() {
            return Err(InvalidEncoding);
        }
        out[..bytes.len()].copy_from_slice(bytes);
        Ok((opcode, bytes.len()))
    }
    pub fn decode(opcode: u32, bytes: &'a [u8]) -> Result<Self, InvalidEncoding> {
        if bytes.len() > PAYLOAD_BYTES {
            return Err(InvalidEncoding);
        }
        Ok(match opcode {
            3 => Self::LoadLine(core::str::from_utf8(bytes).map_err(|_| InvalidEncoding)?),
            11 => Self::InjectResponse(core::str::from_utf8(bytes).map_err(|_| InvalidEncoding)?),
            10 => Self::SetTransport(match bytes {
                [0] => SenderTransport::CncUart,
                [1] => SenderTransport::Bridge,
                _ => return Err(InvalidEncoding),
            }),
            _ if !bytes.is_empty() => return Err(InvalidEncoding),
            1 => Self::BeginLoad,
            2 => Self::Clear,
            4 => Self::EndLoad,
            5 => Self::Start,
            6 => Self::StartNoReset,
            7 => Self::Pause,
            8 => Self::Resume,
            9 => Self::Abort,
            12 => Self::Snapshot,
            _ => return Err(InvalidEncoding),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Snapshot {
    pub sender: SenderSnapshot,
    pub runtime_online: bool,
    pub transport: SenderTransport,
    pub link_ready: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rejection {
    InvalidRequest,
    Command(SenderCommandError),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Response {
    Unit,
    Load(LoadLineOutcome),
    Snapshot(Snapshot),
    Rejected(Rejection),
}

fn error_code(error: SenderCommandError) -> u8 {
    match error {
        SenderCommandError::Busy => 1,
        SenderCommandError::NotLoading => 2,
        SenderCommandError::NoJob => 3,
        SenderCommandError::SenderOffline => 4,
        SenderCommandError::UartUnavailable => 5,
        SenderCommandError::ControlQueueFull => 6,
        SenderCommandError::JobFull => 7,
        SenderCommandError::JobArenaFull => 8,
        SenderCommandError::LineTooLong => 9,
        SenderCommandError::OutputBackpressure => 10,
    }
}
fn decode_error(code: u8) -> Result<SenderCommandError, InvalidEncoding> {
    Ok(match code {
        1 => SenderCommandError::Busy,
        2 => SenderCommandError::NotLoading,
        3 => SenderCommandError::NoJob,
        4 => SenderCommandError::SenderOffline,
        5 => SenderCommandError::UartUnavailable,
        6 => SenderCommandError::ControlQueueFull,
        7 => SenderCommandError::JobFull,
        8 => SenderCommandError::JobArenaFull,
        9 => SenderCommandError::LineTooLong,
        10 => SenderCommandError::OutputBackpressure,
        _ => return Err(InvalidEncoding),
    })
}
fn put32(out: &mut [u8], offset: usize, value: u32) {
    out[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}
fn get32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}
impl Response {
    pub fn encode(self, out: &mut [u8; PAYLOAD_BYTES]) -> usize {
        out.fill(0);
        out[..2].copy_from_slice(&VERSION.to_le_bytes());
        match self {
            Self::Unit => 8,
            Self::Load(outcome) => {
                out[2] = 1;
                put32(
                    out,
                    4,
                    if outcome == LoadLineOutcome::Stored {
                        0
                    } else {
                        1
                    },
                );
                8
            }
            Self::Rejected(error) => {
                out[2] = 3;
                out[3] = match error {
                    Rejection::InvalidRequest => 255,
                    Rejection::Command(e) => error_code(e),
                };
                8
            }
            Self::Snapshot(snapshot) => {
                out[2] = 2;
                put32(out, 4, 132);
                let s = snapshot.sender;
                out[8] = s.state.code();
                out[9] = s.machine_state.code();
                out[10] = s.loading as u8;
                out[11] = snapshot.runtime_online as u8;
                out[12] = snapshot.transport.code();
                out[13] = snapshot.link_ready as u8;
                out[14..16].copy_from_slice(&(s.last_response_len as u16).to_le_bytes());
                for (offset, value) in [
                    (16, s.job_lines),
                    (20, s.sent_lines),
                    (24, s.acked_lines),
                    (28, s.inflight_bytes),
                    (32, s.inflight_lines),
                ] {
                    put32(out, offset, value as u32);
                }
                put32(out, 36, s.error_count);
                out[40..42].copy_from_slice(&s.last_error_code.to_le_bytes());
                out[44..44 + s.last_response_len].copy_from_slice(s.last_response_bytes());
                SNAPSHOT_BYTES
            }
        }
    }
    pub fn decode(bytes: &[u8]) -> Result<Self, InvalidEncoding> {
        if bytes.len() < 8 || u16::from_le_bytes(bytes[..2].try_into().unwrap()) != VERSION {
            return Err(InvalidEncoding);
        }
        let value = get32(bytes, 4);
        if bytes[2] != 3 && bytes[3] != 0 {
            return Err(InvalidEncoding);
        }
        Ok(match bytes[2] {
            0 if bytes.len() == 8 && value == 0 => Self::Unit,
            1 if bytes.len() == 8 && value <= 1 => Self::Load(if value == 0 {
                LoadLineOutcome::Stored
            } else {
                LoadLineOutcome::Ignored
            }),
            3 if bytes.len() == 8 && value == 0 => Self::Rejected(if bytes[3] == 255 {
                Rejection::InvalidRequest
            } else {
                Rejection::Command(decode_error(bytes[3])?)
            }),
            2 if bytes.len() == SNAPSHOT_BYTES && value == 132 => {
                if bytes[8] > 7
                    || bytes[9] > 9
                    || bytes[10] > 1
                    || bytes[11] > 1
                    || bytes[12] > 1
                    || bytes[13] > 1
                    || bytes[42..44] != [0, 0]
                {
                    return Err(InvalidEncoding);
                }
                let len = u16::from_le_bytes(bytes[14..16].try_into().unwrap()) as usize;
                if len > 96 || bytes[44 + len..].iter().any(|b| *b != 0) {
                    return Err(InvalidEncoding);
                }
                let mut last_response = [0; 96];
                last_response[..len].copy_from_slice(&bytes[44..44 + len]);
                Self::Snapshot(Snapshot {
                    sender: SenderSnapshot {
                        state: SenderState::from_code(bytes[8]),
                        machine_state: MachineState::from_code(bytes[9]),
                        loading: bytes[10] != 0,
                        job_lines: get32(bytes, 16) as usize,
                        sent_lines: get32(bytes, 20) as usize,
                        acked_lines: get32(bytes, 24) as usize,
                        inflight_bytes: get32(bytes, 28) as usize,
                        inflight_lines: get32(bytes, 32) as usize,
                        error_count: get32(bytes, 36),
                        last_error_code: u16::from_le_bytes(bytes[40..42].try_into().unwrap()),
                        last_response_len: len,
                        last_response,
                    },
                    runtime_online: bytes[11] != 0,
                    transport: SenderTransport::from_code(bytes[12]),
                    link_ready: bytes[13] != 0,
                })
            }
            _ => return Err(InvalidEncoding),
        })
    }
}

// Runs on the Sender task's ordinary stack/privilege, never in the RPC SVC.
// Each successful response is encoded only after the business operation commits.
pub(crate) fn dispatch(
    state: &mut SenderPrivate,
    opcode: u32,
    bytes: &[u8],
    now: u32,
    io: &mut impl SenderIo,
    out: &mut [u8; PAYLOAD_BYTES],
) -> usize {
    let response = match Request::decode(opcode, bytes) {
        Err(_) => Response::Rejected(Rejection::InvalidRequest),
        Ok(request) => {
            let result = match request {
                Request::SetTransport(transport) => {
                    state.transport_code = transport.code();
                    Ok(Response::Unit)
                }
                Request::Snapshot => {
                    let engine = state.engine();
                    Ok(Response::Snapshot(Snapshot {
                        sender: engine.snapshot(),
                        runtime_online: engine.online,
                        transport: engine.transport,
                        link_ready: io.ready(engine.transport),
                    }))
                }
                _ => {
                    let mut e = state.engine();
                    match request {
                        Request::BeginLoad => e.begin_load().map(|_| Response::Unit),
                        Request::Clear => e.clear_job().map(|_| Response::Unit),
                        Request::LoadLine(raw) => e.load_line(raw).map(Response::Load),
                        Request::EndLoad => e.end_load().map(|_| Response::Unit),
                        Request::InjectResponse(raw) => {
                            e.inject_response(raw, now).map(|_| Response::Unit)
                        }
                        Request::Start => {
                            e.control(ControlOp::Start, now, io).map(|_| Response::Unit)
                        }
                        Request::StartNoReset => e
                            .control(ControlOp::StartNoReset, now, io)
                            .map(|_| Response::Unit),
                        Request::Pause => {
                            e.control(ControlOp::Pause, now, io).map(|_| Response::Unit)
                        }
                        Request::Resume => e
                            .control(ControlOp::Resume, now, io)
                            .map(|_| Response::Unit),
                        Request::Abort => {
                            e.control(ControlOp::Abort, now, io).map(|_| Response::Unit)
                        }
                        _ => unreachable!(),
                    }
                }
            };
            result.unwrap_or_else(|e| Response::Rejected(Rejection::Command(e)))
        }
    };
    response.encode(out)
}
