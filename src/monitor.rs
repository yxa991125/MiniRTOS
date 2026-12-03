// Trusted health state shared by the compatibility facade and fixed SVCs.
#![forbid(unsafe_code)]
use crate::{
    platform,
    task::{
        diagnostics::{ResetReason, SystemHealth},
        scheduler,
    },
    timer::systick,
};
use core::{
    cell::RefCell,
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
};
use cortex_m::interrupt::Mutex;
use crate::task::critical::free;
static RESET_REASON: Mutex<RefCell<ResetReason>> = Mutex::new(RefCell::new(ResetReason::Unknown));
static WATCHDOG_ENABLED: AtomicBool = AtomicBool::new(false);
static WATCHDOG_FEEDS: AtomicU32 = AtomicU32::new(0);
const STACK_WARNING_WORDS: usize = 64;

pub fn reset() {
    WATCHDOG_ENABLED.store(false, Ordering::Relaxed);
    WATCHDOG_FEEDS.store(0, Ordering::Relaxed);
    set_reset_reason(ResetReason::Unknown);
}
pub fn set_reset_reason(reason: ResetReason) {
    free(|cs| *RESET_REASON.borrow(cs).borrow_mut() = reason);
}
pub fn reset_reason() -> ResetReason {
    free(|cs| *RESET_REASON.borrow(cs).borrow())
}
pub fn watchdog_enabled() -> bool {
    WATCHDOG_ENABLED.load(Ordering::Relaxed)
}
pub fn enable_watchdog(timeout_ms: u32) -> bool {
    if !platform::watchdog::start(timeout_ms) {
        return false;
    }
    WATCHDOG_ENABLED.store(true, Ordering::Relaxed);
    WATCHDOG_FEEDS.store(0, Ordering::Relaxed);
    true
}
pub fn system_health() -> SystemHealth {
    collect_health(false).expect("legacy diagnostic collection")
}
#[cfg(feature = "mpu")]
pub(crate) fn protected_health() -> Option<SystemHealth> {
    free(|_| collect_health(true))
}
fn collect_health(cached: bool) -> Option<SystemHealth> {
    let uptime_ticks = systick::now();
    let mut ids = [usize::MAX; scheduler::MAX_TASKS];
    let count = scheduler::list_tasks(&mut ids);
    let (mut live_tasks, mut registered_heartbeats, mut stale_tasks, mut stack_warning_tasks) =
        (0, 0, 0, 0);
    for &pid in ids.iter().take(count) {
        let task = diagnostic_task(pid, cached);
        if cached && task.is_none() {
            return None;
        }
        if let Some(task) = task {
            live_tasks += 1;
            if task.heartbeat_registered {
                registered_heartbeats += 1;
                if task.heartbeat_stale {
                    stale_tasks += 1;
                }
            }
            if task.stack_free_low_water_words <= STACK_WARNING_WORDS {
                stack_warning_tasks += 1;
            }
        }
    }
    let io = platform::diagnostics::io_health();
    Some(SystemHealth {
        uptime_ticks,
        live_tasks,
        registered_heartbeats,
        stale_tasks,
        stack_warning_tasks,
        reset_reason: reset_reason(),
        watchdog_enabled: watchdog_enabled(),
        watchdog_feeds: WATCHDOG_FEEDS.load(Ordering::Relaxed),
        uart_rx_bytes: io.uart_rx_bytes,
        uart_tx_bytes: io.uart_tx_bytes,
        uart_rx_overflows: io.uart_rx_overflows,
        uart_tx_overflows: io.uart_tx_overflows,
        uart_rx_errors: io.uart_rx_errors,
    })
}
fn diagnostic_task(pid: usize, cached: bool) -> Option<crate::task::diagnostics::TaskDiagnostics> {
    #[cfg(feature = "mpu")]
    if cached {
        return scheduler::task_diagnostics_cached(pid);
    }
    let _ = cached;
    scheduler::task_diagnostics(pid)
}
pub fn feed_watchdog_if_healthy() -> bool {
    if !watchdog_enabled() {
        return false;
    }
    let health = system_health();
    if health.registered_heartbeats == 0 || health.stale_tasks != 0 {
        return false;
    }
    let fed = platform::watchdog::feed();
    if fed {
        WATCHDOG_FEEDS.fetch_add(1, Ordering::Relaxed);
    }
    fed
}

#[cfg(feature = "mpu")]
pub(crate) fn feed_for_members(members: u32) -> bool {
    free(|_| {
        if !watchdog_enabled() || members == 0 || members >> scheduler::MAX_TASKS != 0 {
            return false;
        }
        for pid in 0..scheduler::MAX_TASKS {
            if members & (1 << pid) != 0 && !scheduler::heartbeat_fresh(pid) {
                return false;
            }
        }
        let fed = platform::watchdog::feed();
        if fed {
            WATCHDOG_FEEDS.fetch_add(1, Ordering::Relaxed);
        }
        fed
    })
}
