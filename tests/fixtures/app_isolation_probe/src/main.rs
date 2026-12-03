#![no_std]
#![no_main]
#![allow(dead_code, unexpected_cfgs)]

use cortex_m_rt::entry;
use panic_halt as _;
mod contract;
mod stimulus;
mod descriptor;
include!(concat!(env!("OUT_DIR"), "/selection.rs"));
#[cfg(not(feature = "mpu-reference"))]
pub use contract::Spec as ProbeSpec;
#[cfg(feature = "mpu-reference")]
pub use contract::ReferenceSpec as ProbeSpec;
pub const ROLE_COUNT: usize = if cfg!(feature = "mpu-reference") { 4 } else { 5 };

#[used]
#[unsafe(no_mangle)]
#[unsafe(link_section = ".cortexos.identity")]
static CORTEXOS_FIRMWARE_IDENTITY: [u8; 32] = *include_bytes!(concat!(env!("OUT_DIR"), "/firmware_identity.bin"));

#[path = "../../../../src/app_protocol.rs"] mod app_protocol;
#[path = "../../../../src/app_state.rs"] mod app_state;
#[path = "../../../../src/cnc_engine.rs"] mod cnc_engine;
#[path = "../../../../src/cnc_gcode.rs"] mod cnc_gcode;
#[path = "../../../../src/cnc_rpc.rs"] mod cnc_rpc;
#[path = "../../../../src/cnc_state.rs"] mod cnc_state;
#[path = "../../../../src/cnc_output.rs"] mod cnc_output;
#[path = "../../../../src/output.rs"] mod output;
#[path = "../../../../src/rx_stats.rs"] mod rx_stats;
#[path = "../../../../src/health_worker.rs"] mod health_worker;
#[path = "../../../../src/tx_worker.rs"] mod tx_worker;
#[path = "../../../../src/sender_worker.rs"] mod sender_worker;
#[path = "../../../../src/rx_worker.rs"] mod rx_worker;
#[path = "../../../../src/command_worker.rs"] mod command_worker;
#[path = "../../../../src/command_output.rs"] mod command_output;
#[path = "../../../../src/protected_app_config.rs"] mod protected_app_config;
#[cfg(not(feature = "mpu-reference"))]
#[path = "../../../../src/protected_app.rs"] mod protected_app;
#[cfg(feature = "mpu-reference")]
#[path = "../../../../src/reference_app_config.rs"] mod reference_app_config;
#[cfg(feature = "mpu-reference")]
#[path = "../../../../src/reference_app.rs"] mod reference_app;
#[path = "../../../../src/protected_startup.rs"] mod protected_startup;
#[path = "../../../../src/bsp/mod.rs"] mod bsp;
#[path = "../../../../src/device/mod.rs"] mod device;
#[path = "../../../../src/driver/mod.rs"] mod driver;
#[path = "../../../../src/ipc/mod.rs"] mod ipc;
#[path = "../../../../src/kernel.rs"] mod kernel;
#[path = "../../../../src/monitor.rs"] mod monitor;
#[cfg(not(cortexos_reference_kernel_boundary))]
#[path = "../../../../src/log.rs"] mod log;
#[cfg(cortexos_reference_kernel_boundary)]
mod log { include!("log_boundary.rs"); }
#[path = "../../../../src/mem/mod.rs"] mod mem;
#[path = "../../../../src/platform/mod.rs"] mod platform;
#[cfg(not(cortexos_reference_kernel_boundary))]
#[path = "../../../../src/sync/mod.rs"] mod sync;
#[cfg(cortexos_reference_kernel_boundary)]
#[path = "sync_boundary.rs"] mod sync;
#[cfg(not(cortexos_reference_kernel_boundary))]
#[path = "../../../../src/task/mod.rs"] mod task;
#[cfg(cortexos_reference_kernel_boundary)]
#[path = "task_boundary.rs"] mod task;
#[cfg(cortexos_reference_kernel_boundary)]
mod trusted_boundary;
#[path = "../../../../src/timer/mod.rs"] mod timer;

#[cfg(not(feature = "mpu-reference"))]
mod protected_boot {
    use crate::{app_state::*, cnc_state::SenderPrivate, kernel, protected_app_config::*, stimulus};
    #[inline(never)]
    pub fn register() -> Result<(), kernel::BootError> {
        let domains = kernel::F411_DOMAINS;
        let images = unsafe { [
            kernel::BootImage::zeroed::<CommandPrivate>(domains[1], 1, stimulus::command).unwrap(),
            kernel::BootImage::zeroed::<RxPrivate>(domains[3], 2, stimulus::rx).unwrap(),
            kernel::BootImage::zeroed::<TxPrivate>(domains[4], 3, stimulus::tx).unwrap(),
            kernel::BootImage::zeroed::<HealthPrivate>(domains[2], 4, stimulus::health).unwrap(),
            kernel::BootImage::zeroed::<SenderPrivate>(domains[0], 5, stimulus::sender).unwrap(),
        ] };
        let pids = kernel::plan_protected_images(&images).unwrap();
        let mut manifest = Manifest::new(TaskIds::new(pids).unwrap());
        manifest.health.watchdog_ms = None;
        kernel::create_protected_health_system(&images, &pids, manifest.policy().unwrap(), &CHANNELS,
            &manifest.rpcs, &UARTS, manifest.health)?;
        Ok(())
    }
}

#[cfg(feature = "mpu-reference")]
mod reference_boot {
    use crate::{app_state::*, kernel, reference_app, reference_app_config::*, stimulus, ProbeSpec, VARIANT};
    #[inline(never)]
    pub fn register() -> Result<(), kernel::BootError> {
        let timeout = ProbeSpec::decode(VARIANT).unwrap().watchdog_ms();
        let after_watchdog = timeout != 0 && kernel::reset_reason() == kernel::ResetReason::IndependentWatchdog;
        let images = unsafe { [
            kernel::BootImage::zeroed::<CommandPrivate>(DOMAINS[0], PRIORITIES[0], if after_watchdog { reference_app::command } else { stimulus::command }).unwrap(),
            kernel::BootImage::zeroed::<RxPrivate>(DOMAINS[1], PRIORITIES[1], if after_watchdog { reference_app::rx } else { stimulus::rx }).unwrap(),
            kernel::BootImage::zeroed::<TxPrivate>(DOMAINS[2], PRIORITIES[2], if after_watchdog { reference_app::tx } else { stimulus::tx }).unwrap(),
            kernel::BootImage::zeroed::<HealthPrivate>(DOMAINS[3], PRIORITIES[3], if after_watchdog { reference_app::health } else { stimulus::health }).unwrap(),
        ] };
        let pids = kernel::plan_protected_images(&images).unwrap();
        let mut manifest = Manifest::new(TaskIds::new(pids).unwrap());
        if timeout == 0 { manifest.health.watchdog_ms = None; }
        else { assert_eq!(manifest.health.watchdog_ms, Some(timeout)); }
        kernel::create_protected_health_system(&images, &pids, manifest.policy().unwrap(), &CHANNELS,
            &manifest.rpcs, &UARTS, manifest.health)?;
        if !after_watchdog && ProbeSpec::decode(VARIANT).unwrap().case == 6 {
            unsafe {
                assert_eq!((0xE000_ED28 as *const u32).read_volatile(), 0);
                (0xE000_ED34 as *mut u32).write_volatile(0xDEAD_BEE0);
                (0xE000_ED38 as *mut u32).write_volatile(0xBAAD_F00C);
            }
            cortex_m::asm::dsb(); cortex_m::asm::isb();
        }
        Ok(())
    }
}

#[entry]
fn main() -> ! { protected_startup::run() }
