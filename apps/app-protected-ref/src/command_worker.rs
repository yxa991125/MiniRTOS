// Complete task-side command dispatch. No user formatting or callbacks enter SVC.
#![forbid(unsafe_code)]
use crate::{
    app_protocol::{LedCommand, ParseError, ParsedCommand},
    app_state::CommandPrivate,
    kernel::{HealthSnapshot, ServiceError, ServiceErrorCode as E, TaskInfo, UartSnapshot},
    output, rx_stats,
};
use core::fmt;
#[cfg(any(feature = "p4-parse-local", feature = "p4-parse-remote"))]
use cortexos_parse_service::{ParseService, ParseServiceError};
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
    #[cfg(feature = "p4-parse-remote")]
    fn parse_rpc(
        &mut self,
        input: &[u8],
        packet: &mut [u8; 24],
    ) -> Result<(crate::kernel::RequestId, crate::kernel::Received), ServiceError>;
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

#[cfg(feature = "p4-parse-remote")]
struct RemoteAdapter<'a, I>(&'a mut I);

#[cfg(feature = "p4-parse-remote")]
impl<I: Io> ParseService for RemoteAdapter<'_, I> {
    fn parse<'a>(&mut self, original: &'a [u8]) -> cortexos_parse_service::ParseResult<'a> {
        use ParseServiceError as Error;
        let mut packet = [0; 24];
        let (id, reply) = self
            .0
            .parse_rpc(original, &mut packet)
            .map_err(|e| match e.code {
                E::TimeoutNotSubmitted | E::OutcomeUnknown | E::TimedOut => Error::Timeout,
                E::StaleRequest => Error::StaleReply,
                _ => Error::Unavailable,
            })?;
        let bytes = reply.payload(&packet).ok_or(Error::BadReplyLen)?;
        // RpcTable owns the session sequence across both services and clients.
        cortexos_parse_service::decode_and_recover(original, id.raw(), reply.tag, bytes)
    }
}

#[cfg(feature = "p4-parse-cpu-equiv")]
#[inline(never)]
fn cpu_equivalent() {
    // Release Thumb-2: subs + bne.n. Model a 3-cycle hot ART loop on
    // F411 and a 2-WS branch refill on F303. Verify again after compiler changes.
    let iterations = if cfg!(feature = "f303") {
        13_000 / 5
    } else {
        10_500 / 3
    };
    for _ in 0..iterations {
        core::hint::black_box(());
    }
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
    #[cfg(any(feature = "p4-parse-local", feature = "p4-parse-remote"))]
    if rx.is_some() {
        s.rx_rpc_ok = s.rx_rpc_ok.saturating_add(1);
    } else {
        s.rx_rpc_unknown = s.rx_rpc_unknown.saturating_add(1);
    }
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
    #[cfg(not(any(feature = "p4-parse-local", feature = "p4-parse-remote")))]
    let parsed = crate::app_protocol::parse_command(text);
    #[cfg(feature = "p4-parse-local")]
    let result = {
        #[cfg(feature = "p4-parse-cpu-equiv")]
        cpu_equivalent();
        cortexos_parse_service::LocalDirectAdapter.parse(&s.line[..len])
    };
    #[cfg(feature = "p4-parse-remote")]
    let result = {
        io.heartbeat()?;
        let result = RemoteAdapter(io).parse(&s.line[..len]);
        io.heartbeat()?;
        result
    };
    #[cfg(any(feature = "p4-parse-local", feature = "p4-parse-remote"))]
    let parsed = match result {
        Ok(parsed) => {
            // Grammar rejections are successful service completions.
            s.parse_ok = s.parse_ok.saturating_add(1);
            parsed
        }
        Err(ParseServiceError::Timeout) => {
            s.parse_timeout = s.parse_timeout.saturating_add(1);
            return emit(&mut s.output, io, format_args!("ERR parse_timeout"));
        }
        Err(_) => {
            s.parse_err = s.parse_err.saturating_add(1);
            return emit(&mut s.output, io, format_args!("ERR parse_service"));
        }
    };
    match parsed {
        Ok(
            cmd @ (ParsedCommand::Ping
            | ParsedCommand::Echo(_)
            | ParsedCommand::Led(_)
            | ParsedCommand::Pwm(_)),
        ) => basic(&mut s.output, io, cmd),
        Ok(ParsedCommand::Stat) => {
            stat_header(s, io)?;
            tasks(s, io)?;
            #[cfg(any(feature = "p4-parse-local", feature = "p4-parse-remote"))]
            emit(
                &mut s.output,
                io,
                format_args!(
                    "P4STAT parse_ok={} parse_timeout={} parse_err={} rx_ok={} rx_unknown={}",
                    s.parse_ok, s.parse_timeout, s.parse_err, s.rx_rpc_ok, s.rx_rpc_unknown,
                ),
            )?;
            Ok(())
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
