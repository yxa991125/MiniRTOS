// Application-facing aliases and monomorphizations for this platform.
use crate::platform::Platform;
use cortexos_services::protection as services;
pub use services::{
    BAD_ADDRESS, BUSY, BasicFrame, BootError, CANCELLED, CAPACITY, DENIED, ECHO, INVALID,
    InstallError, NOW, PROBE_DEADLINE_ARM, PROBE_DEADLINE_FINISH, PROBE_DEADLINE_INFO,
    PROBE_RESULT, PROBE_START, PROBE_WAIT_STATS, SIGNAL_GIVE, SIGNAL_WAIT, SLEEP, ServicePolicy,
    SignalError, TIMEOUT, YIELD, activate, available, call, call_versioned, clock_now, clock_sleep,
    clock_yield, dispatch, flash, give_signal, init, is_unprivileged_thread, now, sleep, user_ram,
    wait_signal, yield_now,
};
#[cfg(cortexos_uart_fixture)]
pub use services::{
    probe_services_installed, probe_wait_snapshot, queue_probe_only_or_idle, queue_probe_waiting,
};

use cortexos_services::protection;
pub use cortexos_services::protection::{
    ChannelSpec, LogStats, Received, log_drain, log_inspect, log_submit, queue_inspect,
    queue_receive, queue_receive_bytes, queue_send,
};
pub use cortexos_services::protection::{
    HealthSnapshot, HealthSpec, LedAction, StackSample, TaskInfo, control_led, control_pwm,
    health_list_tasks, health_sample_stack, health_snapshot, health_task_info, health_trace,
    heartbeat_own, watchdog_feed,
};
pub use cortexos_services::protection::{
    RequestId, RpcRequest, RpcSpec, rpc_accept, rpc_reply, rpc_submit, rpc_wait_reply,
};
pub use protection::{
    UartPort, UartSnapshot, UartSpec, uart_drain, uart_read, uart_stats, uart_wait_rx,
    uart_wait_tx, uart_write,
};

pub fn uart_irq(role: cortexos_types::uart::UartRole) {
    protection::uart_irq::<Platform>(role)
}
#[cfg(cortexos_uart_fixture)]
pub(crate) fn uart_probe_idle_irq_preserves() -> bool {
    protection::uart_probe_idle_irq_preserves::<Platform>()
}
#[cfg(cortexos_uart_fixture)]
pub use protection::{uart_probe_irq_work, uart_probe_pending, uart_probe_tx_ready_waiting};

#[inline]
pub fn install_services(policy: ServicePolicy) -> Result<(), InstallError> {
    services::install_services::<Platform>(policy)
}

#[inline]
pub fn install_services_with_channels(
    policy: ServicePolicy,
    specs: &[ChannelSpec],
) -> Result<(), InstallError> {
    services::install_services_with_channels::<Platform>(policy, specs)
}

#[inline]
pub fn create_boot_system<const N: usize>(
    images: &[super::image::BootImage; N],
    expected_pids: &[usize; N],
    policy: ServicePolicy,
    specs: &[ChannelSpec],
) -> Result<[usize; N], BootError> {
    services::create_boot_system::<Platform, N>(images, expected_pids, policy, specs)
}

#[inline]
pub fn create_boot_system_with_rpc<const N: usize>(
    images: &[super::image::BootImage; N],
    expected_pids: &[usize; N],
    policy: ServicePolicy,
    specs: &[ChannelSpec],
    rpcs: &[RpcSpec],
) -> Result<[usize; N], BootError> {
    services::create_boot_system_with_rpc::<Platform, N>(images, expected_pids, policy, specs, rpcs)
}

#[inline]
pub fn create_boot_system_with_devices<const N: usize>(
    images: &[super::image::BootImage; N],
    expected_pids: &[usize; N],
    policy: ServicePolicy,
    specs: &[ChannelSpec],
    rpcs: &[RpcSpec],
    uart_specs: &[UartSpec],
) -> Result<[usize; N], BootError> {
    services::create_boot_system_with_devices::<Platform, N>(
        images,
        expected_pids,
        policy,
        specs,
        rpcs,
        uart_specs,
    )
}

#[inline]
pub fn create_boot_system_with_health<const N: usize>(
    images: &[super::image::BootImage; N],
    expected_pids: &[usize; N],
    policy: ServicePolicy,
    specs: &[ChannelSpec],
    rpcs: &[RpcSpec],
    uart_specs: &[UartSpec],
    health_spec: Option<HealthSpec>,
) -> Result<[usize; N], BootError> {
    services::create_boot_system_with_health::<Platform, N>(
        images,
        expected_pids,
        policy,
        specs,
        rpcs,
        uart_specs,
        health_spec,
    )
}

#[inline]
pub fn on_tick(now: u32) {
    services::on_tick::<Platform>(now);
}
