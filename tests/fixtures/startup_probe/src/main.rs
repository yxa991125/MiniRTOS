#![no_std]
#![no_main]
#![allow(dead_code,unexpected_cfgs)]
use cortex_m_rt::entry;
mod contract;
mod stimulus;
include!(concat!(env!("OUT_DIR"),"/selection.rs"));
#[path="../../../../apps/app-protected-ref/src/app_protocol.rs"] mod app_protocol;
#[path="../../../../apps/app-protected-ref/src/app_state.rs"] mod app_state;
#[path="../../../../apps/app-protected-ref/src/output.rs"] mod output;
#[path="../../../../apps/app-protected-ref/src/rx_stats.rs"] mod rx_stats;
#[path="../../../../apps/app-protected-ref/src/health_worker.rs"] mod health_worker;
#[path="../../../../apps/app-protected-ref/src/tx_worker.rs"] mod tx_worker;
#[path="../../../../apps/app-protected-ref/src/rx_worker.rs"] mod rx_worker;
#[path="../../../../apps/app-protected-ref/src/command_worker.rs"] mod command_worker;
#[path="../../../../apps/app-protected-ref/src/command_output.rs"] mod command_output;
#[path="../../../../apps/app-protected-ref/src/reference_app_config.rs"] mod reference_app_config;
#[path="../../../../apps/app-protected-ref/src/reference_app.rs"] mod reference_app;
#[path="../../../../apps/app-protected-ref/src/reference_boot.rs"] mod reference_boot;
#[path="../../../../apps/app-protected-ref/src/protected_startup.rs"] mod protected_startup;
use cortexos_bsp as bsp;
#[path = "../../../../apps/shared/exti0.rs"]
mod exti0;
use cortexos_bsp::device;
use cortexos_core::ipc;
#[path="../../../../apps/shared/kernel.rs"] mod kernel_impl;
#[path="../../../../apps/shared/monitor.rs"] mod monitor;
#[path="../../../../apps/shared/log.rs"] mod log;
use cortexos_core::mem;
use cortexos_bsp::platform;
use cortexos_core::sync;
#[path="../../../../apps/shared/task.rs"] mod task;
use cortexos_core::timer;

mod kernel {
    pub use crate::kernel_impl::*;
    #[inline(always)]
    pub(crate) fn __startup_probe_registration<const N:usize>(images:&[BootImage;N],pids:&[TaskId;N],policy:ServicePolicy,
        channels:&[ChannelSpec],rpcs:&[RpcSpec],uarts:&[UartSpec],mut health:HealthSpec)->Result<[TaskId;N],BootError> {
        crate::stimulus::watchdog_override(health.watchdog_ms);
        // Keep the disabled watchdog observable in release ELF/DWARF. Otherwise
        // LTO folds the enable flag and feed count to constants before the audit.
        health.watchdog_ms=core::hint::black_box(None);
        crate::kernel_impl::create_protected_health_system(images,pids,policy,channels,rpcs,uarts,health)
    }
    pub(crate) use __startup_probe_registration as create_protected_health_system;
    #[unsafe(no_mangle)]
    #[inline(never)]
    pub(crate) fn __startup_probe_commit(prepared:PreparedStart)->! {
        crate::stimulus::before(&prepared);
        core::hint::black_box(crate::kernel_impl::start_prepared as fn(PreparedStart)->!)(prepared)
    }
    pub(crate) use __startup_probe_commit as start_prepared;
}

#[used]
#[unsafe(no_mangle)]
#[unsafe(link_section=".cortexos.identity")]
static CORTEXOS_FIRMWARE_IDENTITY:[u8;32]=*include_bytes!(concat!(env!("OUT_DIR"),"/firmware_identity.bin"));
#[entry]
fn main()->! {protected_startup::run()}
unsafe extern "C" {fn __real_SysTick();}
#[unsafe(no_mangle)]
extern "C" fn __wrap_SysTick() {unsafe {__real_SysTick();}stimulus::on_tick();}
#[panic_handler]
fn panic(info:&core::panic::PanicInfo<'_>)->! {stimulus::panic(info)}
