// Normal task-side health behavior. No business formatting runs in the kernel.
#![forbid(unsafe_code)]

use crate::{
    app_state::HealthPrivate,
    kernel::{
        HealthSnapshot, ServiceError, ServiceErrorCode, StackSample, TICK_HZ, TaskInfo,
        UartSnapshot,
    },
    output,
    rx_stats::Snapshot as RxSnapshot,
};
use core::fmt;

#[cfg(feature = "mpu")]
#[path = "health_worker_services.rs"]
pub(crate) mod services;

pub(crate) const PERIOD_MS: u32 = 250;
pub(crate) const REPORT_MS: u32 = 5000;
pub(crate) const SAMPLE_STEPS: usize = 8;
pub(crate) const SAMPLE_STALE_MS: u32 = 10_000;
pub(crate) const RPC_PHASE_MS: u32 = 100;

pub(crate) trait Io {
    fn now(&mut self) -> Result<u32, ServiceError>;
    fn sleep(&mut self, ms: u32) -> Result<(), ServiceError>;
    fn heartbeat(&mut self) -> Result<(), ServiceError>;
    fn feed(&mut self) -> Result<bool, ServiceError>;
    fn health(&mut self) -> Result<HealthSnapshot, ServiceError>;
    fn tasks(&mut self, ids: &mut [u32; 8]) -> Result<usize, ServiceError>;
    fn sample(&mut self, pid: u32) -> Result<StackSample, ServiceError>;
    fn task(&mut self, pid: u32) -> Result<TaskInfo, ServiceError>;
    fn trace(&mut self) -> Result<[u32; 9], ServiceError>;
    fn uart(&mut self) -> Result<UartSnapshot, ServiceError>;
    fn queued(&mut self) -> Result<u32, ServiceError>;
    fn rx(&mut self) -> Result<RxSnapshot, RxError>;
    fn log(&mut self, bytes: &[u8]) -> Result<bool, ServiceError>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Service(ServiceError),
    Rx(RxError),
    Format,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RxError {
    Service(ServiceError),
    InvalidResponse,
    Rejected,
}
impl From<ServiceError> for Error {
    fn from(e: ServiceError) -> Self {
        Self::Service(e)
    }
}

fn ticks(ms: u32) -> u32 {
    ((ms as u64 * TICK_HZ as u64) / 1000) as u32
}
fn ms(tick: u32) -> u64 {
    tick as u64 * 1000 / TICK_HZ as u64
}
fn transient(e: ServiceError) -> bool {
    matches!(
        e.code,
        ServiceErrorCode::NotReady
            | ServiceErrorCode::TimedOut
            | ServiceErrorCode::TimeoutNotSubmitted
            | ServiceErrorCode::OutcomeUnknown
            | ServiceErrorCode::DeviceUnavailable
    )
}
fn optional<T>(result: Result<T, ServiceError>) -> Result<Option<T>, Error> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(e) if transient(e) => Ok(None),
        Err(e) => Err(e.into()),
    }
}
struct Value<T>(Option<T>);
impl<T: fmt::Display> fmt::Display for Value<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Some(v) => v.fmt(f),
            None => f.write_str("unknown"),
        }
    }
}
fn reset(reason: u32) -> &'static str {
    match reason {
        1 => "power_on",
        2 => "pin_reset",
        3 => "software",
        4 => "iwdg",
        5 => "wwdg",
        6 => "brownout",
        7 => "low_power",
        _ => "unknown",
    }
}
fn state_name(state: u32) -> &'static str {
    match state {
        0 => "Ready",
        1 => "Running",
        2 => "Blocked",
        3 => "Sleeping",
        _ => "unknown",
    }
}
#[inline(never)]
fn emit(s: &mut HealthPrivate, io: &mut impl Io, args: fmt::Arguments<'_>) -> Result<(), Error> {
    let bytes = output::line(&mut s.output, args).map_err(|_| Error::Format)?;
    if io.log(bytes)? {
        s.log_records = s.log_records.saturating_add(1);
    } else {
        s.log_drops = s.log_drops.saturating_add(1);
    }
    Ok(())
}

pub(crate) fn initialize(s: &mut HealthPrivate, io: &mut impl Io) -> Result<(), Error> {
    if !s.initialized {
        let now = io.now()?;
        s.last_report = now;
        s.last_diagnostics = now;
        s.initialized = true;
    }
    Ok(())
}

#[inline(never)]
fn sample_stacks(s: &mut HealthPrivate, io: &mut impl Io) -> Result<(), Error> {
    let old_ids = s.task_ids;
    let count = io.tasks(&mut s.task_ids)?;
    if count == 0
        || count > 8
        || s.task_ids[..count]
            .iter()
            .enumerate()
            .any(|(i, &pid)| pid >= 8 || s.task_ids[..i].contains(&pid))
    {
        return Err(ServiceError::new(ServiceErrorCode::Protocol).into());
    }
    if count != s.task_count as usize || old_ids[..count] != s.task_ids[..count] {
        s.sample_index = 0;
        s.sample_known = 0;
        s.brief_mask = 0;
        s.diagnostic_mask = 0;
        s.diagnostic_phase = 0;
    }
    s.task_count = count as u32;
    for _ in 0..SAMPLE_STEPS {
        let index = s.sample_index as usize;
        let pid = s.task_ids[index];
        let result = optional(io.sample(pid))?;
        let Some(sample) = result else {
            s.sample_known &= !(1 << index);
            s.sample_index = (s.sample_index + 1) % s.task_count;
            continue;
        };
        if sample.pid != pid || sample.words_read > 32 {
            return Err(ServiceError::new(ServiceErrorCode::Protocol).into());
        }
        if sample.valid() {
            s.sample_known |= 1 << index;
            s.sample_ticks[index] = sample.tick;
        } else {
            s.sample_known &= !(1 << index);
        }
        if sample.complete() {
            s.sample_index = (s.sample_index + 1) % s.task_count;
        }
    }
    Ok(())
}

#[inline(never)]
fn periodic(
    s: &mut HealthPrivate,
    io: &mut impl Io,
    now: u32,
    health: Option<&HealthSnapshot>,
) -> Result<(), Error> {
    let uart = optional(io.uart())?;
    let queued = optional(io.queued())?;
    io.heartbeat()?;
    let rx = match io.rx() {
        Ok(snapshot) => Some(snapshot),
        Err(RxError::Service(e)) if transient(e) => None,
        Err(e) => return Err(Error::Rx(e)),
    };
    io.heartbeat()?;
    if queued.is_some_and(|n| n > 0) {
        s.brief_mask |= (1 << s.task_count) - 1;
    }
    health_line(s, io, now, health, uart.as_ref(), rx, queued)?;
    sample_record(s, io, now)
}

// Keep formatting temporaries out of the caller's live RPC/iteration frames.
#[inline(never)]
fn health_line(
    s: &mut HealthPrivate,
    io: &mut impl Io,
    now: u32,
    health: Option<&HealthSnapshot>,
    uart: Option<&UartSnapshot>,
    rx: Option<RxSnapshot>,
    queued: Option<u32>,
) -> Result<(), Error> {
    if let Some(h) = health {
        emit(
            s,
            io,
            format_args!(
                "health: uptime={}ms reset={} wd={} feeds={} live={} hb={} stale={} stack_warn={} rx={} tx={} rxov={} txov={} rxerr={} txerr={} txrec={} line_drop={} cmd_drop={} queue={}",
                ms(now),
                reset(h.reset_reason),
                h.watchdog_enabled,
                h.watchdog_feeds,
                h.live_tasks,
                h.registered_heartbeats,
                h.stale_tasks,
                h.stack_warning_tasks,
                h.uart_rx_bytes,
                h.uart_tx_bytes,
                h.uart_rx_overflows,
                h.uart_tx_overflows,
                h.uart_rx_errors,
                Value(uart.map(|v| v.tx_errors)),
                Value(uart.map(|v| v.tx_recovers)),
                Value(rx.map(|v| v.line_drops)),
                Value(rx.map(|v| v.command_drops)),
                Value(queued)
            ),
        )?;
    } else {
        emit(
            s,
            io,
            format_args!("health: unavailable uptime={}ms", ms(now)),
        )?;
    }
    Ok(())
}

#[inline(never)]
fn sample_record(s: &mut HealthPrivate, io: &mut impl Io, now: u32) -> Result<(), Error> {
    let mut known = 0;
    let mut stale = 0;
    let mut oldest = 0;
    for i in 0..s.task_count as usize {
        if s.sample_known & (1 << i) != 0 {
            known += 1;
            let age = now.wrapping_sub(s.sample_ticks[i]);
            oldest = oldest.max(age);
            if age > ticks(SAMPLE_STALE_MS) {
                stale += 1;
            }
        }
    }
    let unknown = s.task_count - known;
    let drops = s.log_drops;
    emit(
        s,
        io,
        format_args!(
            "health_sample: known={} unknown={} stale={} oldest_age={}ms steps={} log_drop={}",
            known,
            unknown,
            stale,
            ms(oldest),
            SAMPLE_STEPS,
            drops
        ),
    )
}

#[inline(never)]
fn task_record(
    s: &mut HealthPrivate,
    io: &mut impl Io,
    detailed: bool,
    now: u32,
) -> Result<(), Error> {
    let mask = if detailed {
        s.diagnostic_mask
    } else {
        s.brief_mask
    };
    if mask == 0 {
        return Ok(());
    }
    let index = mask.trailing_zeros() as usize;
    if detailed {
        s.diagnostic_mask &= !(1 << index);
    } else {
        s.brief_mask &= !(1 << index);
    }
    let pid = s.task_ids[index];
    let Some(t) = optional(io.task(pid))? else {
        return emit(s, io, format_args!("diag: task pid={} unavailable", pid));
    };
    if !detailed {
        return emit(
            s,
            io,
            format_args!(
                "health_task pid={} state={} prio={} wake={} timeout={} hb_age={}",
                t.pid,
                state_name(t.state),
                t.priority,
                t.wake_tick,
                t.has_timeout,
                t.heartbeat_age_ticks
            ),
        );
    }
    let valid = s.sample_known & (1 << index) != 0;
    let tick = valid.then_some(s.sample_ticks[index]);
    let age = tick.map(|t| now.wrapping_sub(t));
    emit(
        s,
        io,
        format_args!(
            "diag: task pid={} state={} prio={}/{} slice={} runtime={}ticks stack_used={}/{}w stack_free_low={}w wake_tick={} timeout={} hb={} age={}ticks/{}ticks stale={} sample_tick={} sample_age={}ticks sample_stale={}",
            t.pid,
            state_name(t.state),
            t.priority,
            t.base_priority,
            t.remaining_slice,
            t.runtime_ticks,
            t.stack_used_high_water_words,
            t.stack_size_words,
            t.stack_free_low_water_words,
            t.wake_tick,
            t.has_timeout,
            t.heartbeat_registered,
            t.heartbeat_age_ticks,
            t.heartbeat_timeout_ticks,
            t.heartbeat_stale,
            Value(tick),
            Value(age),
            Value(age.map(|v| v > ticks(SAMPLE_STALE_MS)))
        ),
    )
}

#[inline(never)]
fn diagnostics(
    s: &mut HealthPrivate,
    io: &mut impl Io,
    now: u32,
    health: Option<&HealthSnapshot>,
) -> Result<(), Error> {
    match s.diagnostic_phase {
        1 => {
            s.diagnostic_phase = 2;
            diagnostic_health(s, io, health)?;
        }
        2 => {
            s.diagnostic_phase = 3;
            diagnostic_trace(s, io)?;
        }
        3 => {
            task_record(s, io, true, now)?;
            if s.diagnostic_mask == 0 {
                s.diagnostic_phase = 0;
            }
        }
        _ => {}
    }
    Ok(())
}
#[inline(never)]
fn diagnostic_health(
    s: &mut HealthPrivate,
    io: &mut impl Io,
    health: Option<&HealthSnapshot>,
) -> Result<(), Error> {
    if let Some(h) = health {
        emit(
            s,
            io,
            format_args!(
                "diag: health uptime={} reset={} wd={} feeds={} live={} hb={} stale={} stack_warn={} uart_rx={} uart_tx={} rxov={} txov={} rxerr={}",
                h.uptime_ticks,
                reset(h.reset_reason),
                h.watchdog_enabled,
                h.watchdog_feeds,
                h.live_tasks,
                h.registered_heartbeats,
                h.stale_tasks,
                h.stack_warning_tasks,
                h.uart_rx_bytes,
                h.uart_tx_bytes,
                h.uart_rx_overflows,
                h.uart_tx_overflows,
                h.uart_rx_errors
            ),
        )?;
    } else {
        emit(s, io, format_args!("diag: health unavailable"))?;
    }
    Ok(())
}
#[inline(never)]
fn diagnostic_trace(s: &mut HealthPrivate, io: &mut impl Io) -> Result<(), Error> {
    if let Some(t) = optional(io.trace())? {
        emit(
            s,
            io,
            format_args!(
                "diag: trace create={} ctxsw={} sleep={} block={} unblock={} delete={} timeout={} prio={} pendsv={}",
                t[0], t[1], t[2], t[3], t[4], t[5], t[6], t[7], t[8]
            ),
        )?;
    } else {
        emit(s, io, format_args!("diag: trace unavailable"))?;
    }
    Ok(())
}

pub(crate) fn cycle(s: &mut HealthPrivate, io: &mut impl Io) -> Result<(), Error> {
    initialize(s, io)?;
    io.heartbeat()?;
    // A false result is a normal refusal for a stale member, not an error.
    let _ = optional(io.feed())?;
    sample_stacks(s, io)?;
    let health = optional(io.health())?;
    let now = io.now()?;
    if now.wrapping_sub(s.last_report) >= ticks(REPORT_MS) {
        s.last_report = now;
        periodic(s, io, now, health.as_ref())?;
    }
    if health
        .as_ref()
        .is_some_and(|h| h.stale_tasks != 0 || h.stack_warning_tasks != 0)
        && s.diagnostic_phase == 0
        && now.wrapping_sub(s.last_diagnostics) >= ticks(REPORT_MS)
    {
        s.last_diagnostics = now;
        s.diagnostic_phase = 1;
        s.diagnostic_mask = (1 << s.task_count) - 1;
    }
    diagnostics(s, io, now, health.as_ref())?;
    task_record(s, io, false, now)?;
    io.heartbeat()?;
    s.cycles = s.cycles.saturating_add(1);
    Ok(())
}

pub(crate) fn run(s: &'static mut HealthPrivate, io: &mut impl Io) -> ! {
    initialize(s, io).expect("health task initialization failed");
    loop {
        io.sleep(PERIOD_MS).expect("health task sleep failed");
        cycle(s, io).expect("health task service configuration failed");
    }
}
