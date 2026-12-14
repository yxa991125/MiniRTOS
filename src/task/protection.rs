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
#[cfg(feature = "mpu-bench")]
pub use services::{activate_production_3region, bench_signal_give_from_irq};
#[cfg(cortexos_uart_fixture)]
pub use services::{
    probe_services_installed, probe_wait_snapshot, queue_probe_only_or_idle, queue_probe_waiting,
};

#[path = "channel.rs"]
mod channel;
#[path = "health_runtime.rs"]
mod health;
#[path = "rpc_runtime.rs"]
mod rpc;
#[path = "uart_runtime.rs"]
mod uart;
pub use {channel::*, health::*, rpc::*, uart::*};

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
