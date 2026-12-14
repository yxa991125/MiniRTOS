// Complete task-side command dispatch. No user formatting or callbacks enter SVC.
#![forbid(unsafe_code)]
use crate::{
    app_protocol::{self, LedCommand, ParseError, ParsedCommand},
    app_state::CommandPrivate,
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
    fn uart(&mut self) -> Result<UartSnapshot, ServiceError>;
    fn queued(&mut self) -> Result<u32, ServiceError>;
    fn tasks(&mut self, ids: &mut [u32; 8]) -> Result<usize, ServiceError>;
    fn task(&mut self, pid: u32) -> Result<TaskInfo, ServiceError>;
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
        Err(ParseError::Empty) => Ok(()),
        Err(ParseError::Unknown) => emit(&mut s.output, io, format_args!("ERR unknown")),
        Err(ParseError::InvalidLed) => parse_error(&mut s.output, io, false),
        Err(ParseError::InvalidPwm) => parse_error(&mut s.output, io, true),
    }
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
fn parse_error(out: &mut [u8; 512], io: &mut impl Io, pwm: bool) -> Result<(), ServiceError> {
    emit(
        out,
        io,
        format_args!("ERR {}", if pwm { "pwm" } else { "led" }),
    )
}
pub(crate) fn reference_cycle(
    s: &mut CommandPrivate,
    io: &mut impl Io,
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
        reference_handle(s, io, len)?;
        io.heartbeat()?;
    }
    io.sleep(1)
}
pub(crate) fn reference_run(s: &'static mut CommandPrivate, io: &mut impl Io) -> ! {
    loop {
        reference_cycle(s, io).expect("Reference command task service configuration failed");
    }
}
