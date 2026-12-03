#![no_std]
#![no_main]
#![allow(dead_code,unexpected_cfgs)]
use cortex_m_rt::entry;
mod contract;
mod stimulus;
include!(concat!(env!("OUT_DIR"),"/selection.rs"));
#[path="../../../../src/app_protocol.rs"] mod app_protocol;
#[path="../../../../src/app_state.rs"] mod app_state;
#[path="../../../../src/cnc_engine.rs"] mod cnc_engine;
#[path="../../../../src/cnc_gcode.rs"] mod cnc_gcode;
#[path="../../../../src/cnc_rpc.rs"] mod cnc_rpc;
#[path="../../../../src/cnc_state.rs"] mod cnc_state;
#[path="../../../../src/cnc_output.rs"] mod cnc_output;
#[path="../../../../src/output.rs"] mod output;
#[path="../../../../src/rx_stats.rs"] mod rx_stats;
#[path="../../../../src/health_worker.rs"] mod health_worker;
#[path="../../../../src/tx_worker.rs"] mod tx_worker;
#[path="../../../../src/sender_worker.rs"] mod sender_worker;
#[path="../../../../src/rx_worker.rs"] mod rx_worker;
#[path="../../../../src/command_worker.rs"] mod command_worker;
#[path="../../../../src/command_output.rs"] mod command_output;
#[path="../../../../src/reference_app_config.rs"] mod reference_app_config;
#[path="../../../../src/reference_app.rs"] mod reference_app;
#[path="../../../../src/reference_boot.rs"] mod reference_boot;
#[path="../../../../src/protected_startup.rs"] mod protected_startup;
#[path="../../../../src/bsp/mod.rs"] mod bsp;
#[path="../../../../src/device/mod.rs"] mod device;
#[path="../../../../src/driver/mod.rs"] mod driver;
#[path="../../../../src/ipc/mod.rs"] mod ipc;
#[path="../../../../src/kernel.rs"] mod kernel_impl;
#[path="../../../../src/monitor.rs"] mod monitor;
#[path="../../../../src/log.rs"] mod log;
#[path="../../../../src/mem/mod.rs"] mod mem;
#[path="../../../../src/platform/mod.rs"] mod platform;
#[path="../../../../src/sync/mod.rs"] mod sync;
#[path="../../../../src/task/mod.rs"] mod task;
#[path="../../../../src/timer/mod.rs"] mod timer;

mod kernel {
    pub use crate::kernel_impl::*;
    #[inline(always)]
    pub(crate) fn __startup_probe_registration<const N:usize>(images:&[BootImage;N],pids:&[TaskId;N],policy:ServicePolicy,
        channels:&[ChannelSpec],rpcs:&[RpcSpec],uarts:&[UartSpec],mut health:HealthSpec)->Result<[TaskId;N],BootError> {
        crate::stimulus::watchdog_override(health.watchdog_ms);
        health.watchdog_ms=None;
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
