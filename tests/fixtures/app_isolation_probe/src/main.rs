#![no_std]
#![no_main]
#![allow(dead_code, unexpected_cfgs)]

use cortex_m_rt::entry;
#[path = "../../f411_memory.rs"]
mod test_memory;
use panic_halt as _;
mod contract;
mod stimulus;
mod descriptor;
include!(concat!(env!("OUT_DIR"), "/selection.rs"));
pub use contract::ReferenceSpec as ProbeSpec;
pub const ROLE_COUNT: usize = 4;

#[used]
#[unsafe(no_mangle)]
#[unsafe(link_section = ".cortexos.identity")]
static CORTEXOS_FIRMWARE_IDENTITY: [u8; 32] = *include_bytes!(concat!(env!("OUT_DIR"), "/firmware_identity.bin"));

#[path = "../../../../apps/app-protected-ref/src/app_protocol.rs"] mod app_protocol;
#[path = "../../../../apps/app-protected-ref/src/app_state.rs"] mod app_state;
#[path = "../../../../apps/app-protected-ref/src/output.rs"] mod output;
#[path = "../../../../apps/app-protected-ref/src/rx_stats.rs"] mod rx_stats;
#[path = "../../../../apps/app-protected-ref/src/health_worker.rs"] mod health_worker;
#[path = "../../../../apps/app-protected-ref/src/tx_worker.rs"] mod tx_worker;
#[path = "../../../../apps/app-protected-ref/src/rx_worker.rs"] mod rx_worker;
#[path = "../../../../apps/app-protected-ref/src/command_worker.rs"] mod command_worker;
#[path = "../../../../apps/app-protected-ref/src/command_output.rs"] mod command_output;
#[path = "../../../../apps/app-protected-ref/src/reference_app_config.rs"] mod reference_app_config;
#[path = "../../../../apps/app-protected-ref/src/reference_app.rs"] mod reference_app;
#[path = "../../../../apps/app-protected-ref/src/protected_startup.rs"] mod protected_startup;
use cortexos_bsp as bsp;
#[path = "../../../../apps/shared/exti0.rs"]
mod exti0;
use cortexos_bsp::device;
use cortexos_core::ipc;
#[path = "../../../../apps/shared/kernel.rs"] mod kernel;
#[path = "../../../../apps/shared/monitor.rs"] mod monitor;
#[cfg(not(cortexos_reference_kernel_boundary))]
#[path = "../../../../apps/shared/log.rs"] mod log;
#[cfg(cortexos_reference_kernel_boundary)]
mod log { include!("log_boundary.rs"); }
use cortexos_core::mem;
use cortexos_bsp::platform;
#[cfg(not(cortexos_reference_kernel_boundary))]
use cortexos_core::sync;
#[cfg(cortexos_reference_kernel_boundary)]
#[path = "sync_boundary.rs"] mod sync;
#[cfg(not(cortexos_reference_kernel_boundary))]
#[path = "../../../../apps/shared/task.rs"] mod task;
#[cfg(cortexos_reference_kernel_boundary)]
#[path = "task_boundary.rs"] mod task;
#[cfg(cortexos_reference_kernel_boundary)]
mod trusted_boundary;
use cortexos_core::timer;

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
        // Keep the real disabled watchdog state observable to the ELF audit under LTO.
        if timeout == 0 { manifest.health.watchdog_ms = core::hint::black_box(None); }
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
