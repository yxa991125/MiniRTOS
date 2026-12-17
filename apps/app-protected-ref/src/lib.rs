#![no_std]

#[cfg(all(feature = "p4-parse-local", feature = "p4-parse-remote"))]
compile_error!("P4 local (including CPU-equivalent) and remote parsing are mutually exclusive");
#[cfg(all(
    feature = "p4-parse-cpu-equiv",
    not(any(feature = "f411", feature = "f303"))
))]
compile_error!("P4 CPU control is calibrated only for F411 and F303");
#[cfg(all(
    feature = "p4-parse-remote",
    not(any(feature = "route-a-ref-p4", feature = "p4-message-fixture"))
))]
compile_error!("P4 remote requires route-a-ref-p4 or p4-message-fixture storage");
#[cfg(all(feature = "p4-message-fixture", not(feature = "p4-parse-remote")))]
compile_error!("P4 message fixture is only for the remote comparison");

use cortexos_bsp as bsp;
use cortexos_bsp::platform;
use cortexos_core::timer;
#[path = "../../shared/kernel.rs"]
pub mod kernel;
#[path = "../../shared/log.rs"]
pub mod log;
#[path = "../../shared/monitor.rs"]
pub mod monitor;
#[path = "../../shared/task.rs"]
pub mod task;

#[path = "../../shared/exti0.rs"]
mod exti0;

pub mod app_protocol;
pub mod app_state;
pub mod command_output;
pub mod command_worker;
pub mod health_worker;
pub mod output;
pub mod protected_startup;
pub mod reference_app;
pub mod reference_app_config;
pub mod reference_boot;
pub mod rx_stats;
pub mod rx_worker;
pub mod tx_worker;
