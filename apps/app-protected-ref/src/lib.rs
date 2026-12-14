#![no_std]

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
