// Complete task-side command dispatch. No user formatting or callbacks enter SVC.
#![forbid(unsafe_code)]
use crate::{
    app_protocol::{self, CncCommand, CncLinkCommand, LedCommand, ParseError, ParsedCommand},
    app_state::CommandPrivate,
    cnc_rpc::{Rejection, Request, Response},
    cnc_state::SenderTransport,
    kernel::{HealthSnapshot, ServiceError, ServiceErrorCode as E, TaskInfo, UartSnapshot},
    output, rx_stats,
};
use core::fmt;
#[cfg(feature = "mpu")]
#[path = "command_worker_services.rs"]
pub(crate) mod services;
pub(crate) const BATCH: usize = 8;
pub(crate) const PHASE_MS: u32 = 100;
pub(crate) trait Io {
    fn heartbeat(&mut self) -> Result<(), ServiceError>;
    fn sleep(&mut self, ms: u32) -> Result<(), ServiceError>;
    fn receive(
        &mut self,
        packet: &mut [u8; 200],
        block: bool,
    ) -> Result<Option<usize>, ServiceError>;
    fn output(&mut self, bytes: &[u8]) -> Result<(), ServiceError>;
    fn rx(&mut self) -> Result<rx_stats::Snapshot, ServiceError>;
    fn led(&mut self, cmd: LedCommand) -> Result<(), ServiceError>;
    fn pwm(&mut self, p: u8) -> Result<(), ServiceError>;
    fn health(&mut self) -> Result<HealthSnapshot, ServiceError>;
    #[cfg(feature = "mpu-lse-prepared")]
    fn timing_window(&mut self) -> Result<crate::timing_window_witness::Snapshot, ServiceError>;
    fn uart(&mut self) -> Result<UartSnapshot, ServiceError>;
    fn queued(&mut self) -> Result<u32, ServiceError>;
    fn tasks(&mut self, ids: &mut [u32; 8]) -> Result<usize, ServiceError>;
    fn task(&mut self, pid: u32) -> Result<TaskInfo, ServiceError>;
}
pub(crate) trait SenderIo: Io {
    fn sender(
        &mut self,
        request: Request<'_>,
        packet: &mut [u8; 200],
    ) -> Result<Response, ServiceError>;
}
fn protocol() -> ServiceError {
    ServiceError::new(E::Protocol)
}
#[inline(never)]
fn commit(io: &mut impl Io, bytes: &[u8]) -> Result<(), ServiceError> {
    loop {
        io.heartbeat()?;
        let result = io.output(bytes);
        io.heartbeat()?;
        match result {
            Ok(()) => return Ok(()),
            Err(e) if matches!(e.code, E::TimedOut | E::TimeoutNotSubmitted | E::NotReady) => {
                io.sleep(1)?
            }
            Err(e) => return Err(e),
        }
    }
}
#[inline(never)]
fn emit(
    out: &mut [u8; 512],
    io: &mut impl Io,
    args: fmt::Arguments<'_>,
) -> Result<(), ServiceError> {
    let bytes = output::line(out, args).map_err(|_| protocol())?;
    commit(io, bytes)
}
fn rpc_error(out: &mut [u8; 512], io: &mut impl Io, e: ServiceError) -> Result<(), ServiceError> {
    match e.code {
        E::TimeoutNotSubmitted => emit(out, io, format_args!("ERR timeout_not_submitted")),
        E::OutcomeUnknown => emit(out, io, format_args!("ERR outcome_unknown")),
        E::DeviceUnavailable => emit(out, io, format_args!("ERR sender_unavailable")),
        _ => Err(e),
    }
}
#[inline(never)]
fn sender_reply(
    out: &mut [u8; 512],
    io: &mut impl Io,
    result: Result<Response, ServiceError>,
    load: bool,
) -> Result<(), ServiceError> {
    match result {
        Ok(Response::Unit) if !load => emit(out, io, format_args!("OK")),
        Ok(Response::Load(_)) if load => emit(out, io, format_args!("OK")),
        Ok(Response::Rejected(Rejection::Command(e))) => {
            emit(out, io, format_args!("ERR {}", e.as_str()))
        }
        Ok(_) => Err(protocol()),
        Err(e) => rpc_error(out, io, e),
    }
}
#[inline(never)]
fn cnc_report(
    s: &mut CommandPrivate,
    io: &mut impl SenderIo,
    report: bool,
    link: bool,
) -> Result<(), ServiceError> {
    match io.sender(Request::Snapshot, &mut s.incoming) {
        Ok(Response::Snapshot(v)) => {
            if link {
                return emit(
                    &mut s.output,
                    io,
                    format_args!("CNC link={}", v.transport.as_str()),
                );
            }
            let bytes = if report {
                crate::cnc_output::stat_report(&mut s.output, &v)
            } else {
                crate::cnc_output::stat(&mut s.output, &v)
            }
            .map_err(|_| protocol())?;
            commit(io, bytes)
        }
        Ok(_) => Err(protocol()),
        Err(e) => rpc_error(&mut s.output, io, e),
    }
}
#[inline(never)]
fn stat_header(s: &mut CommandPrivate, io: &mut impl Io) -> Result<(), ServiceError> {
    let rx = match io.rx() {
        Ok(v) => Some(v),
        Err(e) if matches!(e.code, E::OutcomeUnknown | E::TimeoutNotSubmitted) => None,
        Err(e) => return Err(e),
    };
    let h = io.health()?;
    let u = io.uart()?;
    let q = io.queued()?;
    let bytes =
        crate::command_output::stat(&mut s.output, &h, &u, rx, q).map_err(|_| protocol())?;
    commit(io, bytes)
}
#[inline(never)]
fn tasks(s: &mut CommandPrivate, io: &mut impl Io) -> Result<(), ServiceError> {
    let mut ids = [0; 8];
    let n = io.tasks(&mut ids)?;
    if n > ids.len() {
        return Err(protocol());
    }
    for &pid in &ids[..n] {
        io.heartbeat()?;
        match io.task(pid) {
            Ok(t) => {
                let b = crate::command_output::task(&mut s.output, &t).map_err(|_| protocol())?;
                commit(io, b)?;
            }
            Err(e) if e.code == E::NotReady => emit(
                &mut s.output,
                io,
                format_args!("TASK pid={} unavailable", pid),
            )?,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}
fn looks_like_grbl(line: &str) -> bool {
    line.eq_ignore_ascii_case("ok")
        || ["error:", "<", "[MSG:", "[VER:", "[OPT:", "Grbl "]
            .iter()
            .any(|s| line.starts_with(s))
}
// The parsed line is a private copy, independent of the reusable RPC packet.
pub(crate) fn handle(
    s: &mut CommandPrivate,
    io: &mut impl SenderIo,
    len: usize,
) -> Result<(), ServiceError> {
    let text = command_text(&s.line, len)?;
    match app_protocol::parse_command(text) {
        Ok(
            cmd @ (ParsedCommand::Ping
            | ParsedCommand::Echo(_)
            | ParsedCommand::Led(_)
            | ParsedCommand::Pwm(_)),
        ) => basic(&mut s.output, io, cmd),
        Ok(ParsedCommand::Stat) => {
            stat_header(s, io)?;
            cnc_report(s, io, true, false)?;
            tasks(s, io)
        }
        Ok(ParsedCommand::Cnc(CncCommand::Stat)) => cnc_report(s, io, false, false),
        Ok(ParsedCommand::Cnc(CncCommand::Link(CncLinkCommand::Stat))) => {
            cnc_report(s, io, false, true)
        }
        Ok(ParsedCommand::Cnc(cmd)) => cnc_request(&mut s.output, &mut s.incoming, io, cmd),
        Err(ParseError::Empty) => Ok(()),
        Err(ParseError::Unknown) => {
            // Reuse only the RPC packet, never the still-borrowed command line.
            unknown_fields(&mut s.output, &mut s.incoming, io, text, false)
        }
        Err(ParseError::InvalidCnc) => {
            unknown_fields(&mut s.output, &mut s.incoming, io, text, true)
        }
        Err(ParseError::InvalidLed) => parse_error(&mut s.output, io, false),
        Err(ParseError::InvalidPwm) => parse_error(&mut s.output, io, true),
    }
}

fn command_text(line: &[u8], len: usize) -> Result<&str, ServiceError> {
    let bytes = line.get(..len).ok_or(protocol())?;
    core::str::from_utf8(bytes)
        .map(str::trim)
        .map_err(|_| protocol())
}

pub(crate) fn reference_handle(
    s: &mut CommandPrivate,
    io: &mut impl Io,
    len: usize,
) -> Result<(), ServiceError> {
    let text = command_text(&s.line, len)?;
    #[cfg(feature = "mpu-lse-prepared")]
    if text.split_whitespace().next() == Some("TIMING") {
        return window_witness(&mut s.timing_window, &mut s.output, io, text);
    }
    if text
        .split_whitespace()
        .next()
        .is_some_and(|word| word.eq_ignore_ascii_case("CNC"))
    {
        return emit(&mut s.output, io, format_args!("ERR unsupported"));
    }
    match app_protocol::parse_command(text) {
        Ok(
            cmd @ (ParsedCommand::Ping
            | ParsedCommand::Echo(_)
            | ParsedCommand::Led(_)
            | ParsedCommand::Pwm(_)),
        ) => basic(&mut s.output, io, cmd),
        Ok(ParsedCommand::Stat) => {
            stat_header(s, io)?;
            tasks(s, io)
        }
        Ok(ParsedCommand::Cnc(_)) | Err(ParseError::InvalidCnc) => {
            emit(&mut s.output, io, format_args!("ERR unsupported"))
        }
        Err(ParseError::Empty) => Ok(()),
        Err(ParseError::Unknown) => emit(&mut s.output, io, format_args!("ERR unknown")),
        Err(ParseError::InvalidLed) => parse_error(&mut s.output, io, false),
        Err(ParseError::InvalidPwm) => parse_error(&mut s.output, io, true),
    }
}
#[cfg(feature = "mpu-lse-prepared")]
#[inline(never)]
fn window_witness(
    state: &mut crate::timing_window_witness::Session,
    out: &mut [u8; 512], io: &mut impl Io, text: &str,
) -> Result<(), ServiceError> {
    use crate::timing_window_witness::Request;
    let request = match Request::parse(text) {
        Ok(r) => r,
        Err(e) => return emit(out, io, format_args!("ERR timing_{}", e.text())),
    };
    let snapshot = match io.timing_window() {
        Ok(s) => s,
        Err(_) => return emit(out, io, format_args!("ERR timing_service")),
    };
    let stage = match state.accept(request, snapshot) {
        Ok(stage) => stage,
        Err(e) => return emit(out, io, format_args!("ERR timing_{}", e.text())),
    };
    let nonce = text.split(' ').nth(2).ok_or(protocol())?;
    // Keep the existing string/u32 formatter domain; transmit both clock words
    // instead of introducing hexadecimal options and a u64 decimal formatter.
    emit(out, io, format_args!(
        "TIMING v=2 action={} nonce={} stage={} phase={} invalid={} clock={} now_lo={} now_hi={} deadline_lo={} deadline_hi={}",
        request.action.text(), nonce,
        stage, snapshot.phase, u32::from(snapshot.invalid), u32::from(snapshot.clock_ok),
        snapshot.now as u32, (snapshot.now >> 32) as u32,
        snapshot.deadline as u32, (snapshot.deadline >> 32) as u32))
}
#[inline(never)]
fn basic(out: &mut [u8; 512], io: &mut impl Io, c: ParsedCommand<'_>) -> Result<(), ServiceError> {
    match c {
        ParsedCommand::Ping => emit(out, io, format_args!("PONG")),
        ParsedCommand::Echo(v) => emit(out, io, format_args!("{}", v)),
        ParsedCommand::Led(c) => match io.led(c) {
            Ok(()) => emit(out, io, format_args!("OK")),
            Err(e) if e.code == E::DeviceUnavailable => {
                emit(out, io, format_args!("ERR led_unavailable"))
            }
            Err(e) => Err(e),
        },
        ParsedCommand::Pwm(p) => match io.pwm(p) {
            Ok(()) => emit(out, io, format_args!("OK")),
            Err(e) if e.code == E::DeviceUnavailable => {
                emit(out, io, format_args!("ERR pwm_unavailable"))
            }
            Err(e) => Err(e),
        },
        _ => Err(protocol()),
    }
}
#[inline(never)]
fn cnc_request(
    out: &mut [u8; 512],
    packet: &mut [u8; 200],
    io: &mut impl SenderIo,
    c: CncCommand<'_>,
) -> Result<(), ServiceError> {
    let r = io.sender(Request::from_command(c), packet);
    sender_reply(out, io, r, matches!(c, CncCommand::LoadLine(_)))
}
#[inline(never)]
fn parse_error(out: &mut [u8; 512], io: &mut impl Io, pwm: bool) -> Result<(), ServiceError> {
    emit(
        out,
        io,
        format_args!("ERR {}", if pwm { "pwm" } else { "led" }),
    )
}
#[inline(never)]
fn unknown_fields(
    out: &mut [u8; 512],
    packet: &mut [u8; 200],
    io: &mut impl SenderIo,
    text: &str,
    cnc: bool,
) -> Result<(), ServiceError> {
    if looks_like_grbl(text) {
        match io.sender(Request::Snapshot, packet) {
            Ok(Response::Snapshot(v)) if v.transport == SenderTransport::Bridge => {
                let r = io.sender(Request::InjectResponse(text), packet);
                return sender_reply(out, io, r, false);
            }
            Ok(Response::Snapshot(_)) => {}
            Ok(_) => return Err(protocol()),
            Err(e) => return rpc_error(out, io, e),
        }
    }
    emit(
        out,
        io,
        format_args!("ERR {}", if cnc { "cnc" } else { "unknown" }),
    )
}
// Static protocol selection keeps the shared loop free of callbacks and modes
// supplied by a task. The reference path has no SenderIo requirement.
trait Commands<I: Io> {
    fn handle(s: &mut CommandPrivate, io: &mut I, len: usize) -> Result<(), ServiceError>;
}
struct CncCommands;
struct ReferenceCommands;
impl<I: SenderIo> Commands<I> for CncCommands {
    fn handle(s: &mut CommandPrivate, io: &mut I, len: usize) -> Result<(), ServiceError> {
        handle(s, io, len)
    }
}
impl<I: Io> Commands<I> for ReferenceCommands {
    fn handle(s: &mut CommandPrivate, io: &mut I, len: usize) -> Result<(), ServiceError> {
        reference_handle(s, io, len)
    }
}
fn cycle_for<I: Io, C: Commands<I>>(
    s: &mut CommandPrivate,
    io: &mut I,
) -> Result<(), ServiceError> {
    io.heartbeat()?;
    for i in 0..BATCH {
        let Some(len) = io.receive(&mut s.incoming, i == 0)? else {
            break;
        };
        if len > s.line.len() {
            return Err(protocol());
        }
        s.line[..len].copy_from_slice(&s.incoming[8..8 + len]);
        C::handle(s, io, len)?;
        io.heartbeat()?;
    }
    io.sleep(1)
}
pub(crate) fn cycle(s: &mut CommandPrivate, io: &mut impl SenderIo) -> Result<(), ServiceError> {
    cycle_for::<_, CncCommands>(s, io)
}
pub(crate) fn reference_cycle(
    s: &mut CommandPrivate,
    io: &mut impl Io,
) -> Result<(), ServiceError> {
    cycle_for::<_, ReferenceCommands>(s, io)
}
pub(crate) fn run(s: &'static mut CommandPrivate, io: &mut impl SenderIo) -> ! {
    loop {
        cycle(s, io).expect("Command task service configuration failed");
    }
}
pub(crate) fn reference_run(s: &'static mut CommandPrivate, io: &mut impl Io) -> ! {
    loop {
        reference_cycle(s, io).expect("Reference command task service configuration failed");
    }
}
