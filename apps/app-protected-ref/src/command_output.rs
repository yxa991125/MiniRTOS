#![forbid(unsafe_code)]
use crate::{
    kernel::{HealthSnapshot, TaskInfo, UartSnapshot},
    output::{Record, RecordError},
    rx_stats::Snapshot,
};
use core::fmt::{self, Write};
struct Value(Option<u32>);
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Some(v) => v.fmt(f),
            None => f.write_str("unknown"),
        }
    }
}
fn reset(code: u32) -> &'static str {
    match code {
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
fn state(code: u32) -> &'static str {
    match code {
        0 => "Ready",
        1 => "Running",
        2 => "Blocked",
        3 => "Sleeping",
        _ => "unknown",
    }
}
pub(crate) fn stat<'a>(
    out: &'a mut [u8],
    h: &HealthSnapshot,
    u: &UartSnapshot,
    rx: Option<Snapshot>,
    queued: u32,
) -> Result<&'a [u8], RecordError> {
    let n = {
        let mut r = Record::new(out);
        health(&mut r, h)?;
        uart(&mut r, h, u)?;
        tail(&mut r, u, rx, queued)?;
        r.bytes()?.len()
    };
    Ok(&out[..n])
}
#[inline(never)]
fn health(r: &mut Record<'_>, h: &HealthSnapshot) -> Result<(), RecordError> {
    write!(
        r,
        "STAT uptime={}ms reset={} wd={} feeds={} live={} hb={} stale={} stack_warn={}",
        h.uptime_ticks,
        reset(h.reset_reason),
        h.watchdog_enabled,
        h.watchdog_feeds,
        h.live_tasks,
        h.registered_heartbeats,
        h.stale_tasks,
        h.stack_warning_tasks
    )
    .map_err(|_| RecordError::Format)
}
#[inline(never)]
fn uart(r: &mut Record<'_>, h: &HealthSnapshot, u: &UartSnapshot) -> Result<(), RecordError> {
    write!(
        r,
        " rx={} tx={} rxov={} txov={} rxerr={} txerr={} txrec={}",
        h.uart_rx_bytes,
        h.uart_tx_bytes,
        h.uart_rx_overflows,
        h.uart_tx_overflows,
        h.uart_rx_errors,
        u.tx_errors,
        u.tx_recovers
    )
    .map_err(|_| RecordError::Format)
}
#[inline(never)]
fn tail(
    r: &mut Record<'_>,
    u: &UartSnapshot,
    rx: Option<Snapshot>,
    q: u32,
) -> Result<(), RecordError> {
    write!(
        r,
        " rx_pending={} tx_pending={} line_drop={} cmd_drop={} queue={}\r\n",
        u.rx_pending,
        u.tx_pending,
        Value(rx.map(|v| v.line_drops)),
        Value(rx.map(|v| v.command_drops)),
        q
    )
    .map_err(|_| RecordError::Format)
}
pub(crate) fn task<'a>(out: &'a mut [u8], t: &TaskInfo) -> Result<&'a [u8], RecordError> {
    let n = {
        let mut r = Record::new(out);
        task_work(&mut r, t)?;
        task_health(&mut r, t)?;
        r.bytes()?.len()
    };
    Ok(&out[..n])
}
#[inline(never)]
fn task_work(r: &mut Record<'_>, t: &TaskInfo) -> Result<(), RecordError> {
    write!(
        r,
        "TASK pid={} state={} prio={}/{} runtime={} stack_used={}/{}w stack_free_low={}w",
        t.pid,
        state(t.state),
        t.priority,
        t.base_priority,
        t.runtime_ticks,
        t.stack_used_high_water_words,
        t.stack_size_words,
        t.stack_free_low_water_words
    )
    .map_err(|_| RecordError::Format)
}
#[inline(never)]
fn task_health(r: &mut Record<'_>, t: &TaskInfo) -> Result<(), RecordError> {
    write!(
        r,
        " hb={} age={} timeout={} stale={} warn={}\r\n",
        t.heartbeat_registered,
        t.heartbeat_age_ticks,
        t.heartbeat_timeout_ticks,
        t.heartbeat_stale,
        t.stack_free_low_water_words <= 64
    )
    .map_err(|_| RecordError::Format)
}
