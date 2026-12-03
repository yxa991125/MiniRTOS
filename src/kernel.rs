//! Kernel facade for scheduler/timer APIs.

use core::fmt::Write;

use crate::log;
use crate::platform;
#[allow(unused_imports)]
pub use crate::task::diagnostics::{
    ResetReason, SystemHealth, TaskDiagnostics, TraceCounters, TraceEvent, TraceEventKind,
    TraceHook,
};
use crate::task::scheduler;
#[cfg(feature = "mpu-timing")]
pub(crate) use crate::task::context::timing_clock;
use crate::timer::{soft_timer, systick};

pub type TaskEntry = fn(usize) -> !;
#[cfg(feature="mpu-timing")]
pub(crate) fn timing_begin(){crate::task::timing::begin();}
#[cfg(feature = "mpu-lse-prepared")]
pub(crate) fn timing_capture_start() { crate::platform::diagnostics::timing_capture_start(); }
pub use crate::task::domain::{CreateError, Domain, Region, TaskPrivilege, TaskSpec};
#[cfg(feature = "mpu")]
pub use crate::task::image::{BootImage, ImageError, StaticTask};
#[cfg(feature = "mpu")]
pub use crate::task::domain::F411_DOMAINS;
#[cfg(feature = "mpu")]
pub use crate::task::{
    protection::{
        BootError, ChannelSpec, Received, ServicePolicy, SignalError, clock_now, clock_sleep,
        clock_yield, give_signal, queue_inspect, queue_receive, queue_send, wait_signal,
        LogStats, log_submit, log_drain, log_inspect, queue_receive_bytes,
    },
    service_policy::{
        Handle, MAX_SERVICE_OBJECTS, ObjectKind as ServiceObjectKind,
        Operation as ServiceOperation, PolicyBuilder as ServicePolicyBuilder,
        PolicyError as ServicePolicyError,
    },
    syscall_abi::{Error as ServiceError, ErrorCode as ServiceErrorCode},
    wait::Wait,
};
pub type TaskId = usize;
#[cfg(feature = "mpu-lse-prepared")]
pub use crate::task::protection::timing_window_snapshot;
#[cfg(feature = "mpu")]
pub use crate::task::protection::{
    HealthSpec, HealthSnapshot, TaskInfo, LedAction, StackSample, health_sample_stack, heartbeat_own, watchdog_feed,
    health_snapshot, health_trace, health_task_info, health_list_tasks, control_led, control_pwm,
};
#[cfg(feature = "mpu")]
pub fn create_protected_health_system<const N:usize>(
    images:&[BootImage;N],pids:&[TaskId;N],policy:ServicePolicy,channels:&[ChannelSpec],
    rpcs:&[RpcSpec],uarts:&[UartSpec],health:HealthSpec,
)->Result<[TaskId;N],BootError> {
    crate::task::protection::create_boot_system_with_health(images,pids,policy,channels,rpcs,uarts,Some(health))
}
#[cfg(feature = "mpu")]
pub use crate::task::protection::{
    RequestId, RpcRequest, RpcSpec, rpc_accept, rpc_reply, rpc_submit, rpc_wait_reply,
};
pub type TimerHandle = usize;
#[cfg(feature = "mpu")]
pub use crate::task::protection::{
    UartPort, UartSnapshot, UartSpec, uart_drain, uart_read, uart_stats, uart_wait_rx,
    uart_wait_tx, uart_write,
};
#[cfg(feature = "mpu")]
pub(crate) fn uart_irq(role: crate::platform::uart::UartRole) {
    crate::task::protection::uart_irq(role);
}

#[cfg(feature = "mpu")]
pub fn create_protected_device_system<const N: usize>(
    images: &[BootImage; N],
    pids: &[TaskId; N],
    policy: ServicePolicy,
    channels: &[ChannelSpec],
    rpcs: &[RpcSpec],
    uarts: &[UartSpec],
) -> Result<[TaskId; N], BootError> {
    crate::task::protection::create_boot_system_with_devices(
        images, pids, policy, channels, rpcs, uarts,
    )
}
pub const MAX_TASKS: usize = scheduler::MAX_TASKS;

#[cfg(feature = "mpu")]
pub use crate::task::protection::is_unprivileged_thread;

#[inline]
pub fn init() {
    scheduler::init();
    soft_timer::init();
    crate::monitor::reset();
}

#[inline]
pub fn create_task(spec: TaskSpec) -> Result<TaskId, CreateError> {
    scheduler::create_task_spec(spec)
}

/// Trusted boot only; validates every image before initializing any task RAM.
#[cfg(feature = "mpu")]
pub fn create_protected_images<const N: usize>(
    images: &[BootImage; N],
) -> Result<[TaskId; N], ImageError> {
    scheduler::create_boot_images(images)
}

/// Candidate task IDs for constructing boot grants; no slots are reserved.
#[cfg(feature = "mpu")]
pub fn plan_protected_images<const N: usize>(
    images: &[BootImage; N],
) -> Result<[TaskId; N], ImageError> {
    scheduler::preview_boot_images(images)
}

/// Atomically preflight and publish images, grants and channel bindings.
#[cfg(feature = "mpu")]
pub fn create_protected_system<const N: usize>(
    images: &[BootImage; N],
    expected_pids: &[TaskId; N],
    policy: ServicePolicy,
    channels: &[ChannelSpec],
) -> Result<[TaskId; N], BootError> {
    crate::task::protection::create_boot_system(images, expected_pids, policy, channels)
}

#[cfg(feature = "mpu")]
pub fn create_protected_rpc_system<const N: usize>(
    images: &[BootImage; N],
    pids: &[TaskId; N],
    policy: ServicePolicy,
    channels: &[ChannelSpec],
    rpcs: &[RpcSpec],
) -> Result<[TaskId; N], BootError> {
    crate::task::protection::create_boot_system_with_rpc(images, pids, policy, channels, rpcs)
}

#[inline]
pub fn start() -> ! {
    scheduler::start_first_task()
}

/// Trusted boot only. Configure SysTick while stopped before calling this.
/// The one-shot bootstrap SVC enables it after first-task state is committed.
pub fn start_with_systick() -> ! {
    scheduler::start_first_task_with_systick()
}

pub(crate) use crate::task::context::startup::{Prepared as PreparedStart, StartError};
pub(crate) use crate::task::context::startup::{TickConfig, configure_systick};
#[cfg(feature = "mpu")]
pub(crate) use crate::task::context::startup::{InterruptPolicy, IrqPriority, configure_irqs};
#[cfg(feature = "mpu")]
pub(crate) use crate::task::protection::init as init_protection;

/// Validate the clock handoff before publishing APP images and resources.
pub(crate) fn prepare_start_with_systick() -> Result<PreparedStart, StartError> {
    crate::task::context::startup::prepare(crate::task::context::startup::ClockStart::StartConfigured)
}

#[cfg(feature = "mpu")]
pub(crate) fn prepare_start_with_interrupts(policy: &'static InterruptPolicy) -> Result<PreparedStart, StartError> {
    crate::task::context::startup::prepare_with_interrupts(policy)
}

pub(crate) fn start_prepared(prepared: PreparedStart) -> ! {
    scheduler::start_prepared(prepared)
}

#[inline]
pub fn yield_now() {
    #[cfg(feature = "mpu")]
    if cortex_m::register::control::read()
        .npriv()
        .is_unprivileged()
    {
        return crate::task::protection::yield_now();
    }
    scheduler::request_context_switch();
}

#[inline]
pub fn sleep_ms(ms: u32) {
    #[cfg(feature = "mpu")]
    if cortex_m::register::control::read()
        .npriv()
        .is_unprivileged()
    {
        return crate::task::protection::sleep(ms);
    }
    scheduler::sleep_ms(ms);
}

#[inline]
pub fn block_current(timeout_ms: Option<u32>) {
    scheduler::block_current(timeout_ms);
}

#[inline]
pub fn unblock(pid: TaskId) -> bool {
    scheduler::unblock(pid)
}

#[inline]
pub fn delete_task(pid: TaskId) -> bool {
    scheduler::delete_task(pid)
}

#[inline]
pub fn exit_current() -> ! {
    scheduler::exit_current()
}

#[inline]
pub fn set_priority(pid: TaskId, new_prio: u8) -> bool {
    scheduler::set_priority(pid, new_prio)
}

#[inline]
pub fn current_pid() -> Option<TaskId> {
    scheduler::current_pid()
}

#[inline]
pub fn task_priority(pid: TaskId) -> Option<u8> {
    scheduler::task_priority(pid)
}

#[inline]
pub fn current_priority() -> Option<u8> {
    scheduler::current_priority()
}

#[inline]
pub fn list_tasks(buffer: &mut [TaskId]) -> usize {
    scheduler::list_tasks(buffer)
}

#[inline]
pub fn task_diagnostics(pid: TaskId) -> Option<TaskDiagnostics> {
    scheduler::task_diagnostics(pid)
}

#[inline]
pub fn trace_counters() -> TraceCounters {
    scheduler::trace_counters()
}

#[inline]
pub fn clear_trace_counters() {
    scheduler::clear_trace_counters();
}

#[inline]
pub fn set_trace_hook(hook: Option<TraceHook>) {
    scheduler::set_trace_hook(hook);
}

pub fn set_reset_reason(reason: ResetReason) {
    crate::monitor::set_reset_reason(reason);
}

pub fn reset_reason() -> ResetReason {
    crate::monitor::reset_reason()
}

pub fn enable_watchdog(timeout_ms: u32) -> bool {
    crate::monitor::enable_watchdog(timeout_ms)
}

pub fn register_task_heartbeat(pid: TaskId, timeout_ms: u32) -> bool {
    scheduler::register_task_heartbeat(pid, timeout_ms)
}

pub fn register_current_heartbeat(timeout_ms: u32) -> bool {
    scheduler::register_current_heartbeat(timeout_ms)
}

pub fn task_heartbeat() -> bool {
    scheduler::task_heartbeat()
}

pub fn system_health() -> SystemHealth {
    crate::monitor::system_health()
}

pub fn feed_watchdog_if_healthy() -> bool {
    crate::monitor::feed_watchdog_if_healthy()
}

pub fn log_diagnostics() {
    let health = system_health();
    let counters = trace_counters();
    let mut task_ids = [usize::MAX; scheduler::MAX_TASKS];
    let count = list_tasks(&mut task_ids);

    log::with_logger(|tx| {
        let _ = writeln!(
            tx,
            "diag: health uptime={} reset={} wd={} feeds={} live={} hb={} stale={} stack_warn={} uart_rx={} uart_tx={} rxov={} txov={} rxerr={}",
            health.uptime_ticks,
            health.reset_reason.as_str(),
            health.watchdog_enabled,
            health.watchdog_feeds,
            health.live_tasks,
            health.registered_heartbeats,
            health.stale_tasks,
            health.stack_warning_tasks,
            health.uart_rx_bytes,
            health.uart_tx_bytes,
            health.uart_rx_overflows,
            health.uart_tx_overflows,
            health.uart_rx_errors,
        );
        let _ = writeln!(
            tx,
            "diag: trace create={} ctxsw={} sleep={} block={} unblock={} delete={} timeout={} prio={} pendsv={}",
            counters.task_creates,
            counters.context_switches,
            counters.task_sleeps,
            counters.task_blocks,
            counters.task_unblocks,
            counters.task_deletes,
            counters.timeout_expirations,
            counters.priority_updates,
            counters.pendsv_requests,
        );

        for &pid in task_ids.iter().take(count) {
            if let Some(task) = task_diagnostics(pid) {
                let _ = writeln!(
                    tx,
                    "diag: task pid={} state={:?} prio={}/{} slice={} runtime={}ticks stack_used={}/{}w stack_free_low={}w wake_tick={} timeout={} hb={} age={}ticks/{}ticks stale={}",
                    task.pid,
                    task.state,
                    task.priority,
                    task.base_priority,
                    task.remaining_slice,
                    task.runtime_ticks,
                    task.stack_used_high_water_words,
                    task.stack_size_words,
                    task.stack_free_low_water_words,
                    task.wake_tick,
                    task.has_timeout,
                    task.heartbeat_registered,
                    task.heartbeat_age_ticks,
                    task.heartbeat_timeout_ticks,
                    task.heartbeat_stale,
                );
            }
        }
    });
}

#[inline]
pub fn now_ticks() -> u32 {
    #[cfg(feature = "mpu")]
    if cortex_m::register::control::read()
        .npriv()
        .is_unprivileged()
    {
        return crate::task::protection::now();
    }
    systick::now()
}

#[inline]
pub fn now_ms() -> u32 {
    systick::ticks_to_ms(now_ticks())
}

#[inline]
pub fn delay_ms(ms: u32) {
    systick::delay_ms(ms);
}

#[inline]
pub fn start_timer_oneshot(
    delay_ms: u32,
    callback: soft_timer::TimerCallback,
    arg: usize,
) -> Option<TimerHandle> {
    soft_timer::start_oneshot(delay_ms, callback, arg)
}

#[inline]
pub fn start_timer_periodic(
    period_ms: u32,
    callback: soft_timer::TimerCallback,
    arg: usize,
) -> Option<TimerHandle> {
    soft_timer::start_periodic(period_ms, callback, arg)
}

#[inline]
pub fn cancel_timer(handle: TimerHandle) -> bool {
    soft_timer::cancel(handle)
}

#[inline]
pub fn dispatch_timers() {
    soft_timer::dispatch();
}

pub const TICK_HZ: u32 = systick::TICK_HZ;
